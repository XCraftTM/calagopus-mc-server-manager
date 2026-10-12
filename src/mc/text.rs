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

/// Reads a text component from either representation. Plain strings that are not valid JSON are
/// treated as literal text.
pub fn read_any(tag: &Tag, stored_as_json: bool) -> Value {
    match tag {
        Tag::String(s) if stored_as_json => serde_json::from_str(s).unwrap_or_else(|_| Value::String(s.clone())),
        other => nbt_to_json(other),
    }
}

pub fn write_any(value: &Value, as_json: bool) -> Tag {
    if as_json {
        Tag::String(serde_json::to_string(value).unwrap_or_default())
    } else {
        json_to_nbt(value)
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
