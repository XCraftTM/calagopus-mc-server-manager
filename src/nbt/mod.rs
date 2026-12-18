//! Minimal, dependency-free NBT implementation (binary + SNBT) for Minecraft: Java Edition data.
//!
//! Supports uncompressed, gzip and zlib compressed payloads, Java's "modified UTF-8" strings and a
//! nesting limit so malicious files cannot overflow the stack.

pub mod json;
pub mod snbt;

use indexmap::IndexMap;
use std::io::{Read, Write};

pub type Compound = IndexMap<String, Tag>;

const MAX_DEPTH: usize = 128;
pub const DEFAULT_MAX_DECOMPRESSED: u64 = 64 * 1024 * 1024;
pub const DEFAULT_MAX_ALLOC: usize = 64 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub enum Tag {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<i8>),
    String(String),
    List(Vec<Tag>),
    Compound(Compound),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

impl Tag {
    pub fn id(&self) -> u8 {
        match self {
            Tag::Byte(_) => 1,
            Tag::Short(_) => 2,
            Tag::Int(_) => 3,
            Tag::Long(_) => 4,
            Tag::Float(_) => 5,
            Tag::Double(_) => 6,
            Tag::ByteArray(_) => 7,
            Tag::String(_) => 8,
            Tag::List(_) => 9,
            Tag::Compound(_) => 10,
            Tag::IntArray(_) => 11,
            Tag::LongArray(_) => 12,
        }
    }

    pub fn as_compound(&self) -> Option<&Compound> {
        match self {
            Tag::Compound(c) => Some(c),
            _ => None,
        }
    }

    pub fn as_compound_mut(&mut self) -> Option<&mut Compound> {
        match self {
            Tag::Compound(c) => Some(c),
            _ => None,
        }
    }

    pub fn as_list(&self) -> Option<&Vec<Tag>> {
        match self {
            Tag::List(l) => Some(l),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Tag::String(s) => Some(s),
            _ => None,
        }
    }

