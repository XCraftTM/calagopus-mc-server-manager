//! Text components: before 1.21.5 (and in all legacy item tags) they are JSON strings, since 1.21.5
//! they are stored as NBT. The API always speaks JSON text components.

use crate::nbt::{Compound, Tag};
use serde_json::Value;

const BOOL_KEYS: &[&str] = &["bold", "italic", "underlined", "strikethrough", "obfuscated", "interpret", "shadow"];

/// NBT text component → JSON text component (booleans restored from bytes).
pub fn nbt_to_json(tag: &Tag) -> Value {
    match tag {
        Tag::String(s) => Value::String(s.clone()),
        Tag::List(l) => Value::Array(l.iter().map(nbt_to_json).collect()),
        Tag::Compound(c) => {
            let mut map = serde_json::Map::new();
            for (k, v) in c {
                let value = if BOOL_KEYS.contains(&k.as_str())
                    && let Tag::Byte(b) = v
                {
                    Value::Bool(*b != 0)
                } else {
                    nbt_to_json(v)
                };
                map.insert(k.clone(), value);
            }
            Value::Object(map)
        }
        other => crate::nbt::json::to_json(other),
    }
}

/// JSON text component → NBT text component.
pub fn json_to_nbt(value: &Value) -> Tag {
    match value {
        Value::Null => Tag::String(String::new()),
        Value::Bool(b) => Tag::Byte(*b as i8),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                if let Ok(i) = i32::try_from(i) { Tag::Int(i) } else { Tag::Long(i) }
            } else {
                Tag::Double(n.as_f64().unwrap_or_default())
            }
        }
        Value::String(s) => Tag::String(s.clone()),
        Value::Array(a) => Tag::List(a.iter().map(json_to_nbt).collect()),
        Value::Object(o) => {
            let mut c = Compound::new();
            for (k, v) in o {
                c.insert(k.clone(), json_to_nbt(v));
            }
            Tag::Compound(c)
        }
    }
}

/// Reads a text component from either representation. `stored_as_json`: the version keeps text as
/// a JSON string (before 1.21.5); a string that is no JSON is literal text then. Where text is NBT, a
/// string is always the text itself, also one that looks like JSON (an item named `1` or `{}`).
pub fn read_any(tag: &Tag, stored_as_json: bool) -> Value {
    let value = match tag {
        Tag::String(s) if stored_as_json => serde_json::from_str(s).unwrap_or_else(|_| Value::String(s.clone())),
        other => nbt_to_json(other),
    };
    // a component is a string, a list or an object; old versions also took `1` or `true` for the text
    match value {
        Value::Number(_) | Value::Bool(_) | Value::Null => Value::String(scalar_text(&value)),
        value => value,
    }
}

fn scalar_text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

pub fn write_any(value: &Value, as_json: bool) -> Tag {
    match value {
        // a bare number or boolean is no text component: the game would drop the whole item
        Value::Number(_) | Value::Bool(_) | Value::Null => write_any(&Value::String(scalar_text(value)), as_json),
        _ if as_json => Tag::String(serde_json::to_string(value).unwrap_or_default()),
        _ => json_to_nbt(value),
    }
}

/// Flattens a text component to plain text (for search and logs).
pub fn plain(value: &Value) -> String {
    let mut out = String::new();
    fn walk(v: &Value, out: &mut String) {
        match v {
            Value::String(s) => out.push_str(s),
            Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            Value::Object(o) => {
                if let Some(t) = o.get("text").and_then(Value::as_str) {
                    out.push_str(t);
                } else if let Some(t) = o.get("translate").and_then(Value::as_str) {
                    out.push_str(t);
                }
                if let Some(extra) = o.get("extra") {
                    walk(extra, out);
                }
            }
            _ => {}
        }
    }
    walk(value, &mut out);
    out
}

const LEGACY_COLORS: &[(&str, char, u32)] = &[
    ("black", '0', 0x000000),
    ("dark_blue", '1', 0x0000AA),
    ("dark_green", '2', 0x00AA00),
    ("dark_aqua", '3', 0x00AAAA),
    ("dark_red", '4', 0xAA0000),
    ("dark_purple", '5', 0xAA00AA),
    ("gold", '6', 0xFFAA00),
    ("gray", '7', 0xAAAAAA),
    ("dark_gray", '8', 0x555555),
    ("blue", '9', 0x5555FF),
    ("green", 'a', 0x55FF55),
    ("aqua", 'b', 0x55FFFF),
    ("red", 'c', 0xFF5555),
    ("light_purple", 'd', 0xFF55FF),
    ("yellow", 'e', 0xFFFF55),
    ("white", 'f', 0xFFFFFF),
];

/// The § code of a colour name, or of the closest of the 16 colours for `#rrggbb`.
fn legacy_color(color: &str) -> Option<char> {
    if let Some((_, code, _)) = LEGACY_COLORS.iter().find(|(n, _, _)| *n == color) {
        return Some(*code);
    }
    let rgb = u32::from_str_radix(color.strip_prefix('#')?, 16).ok()?;
    let dist = |c: u32| {
        let d = |s: u32| ((rgb >> s & 255) as i32 - (c >> s & 255) as i32).pow(2);
        d(16) + d(8) + d(0)
    };
    LEGACY_COLORS.iter().min_by_key(|(_, _, c)| dist(*c)).map(|(_, code, _)| *code)
}

/// A text component as legacy text with § codes (item names and lore before 1.13).
pub fn to_legacy(value: &Value) -> String {
    #[derive(Clone, Default)]
    struct Style {
        color: Option<char>,
        flags: Vec<char>,
    }
    fn walk(v: &Value, parent: &Style, out: &mut String) {
        match v {
            Value::String(s) => emit(s, parent, out),
            Value::Array(a) => {
                // the first element is the parent of the rest
                let Some((first, rest)) = a.split_first() else { return };
                let mut style = parent.clone();
                if let Value::Object(o) = first {
                    apply(o, &mut style);
                }
                walk(first, parent, out);
                rest.iter().for_each(|x| walk(x, &style, out));
            }
            Value::Object(o) => {
                let mut style = parent.clone();
                apply(o, &mut style);
                if let Some(t) = o.get("text").and_then(Value::as_str) {
                    emit(t, &style, out);
                } else if let Some(t) = o.get("translate").and_then(Value::as_str) {
                    emit(t, &style, out);
                }
                if let Some(Value::Array(extra)) = o.get("extra") {
                    extra.iter().for_each(|x| walk(x, &style, out));
                }
            }
            _ => {}
        }
    }
    fn apply(o: &serde_json::Map<String, Value>, style: &mut Style) {
        if let Some(c) = o.get("color").and_then(Value::as_str).and_then(legacy_color) {
            style.color = Some(c);
        }
        for (key, code) in [("bold", 'l'), ("italic", 'o'), ("underlined", 'n'), ("strikethrough", 'm'), ("obfuscated", 'k')] {
            match o.get(key).and_then(Value::as_bool) {
                Some(true) if !style.flags.contains(&code) => style.flags.push(code),
                Some(false) => style.flags.retain(|c| *c != code),
                _ => {}
            }
        }
    }
    fn emit(text: &str, style: &Style, out: &mut String) {
        if text.is_empty() {
            return;
        }
        // a colour code resets the formatting, so it comes first
        if let Some(c) = style.color {
            out.push('§');
            out.push(c);
        } else if !out.is_empty() {
            out.push_str("§r");
        }
        for f in &style.flags {
            out.push('§');
            out.push(*f);
        }
        out.push_str(text);
    }
    let mut out = String::new();
    walk(value, &Style::default(), &mut out);
    out
}
