//! Stringified NBT (the format used by `/data`, `/give` and data component patches).

use super::{Compound, Tag};

const MAX_DEPTH: usize = 128;
const MAX_NODES: usize = 100_000;

pub fn to_snbt(tag: &Tag) -> String {
    let mut out = String::new();
    write(&mut out, tag, 0);
    out
}

pub fn compound_to_snbt(c: &Compound) -> String {
    let mut out = String::new();
    write_compound(&mut out, c, 0);
    out
}

fn is_bare_key(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '+'))
}

pub fn quote(s: &str) -> String {
    let q = if s.contains('"') && !s.contains('\'') { '\'' } else { '"' };
    let mut out = String::with_capacity(s.len() + 2);
    out.push(q);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c == q => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out.push(q);
    out
}

fn write_key(out: &mut String, k: &str) {
    if is_bare_key(k) {
        out.push_str(k);
    } else {
        out.push_str(&quote(k));
    }
}

fn write_float(out: &mut String, v: f64, suffix: char) {
    if v.is_finite() {
        let s = format!("{v}");
        out.push_str(&s);
        if !s.contains('.') && !s.contains('e') && !s.contains("inf") {
            out.push_str(".0");
        }
    } else {
        out.push('0');
    }
    out.push(suffix);
}

fn write_compound(out: &mut String, c: &Compound, depth: usize) {
    if depth > MAX_DEPTH {
        out.push_str("{}");
        return;
    }
    out.push('{');
    for (i, (k, v)) in c.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        write_key(out, k);
        out.push(':');
        write(out, v, depth + 1);
    }
    out.push('}');
}

fn write(out: &mut String, tag: &Tag, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    use std::fmt::Write as _;
    match tag {
        Tag::Byte(v) => {
            let _ = write!(out, "{v}b");
        }
        Tag::Short(v) => {
            let _ = write!(out, "{v}s");
        }
        Tag::Int(v) => {
            let _ = write!(out, "{v}");
        }
        Tag::Long(v) => {
            let _ = write!(out, "{v}L");
        }
        Tag::Float(v) => write_float(out, *v as f64, 'f'),
        Tag::Double(v) => write_float(out, *v, 'd'),
        Tag::String(s) => out.push_str(&quote(s)),
        Tag::ByteArray(a) => {
            out.push_str("[B;");
            for (i, v) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                let _ = write!(out, "{v}B");
            }
            out.push(']');
        }
        Tag::IntArray(a) => {
            out.push_str("[I;");
            for (i, v) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                let _ = write!(out, "{v}");
            }
            out.push(']');
        }
        Tag::LongArray(a) => {
            out.push_str("[L;");
            for (i, v) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                let _ = write!(out, "{v}L");
            }
            out.push(']');
        }
        Tag::List(l) => {
            out.push('[');
            for (i, v) in l.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write(out, v, depth + 1);
            }
            out.push(']');
        }
        Tag::Compound(c) => write_compound(out, c, depth),
    }
}

pub fn parse(input: &str) -> anyhow::Result<Tag> {
    let mut p = Parser::new(input);
    let tag = p.value(0)?;
    p.ws();
    if p.pos < p.chars.len() {
        anyhow::bail!("unexpected trailing data at {}", p.pos);
    }
    Ok(tag)
}

pub fn parse_compound(input: &str) -> anyhow::Result<Compound> {
    match parse(input)? {
        Tag::Compound(c) => Ok(c),
        _ => anyhow::bail!("expected a compound"),
    }
}

pub(crate) struct Parser {
    pub chars: Vec<char>,
    pub pos: usize,
    nodes: usize,
}

impl Parser {
    pub fn new(input: &str) -> Self {
        Self { chars: input.chars().collect(), pos: 0, nodes: 0 }
    }

    pub fn ws(&mut self) {
        while self.pos < self.chars.len() && self.chars[self.pos].is_whitespace() {
            self.pos += 1;
        }
    }

    pub fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    pub fn expect(&mut self, c: char) -> anyhow::Result<()> {
        self.ws();
        if self.peek() == Some(c) {
            self.pos += 1;
            Ok(())
        } else {
            anyhow::bail!("expected '{c}' at {}", self.pos)
        }
    }