    /// Any numeric tag as i64 (floats are truncated).
    pub fn as_i64(&self) -> Option<i64> {
        match *self {
            Tag::Byte(v) => Some(v as i64),
            Tag::Short(v) => Some(v as i64),
            Tag::Int(v) => Some(v as i64),
            Tag::Long(v) => Some(v),
            Tag::Float(v) => Some(v as i64),
            Tag::Double(v) => Some(v as i64),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match *self {
            Tag::Byte(v) => Some(v as f64),
            Tag::Short(v) => Some(v as f64),
            Tag::Int(v) => Some(v as f64),
            Tag::Long(v) => Some(v as f64),
            Tag::Float(v) => Some(v as f64),
            Tag::Double(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        self.as_i64().map(|v| v != 0)
    }

    /// Integer array view of an int array, or of a list of ints (used for UUIDs and positions).
    pub fn as_int_vec(&self) -> Option<Vec<i32>> {
        match self {
            Tag::IntArray(a) => Some(a.clone()),
            Tag::List(l) => l.iter().map(|t| t.as_i64().map(|v| v as i32)).collect(),
            _ => None,
        }
    }
}

/// Convenience accessors on compounds.
pub trait CompoundExt {
    fn get_compound(&self, key: &str) -> Option<&Compound>;
    fn get_list(&self, key: &str) -> Option<&Vec<Tag>>;
    fn get_str(&self, key: &str) -> Option<&str>;
    fn get_i64(&self, key: &str) -> Option<i64>;
    fn get_f64(&self, key: &str) -> Option<f64>;
    fn get_bool(&self, key: &str) -> Option<bool>;
}

impl CompoundExt for Compound {
    fn get_compound(&self, key: &str) -> Option<&Compound> {
        self.get(key).and_then(Tag::as_compound)
    }

    fn get_list(&self, key: &str) -> Option<&Vec<Tag>> {
        self.get(key).and_then(Tag::as_list)
    }

    fn get_str(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(Tag::as_str)
    }

    fn get_i64(&self, key: &str) -> Option<i64> {
        self.get(key).and_then(Tag::as_i64)
    }

    fn get_f64(&self, key: &str) -> Option<f64> {
        self.get(key).and_then(Tag::as_f64)
    }

    fn get_bool(&self, key: &str) -> Option<bool> {
        self.get(key).and_then(Tag::as_bool)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compression {
    None,
    Gzip,
    Zlib,
}

pub fn detect_compression(data: &[u8]) -> Compression {
    match data {
        [0x1f, 0x8b, ..] => Compression::Gzip,
        [0x78, b, ..] if (0x78u16 * 256 + *b as u16).is_multiple_of(31) => Compression::Zlib,
        _ => Compression::None,
    }
}

pub fn decompress(data: &[u8], max_size: u64) -> anyhow::Result<Vec<u8>> {
    let mut out = Vec::new();
    match detect_compression(data) {
        Compression::Gzip => {
            flate2::read::MultiGzDecoder::new(data)
                .take(max_size + 1)
                .read_to_end(&mut out)?;
        }
        Compression::Zlib => {
            flate2::read::ZlibDecoder::new(data)
                .take(max_size + 1)
                .read_to_end(&mut out)?;
        }
        Compression::None => out.extend_from_slice(data),
    }
    if out.len() as u64 > max_size {
        anyhow::bail!("nbt payload exceeds {max_size} bytes when decompressed");
    }
    Ok(out)
}

pub fn compress(data: &[u8], compression: Compression) -> anyhow::Result<Vec<u8>> {
    Ok(match compression {
        Compression::Gzip => {
            let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            enc.write_all(data)?;
            enc.finish()?
        }
        Compression::Zlib => {
            let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
            enc.write_all(data)?;
            enc.finish()?
        }
        Compression::None => data.to_vec(),
    })
}

/// Reads a named root compound from (possibly compressed) bytes with explicit decompression and
/// allocation budgets.
pub fn read_root_with_limit(data: &[u8], max_decompressed: u64, max_alloc: usize) -> anyhow::Result<(String, Compound)> {
    let raw = decompress(data, max_decompressed)?;
    let mut r = Reader { data: &raw, pos: 0, budget: max_alloc };
    let id = r.u8()?;
    if id != 10 {
        anyhow::bail!("root tag is not a compound (id {id})");
    }
    let name = r.string()?;
    let root = r.compound(0)?;
    Ok((name, root))
}

/// Reads a named root compound from (possibly compressed) bytes.
pub fn read_root(data: &[u8]) -> anyhow::Result<(String, Compound)> {
    read_root_with_limit(data, DEFAULT_MAX_DECOMPRESSED, DEFAULT_MAX_ALLOC)
}

/// Reads a nameless root compound (network NBT, as used by chunk sections in some tools).
pub fn read_unnamed_root(data: &[u8]) -> anyhow::Result<Compound> {
    let raw = decompress(data, DEFAULT_MAX_DECOMPRESSED)?;
    let mut r = Reader { data: &raw, pos: 0, budget: DEFAULT_MAX_ALLOC };
    let id = r.u8()?;
    if id != 10 {
        anyhow::bail!("root tag is not a compound (id {id})");
    }
    r.compound(0)
}

pub fn write_root(name: &str, root: &Compound, compression: Compression) -> anyhow::Result<Vec<u8>> {
    let mut w = Vec::with_capacity(4096);
    w.push(10);
    write_string(&mut w, name)?;
    write_compound(&mut w, root, 0)?;
    compress(&w, compression)
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
    budget: usize,
}

impl<'a> Reader<'a> {
    fn charge(&mut self, bytes: usize) -> anyhow::Result<()> {
        self.budget = self.budget.checked_sub(bytes).ok_or_else(|| anyhow::anyhow!("nbt exceeds memory budget"))?;
        Ok(())
    }
    fn take(&mut self, n: usize) -> anyhow::Result<&'a [u8]> {
        if self.pos + n > self.data.len() {
            anyhow::bail!("unexpected end of nbt data");
        }
        let s = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }

    fn u8(&mut self) -> anyhow::Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn i16(&mut self) -> anyhow::Result<i16> {
        Ok(i16::from_be_bytes(self.take(2)?.try_into()?))
    }

    fn i32(&mut self) -> anyhow::Result<i32> {
        Ok(i32::from_be_bytes(self.take(4)?.try_into()?))
    }

    fn i64(&mut self) -> anyhow::Result<i64> {
        Ok(i64::from_be_bytes(self.take(8)?.try_into()?))
    }

    fn len(&mut self) -> anyhow::Result<usize> {
        let len = self.i32()?;
        if len < 0 {
            anyhow::bail!("negative nbt length");
        }
        let len = len as usize;
        if len > self.data.len() {
            anyhow::bail!("nbt length larger than payload");
        }
        Ok(len)
    }

    fn string(&mut self) -> anyhow::Result<String> {
        let len = u16::from_be_bytes(self.take(2)?.try_into()?) as usize;
        let bytes = self.take(len)?;
        let s = decode_mutf8(bytes);
        self.charge(s.len().saturating_add(24))?;
        Ok(s)
    }

    fn compound(&mut self, depth: usize) -> anyhow::Result<Compound> {
        if depth > MAX_DEPTH {
            anyhow::bail!("nbt nesting too deep");
        }
        let mut map = Compound::new();
        loop {
            let id = self.u8()?;
            if id == 0 {
                return Ok(map);
            }
            let name = self.string()?;
            let tag = self.payload(id, depth + 1)?;
            self.charge(std::mem::size_of::<Tag>() + 48)?;
            map.insert(name, tag);
        }
    }

    fn payload(&mut self, id: u8, depth: usize) -> anyhow::Result<Tag> {
        if depth > MAX_DEPTH {
            anyhow::bail!("nbt nesting too deep");
        }
        self.charge(std::mem::size_of::<Tag>())?;
        Ok(match id {
            1 => Tag::Byte(self.u8()? as i8),
            2 => Tag::Short(self.i16()?),
            3 => Tag::Int(self.i32()?),
            4 => Tag::Long(self.i64()?),
            5 => Tag::Float(f32::from_bits(self.i32()? as u32)),
            6 => Tag::Double(f64::from_bits(self.i64()? as u64)),
            7 => {
                let len = self.len()?;
                self.charge(len)?;
                Tag::ByteArray(self.take(len)?.iter().map(|b| *b as i8).collect())
            }
            8 => Tag::String(self.string()?),
            9 => {
                let elem = self.u8()?;
                let len = self.len()?;
                if elem == 0 {
                    return Ok(Tag::List(Vec::new()));
                }
                let slot_cost = len.checked_mul(std::mem::size_of::<Tag>()).ok_or_else(|| anyhow::anyhow!("overflow"))?;
                self.charge(slot_cost)?;
                let mut items = Vec::with_capacity(len.min(65536));
                for _ in 0..len {
                    let item = self.payload(elem, depth + 1)?;
                    // 1.21.5+ heterogeneous lists store non-compound entries as `{"": value}`
                    let item = match item {
                        Tag::Compound(mut c) if c.len() == 1 && c.contains_key("") => c.shift_remove("").unwrap(),
                        other => other,
                    };
                    items.push(item);
                }
                Tag::List(items)
            }
            10 => Tag::Compound(self.compound(depth)?),
            11 => {
                let len = self.len()?;
                let byte_len = len.checked_mul(4).ok_or_else(|| anyhow::anyhow!("overflow"))?;
                self.charge(byte_len)?;
                let bytes = self.take(byte_len)?;
                Tag::IntArray(bytes.as_chunks::<4>().0.iter().map(|c| i32::from_be_bytes(*c)).collect())
            }
            12 => {
                let len = self.len()?;
                let byte_len = len.checked_mul(8).ok_or_else(|| anyhow::anyhow!("overflow"))?;
                self.charge(byte_len)?;
                let bytes = self.take(byte_len)?;
                Tag::LongArray(bytes.as_chunks::<8>().0.iter().map(|c| i64::from_be_bytes(*c)).collect())
            }
            other => anyhow::bail!("unknown nbt tag id {other}"),
        })
    }
}

fn write_string(w: &mut Vec<u8>, s: &str) -> anyhow::Result<()> {
    let bytes = encode_mutf8(s);
    if bytes.len() > u16::MAX as usize {
        anyhow::bail!("nbt string exceeds 65535 bytes ({} bytes)", bytes.len());
    }
    w.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
    w.extend_from_slice(&bytes);
    Ok(())
}

fn write_compound(w: &mut Vec<u8>, c: &Compound, depth: usize) -> anyhow::Result<()> {
    if depth > MAX_DEPTH {
        anyhow::bail!("nbt nesting too deep");
    }
    for (k, v) in c {
        w.push(v.id());
        write_string(w, k)?;
        write_payload(w, v, depth + 1)?;
    }
    w.push(0);
    Ok(())
}

fn write_payload(w: &mut Vec<u8>, t: &Tag, depth: usize) -> anyhow::Result<()> {
    if depth > MAX_DEPTH {
        anyhow::bail!("nbt nesting too deep");
    }
    match t {
        Tag::Byte(v) => w.push(*v as u8),
        Tag::Short(v) => w.extend_from_slice(&v.to_be_bytes()),
        Tag::Int(v) => w.extend_from_slice(&v.to_be_bytes()),
        Tag::Long(v) => w.extend_from_slice(&v.to_be_bytes()),
        Tag::Float(v) => w.extend_from_slice(&v.to_bits().to_be_bytes()),
        Tag::Double(v) => w.extend_from_slice(&v.to_bits().to_be_bytes()),
        Tag::ByteArray(a) => {
            w.extend_from_slice(&(a.len() as i32).to_be_bytes());
            w.extend(a.iter().map(|b| *b as u8));
        }
        Tag::String(s) => write_string(w, s)?,
        Tag::List(l) => {
            // lists must be homogeneous in binary NBT; mixed lists get wrapped like vanilla 1.21.5+ does
            let first = l.first().map(Tag::id).unwrap_or(0);
            if l.iter().all(|t| t.id() == first) {
                w.push(first);
                w.extend_from_slice(&(l.len() as i32).to_be_bytes());
                for t in l {
                    write_payload(w, t, depth + 1)?;
                }
            } else {
                w.push(10);
                w.extend_from_slice(&(l.len() as i32).to_be_bytes());
                for t in l {
                    match t {
                        Tag::Compound(c) => write_compound(w, c, depth + 1)?,
                        other => {
                            let mut c = Compound::new();
                            c.insert(String::new(), other.clone());
                            write_compound(w, &c, depth + 1)?;
                        }
                    }
                }
            }
        }
        Tag::Compound(c) => write_compound(w, c, depth)?,
        Tag::IntArray(a) => {
            w.extend_from_slice(&(a.len() as i32).to_be_bytes());
            for v in a {
                w.extend_from_slice(&v.to_be_bytes());
            }
        }
        Tag::LongArray(a) => {
            w.extend_from_slice(&(a.len() as i32).to_be_bytes());
            for v in a {
                w.extend_from_slice(&v.to_be_bytes());
            }
        }
    }
    Ok(())
}

/// Decodes Java's modified UTF-8 (CESU-8 surrogate pairs, `C0 80` for NUL). Invalid input is replaced
/// rather than rejected, so a single odd string never makes a whole player file unreadable.
pub fn decode_mutf8(bytes: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(bytes)
        && !bytes.iter().any(|b| *b == 0xC0 || *b == 0xED)
    {
        return s.to_string();
    }

    let mut units: Vec<u16> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b & 0x80 == 0 {
            units.push(b as u16);
            i += 1;
        } else if b & 0xE0 == 0xC0 && i + 1 < bytes.len() {
            units.push((((b & 0x1F) as u16) << 6) | (bytes[i + 1] & 0x3F) as u16);
            i += 2;
        } else if b & 0xF0 == 0xE0 && i + 2 < bytes.len() {
            units.push((((b & 0x0F) as u16) << 12) | (((bytes[i + 1] & 0x3F) as u16) << 6) | (bytes[i + 2] & 0x3F) as u16);
            i += 3;
        } else if b & 0xF8 == 0xF0 && i + 3 < bytes.len() {
            // plain 4-byte UTF-8 (not produced by Java, but tolerate it)
            let cp = (((b & 0x07) as u32) << 18)
                | (((bytes[i + 1] & 0x3F) as u32) << 12)
                | (((bytes[i + 2] & 0x3F) as u32) << 6)
                | (bytes[i + 3] & 0x3F) as u32;
            let mut buf = [0u16; 2];
            if let Some(c) = char::from_u32(cp) {
                units.extend_from_slice(c.encode_utf16(&mut buf));
            }
            i += 4;
        } else {
            units.push(0xFFFD);
            i += 1;
        }
    }
    String::from_utf16_lossy(&units)
}

pub fn encode_mutf8(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    for unit in s.encode_utf16() {
        match unit {
            0x0001..=0x007F => out.push(unit as u8),
            0x0000 | 0x0080..=0x07FF => {
                out.push(0xC0 | ((unit >> 6) & 0x1F) as u8);
                out.push(0x80 | (unit & 0x3F) as u8);
            }
            _ => {
                out.push(0xE0 | ((unit >> 12) & 0x0F) as u8);
                out.push(0x80 | ((unit >> 6) & 0x3F) as u8);
                out.push(0x80 | (unit & 0x3F) as u8);
            }
        }
    }
    out
}

/// Converts the four-int UUID representation used since 1.16 into a hyphenated UUID.
pub fn uuid_from_ints(ints: &[i32]) -> Option<uuid::Uuid> {
    if ints.len() != 4 {
        return None;
    }
    let mut bytes = [0u8; 16];
    for (i, v) in ints.iter().enumerate() {
        bytes[i * 4..i * 4 + 4].copy_from_slice(&v.to_be_bytes());
    }
    Some(uuid::Uuid::from_bytes(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_binary() {
        let mut c = Compound::new();
        c.insert("byte".into(), Tag::Byte(-3));
        c.insert("str".into(), Tag::String("héllo \u{0} 🎉".into()));
        c.insert("list".into(), Tag::List(vec![Tag::Int(1), Tag::Int(2)]));
        c.insert("empty".into(), Tag::List(vec![]));
        c.insert("ints".into(), Tag::IntArray(vec![1, -1]));
        c.insert("longs".into(), Tag::LongArray(vec![i64::MAX]));
        let mut inner = Compound::new();
        inner.insert("d".into(), Tag::Double(1.5));
        c.insert("inner".into(), Tag::Compound(inner));

        for comp in [Compression::None, Compression::Gzip, Compression::Zlib] {
            let bytes = write_root("root", &c, comp).unwrap();
            let (name, back) = read_root(&bytes).unwrap();
            assert_eq!(name, "root");
            assert_eq!(back, c);
        }
    }

    #[test]
    fn heterogeneous_lists() {
        // what 26.x writes for a block palette mixing plain ids and states with properties
        let mut state = Compound::new();
        state.insert("Name".into(), Tag::String("minecraft:oak_log".into()));
        let mut c = Compound::new();
        c.insert("palette".into(), Tag::List(vec![Tag::String("minecraft:stone".into()), Tag::Compound(state.clone())]));
        let bytes = write_root("", &c, Compression::None).unwrap();
        let (_, back) = read_root(&bytes).unwrap();
        assert_eq!(back, c);
        assert_eq!(back.get_list("palette").unwrap()[0], Tag::String("minecraft:stone".into()));
    }

    #[test]
    fn mutf8() {
        let s = "a\u{0}b🎉";
        assert_eq!(decode_mutf8(&encode_mutf8(s)), s);
        assert_eq!(encode_mutf8("\u{0}"), vec![0xC0, 0x80]);
    }

    #[test]
    fn uuid_ints() {
        let u = uuid_from_ints(&[-1, 0, 1, 2]).unwrap();
        assert_eq!(u.to_string(), "ffffffff-0000-0000-0000-000100000002");
    }

    #[test]
    fn rejects_garbage() {
        assert!(read_root(&[10, 0, 0, 9, 1, 0xff, 0xff, 0xff, 0xff]).is_err());
        assert!(read_root(&[]).is_err());
    }

    #[test]
    fn enforces_allocation_depth_and_string_limits() {
        // list of 10_000 bytes takes ~10 KB on disk, must fail under a 1 KiB alloc cap
        let mut raw = vec![10, 0, 0, 9, 0, 1, b'a', 1];
        raw.extend_from_slice(&10_000i32.to_be_bytes());
        raw.extend(std::iter::repeat_n(0u8, 10_000));
        raw.push(0);
        assert!(read_root_with_limit(&raw, 64 * 1024, 1024).is_err());

        // TAG_End list with huge claimed length must be rejected (no allocation)
        let mut end_list = vec![10, 0, 0, 9, 0, 1, b'e', 0];
        end_list.extend_from_slice(&1_000_000i32.to_be_bytes());
        end_list.push(0);
        assert!(read_root_with_limit(&end_list, 1024, 1024).is_err());

        // nesting beyond MAX_DEPTH is rejected on read
        let mut deep = Vec::new();
        deep.extend_from_slice(&[10, 0, 0]);
        for _ in 0..=MAX_DEPTH {
            deep.extend_from_slice(&[10, 0, 1, b'a']);
        }
        deep.extend(std::iter::repeat_n(0u8, MAX_DEPTH + 2));
        assert!(read_root(&deep).is_err());

        // >65535-byte string must fail instead of silently truncating its u16 length
        let mut big = Compound::new();
        big.insert("s".into(), Tag::String("x".repeat(70_000)));
        assert!(write_root("", &big, Compression::None).is_err());
    }
}