    pub fn eat(&mut self, c: char) -> bool {
        self.ws();
        if self.peek() == Some(c) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn quoted(&mut self) -> anyhow::Result<String> {
        let q = self.chars[self.pos];
        self.pos += 1;
        let mut s = String::new();
        loop {
            let c = self.peek().ok_or_else(|| anyhow::anyhow!("unterminated string"))?;
            self.pos += 1;
            if c == q {
                return Ok(s);
            }
            if c == '\\' {
                let e = self.peek().ok_or_else(|| anyhow::anyhow!("unterminated escape"))?;
                self.pos += 1;
                match e {
                    'n' => s.push('\n'),
                    't' => s.push('\t'),
                    'r' => s.push('\r'),
                    'b' => s.push('\u{8}'),
                    'f' => s.push('\u{c}'),
                    's' => s.push(' '),
                    'x' | 'u' | 'U' => {
                        let n = match e {
                            'x' => 2,
                            'u' => 4,
                            _ => 8,
                        };
                        let hex: String = self.chars.iter().skip(self.pos).take(n).collect();
                        self.pos += n;
                        let cp = u32::from_str_radix(&hex, 16)?;
                        s.push(char::from_u32(cp).unwrap_or('\u{FFFD}'));
                    }
                    other => s.push(other),
                }
            } else {
                s.push(c);
            }
        }
    }

    pub fn bare(&mut self) -> String {
        self.word(false)
    }

    /// A namespaced id (`minecraft:stone`, `my:path/to/thing`).
    pub fn resource_location(&mut self) -> String {
        self.ws();
        self.word(true)
    }

    fn word(&mut self, resource: bool) -> String {
        let start = self.pos;
        while let Some(c) = self.peek() {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '+') || (resource && matches!(c, ':' | '/')) {
                self.pos += 1;
            } else {
                break;
            }
        }
        self.chars[start..self.pos].iter().collect()
    }

    pub fn key(&mut self) -> anyhow::Result<String> {
        self.ws();
        match self.peek() {
            Some('"') | Some('\'') => self.quoted(),
            _ => {
                let k = self.bare();
                if k.is_empty() {
                    anyhow::bail!("expected key at {}", self.pos);
                }
                Ok(k)
            }
        }
    }

    pub fn value(&mut self, depth: usize) -> anyhow::Result<Tag> {
        if depth > MAX_DEPTH {
            anyhow::bail!("snbt nesting too deep");
        }
        self.nodes += 1;
        if self.nodes > MAX_NODES {
            anyhow::bail!("snbt has too many elements");
        }
        self.ws();
        match self.peek() {
            None => anyhow::bail!("unexpected end of snbt"),
            Some('{') => {
                self.pos += 1;
                let mut c = Compound::new();
                if self.eat('}') {
                    return Ok(Tag::Compound(c));
                }
                loop {
                    let k = self.key()?;
                    self.expect(':')?;
                    let v = self.value(depth + 1)?;
                    c.insert(k, v);
                    if self.eat(',') {
                        if self.eat('}') {
                            break;
                        }
                        continue;
                    }
                    self.expect('}')?;
                    break;
                }
                Ok(Tag::Compound(c))
            }
            Some('[') => {
                self.pos += 1;
                self.ws();
                // typed arrays: [B;..] [I;..] [L;..]
                if let (Some(t), Some(';')) = (self.peek(), self.chars.get(self.pos + 1).copied())
                    && matches!(t, 'B' | 'I' | 'L')
                {
                    self.pos += 2;
                    let mut vals = Vec::new();
                    if !self.eat(']') {
                        loop {
                            let v = self.value(depth + 1)?;
                            vals.push(v.as_i64().ok_or_else(|| anyhow::anyhow!("non-numeric array element"))?);
                            if self.eat(',') {
                                if self.eat(']') {
                                    break;
                                }
                                continue;
                            }
                            self.expect(']')?;
                            break;
                        }
                    }
                    return Ok(match t {
                        'B' => Tag::ByteArray(vals.into_iter().map(|v| v as i8).collect()),
                        'I' => Tag::IntArray(vals.into_iter().map(|v| v as i32).collect()),
                        _ => Tag::LongArray(vals),
                    });
                }
                let mut l = Vec::new();
                if self.eat(']') {
                    return Ok(Tag::List(l));
                }
                loop {
                    l.push(self.value(depth + 1)?);
                    if self.eat(',') {
                        if self.eat(']') {
                            break;
                        }
                        continue;
                    }
                    self.expect(']')?;
                    break;
                }
                Ok(Tag::List(l))
            }
            Some('"') | Some('\'') => Ok(Tag::String(self.quoted()?)),
            Some(_) => {
                let word = self.bare();
                if word.is_empty() {
                    anyhow::bail!("unexpected character '{}' at {}", self.chars[self.pos], self.pos);
                }
                Ok(parse_scalar(&word))
            }
        }
    }
}

fn parse_scalar(word: &str) -> Tag {
    match word {
        "true" => return Tag::Byte(1),
        "false" => return Tag::Byte(0),
        _ => {}
    }
    let clean: String = word.chars().filter(|c| *c != '_').collect();
    let lower = clean.to_ascii_lowercase();
    let is_hex = lower.trim_start_matches(['-', '+']).starts_with("0x");
    let (mut body, suffix) = match lower.chars().last() {
        Some(c @ ('b' | 's' | 'l' | 'f' | 'd')) if !is_hex || matches!(c, 'l' | 's') => {
            (&lower[..lower.len() - 1], Some(c))
        }
        _ => (lower.as_str(), None),
    };
    // 1.21.5 signedness markers: 1sb / 1ub
    if matches!(suffix, Some('b' | 's' | 'l'))
        && let Some(b) = body.strip_suffix(['s', 'u'])
        && b.ends_with(|c: char| c.is_ascii_hexdigit())
    {
        body = b;
    }

    let int_val = if let Some(hex) = body.strip_prefix("0x").or_else(|| body.strip_prefix("-0x")) {
        i64::from_str_radix(hex, 16).ok().map(|v| if body.starts_with('-') { -v } else { v })
    } else if body.chars().all(|c| c.is_ascii_digit() || c == '-' || c == '+') && !body.is_empty() {
        body.parse::<i64>().ok()
    } else {
        None
    };

    match suffix {
        Some('b') => {
            if let Some(v) = int_val {
                return Tag::Byte(v as i8);
            }
        }
        Some('s') => {
            if let Some(v) = int_val {
                return Tag::Short(v as i16);
            }
        }
        Some('l') => {
            if let Some(v) = int_val {
                return Tag::Long(v);
            }
        }
        Some('f') => {
            if let Ok(v) = body.parse::<f32>() {
                return Tag::Float(v);
            }
        }
        Some('d') => {
            if let Ok(v) = body.parse::<f64>() {
                return Tag::Double(v);
            }
        }
        _ => {
            if let Some(v) = int_val
                && let Ok(i) = i32::try_from(v)
            {
                return Tag::Int(i);
            }
            if (body.contains('.') || body.contains('e')) && body.parse::<f64>().is_ok() {
                return Tag::Double(body.parse().unwrap());
            }
        }
    }
    Tag::String(word.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_basic() {
        let t = parse(r#"{a:1b,b:2s,c:3,d:4L,e:1.5f,f:2.5,g:"x\"y",h:[1,2],i:[I;1,2],j:{k:'v'},l:true,"m n":abc}"#).unwrap();
        let c = t.as_compound().unwrap();
        assert_eq!(c["a"], Tag::Byte(1));
        assert_eq!(c["b"], Tag::Short(2));
        assert_eq!(c["c"], Tag::Int(3));
        assert_eq!(c["d"], Tag::Long(4));
        assert_eq!(c["e"], Tag::Float(1.5));
        assert_eq!(c["f"], Tag::Double(2.5));
        assert_eq!(c["g"], Tag::String("x\"y".into()));
        assert_eq!(c["h"], Tag::List(vec![Tag::Int(1), Tag::Int(2)]));
        assert_eq!(c["i"], Tag::IntArray(vec![1, 2]));
        assert_eq!(c["l"], Tag::Byte(1));
        assert_eq!(c["m n"], Tag::String("abc".into()));
    }

    #[test]
    fn roundtrip() {
        let src = r#"{id:"minecraft:diamond_sword",count:1,components:{"minecraft:enchantments":{"minecraft:sharpness":5},"minecraft:custom_name":{text:"Hi",color:"red"}},arr:[L;1L,-2L],f:1.0f}"#;
        let t = parse(src).unwrap();
        let back = parse(&to_snbt(&t)).unwrap();
        assert_eq!(t, back);
    }

    #[test]
    fn trailing_commas_and_ws() {
        assert!(parse("{ a : 1 , }").is_ok());
        assert!(parse("[1,2,]").is_ok());
        assert!(parse("{a:1} x").is_err());
    }

    #[test]
    fn rejects_excessive_depth_and_nodes() {
        let deep = format!("{}{}", "[".repeat(MAX_DEPTH + 2), "]".repeat(MAX_DEPTH + 2));
        assert!(parse(&deep).is_err());
        let wide = format!("[{}]", vec!["1"; 100_005].join(","));
        assert!(parse(&wide).is_err());
    }
}
