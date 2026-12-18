//! The config editor: server, plugin and mod config files as typed settings (with descriptions,
//! the defaults of the running build from mcjars.app, and validation by the default's type) or as
//! text, and NBT files (`level.dat`, player data, saved data) as a tree.
//!
//! Typed changes edit the file's text line by line, so comments and layout stay as they are; only
//! single-line values are edited that way (lists and blocks go through the text editor).

use crate::{
    ctx::Ctx,
    mc::fs::{self, ServerFs},
    nbt::{self, Compound, Tag},
};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::LazyLock;

const MAX_TEXT: u64 = 2 * 1024 * 1024;
const MAX_NBT: u64 = 16 * 1024 * 1024;
const TEXT_EXT: &[&str] = &["yml", "yaml", "toml", "json", "json5", "properties", "conf", "cfg", "ini", "txt", "hocon", "snbt", "mcmeta"];
const NBT_EXT: &[&str] = &["dat", "nbt", "dat_old"];

/// Descriptions (and choices / ranges) of well-known settings, by file and dotted key.
static DOCS: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("assets/config-docs.json")).unwrap_or(Value::Null));

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    Properties,
    Yaml,
    Toml,
    Json,
    Text,
    Nbt,
}

pub fn format_of(path: &str) -> Option<Format> {
    let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
    let ext = name.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    // `eula=true`: written like server.properties
    if name == "eula.txt" {
        return Some(Format::Properties);
    }
    Some(match ext {
        "properties" => Format::Properties,
        "yml" | "yaml" => Format::Yaml,
        "toml" => Format::Toml,
        "json" | "mcmeta" => Format::Json,
        e if NBT_EXT.contains(&e) => Format::Nbt,
        e if TEXT_EXT.contains(&e) => Format::Text,
        _ => return None,
    })
}

/// A path the editor may open: inside the server, no tricks, not the extension's own folder.
pub fn safe_path(path: &str) -> anyhow::Result<String> {
    let p = fs::join(&[path]);
    if p.is_empty() || p.len() > 400 || path.contains("..") || path.contains('\\') || path.contains('\0') || p.starts_with(".mcmanager") {
        anyhow::bail!("invalid path");
    }
    Ok(p)
}

// ---------------------------------------------------------------- browsing

#[derive(Serialize, utoipa::ToSchema)]
pub struct DirEntry {
    pub name: String,
    pub path: String,
    pub directory: bool,
    pub size: u64,
    pub modified: i64,
    pub format: Option<Format>,
    /// A file with typed settings (a known server config).
    pub known: bool,
}

/// Config files the server software writes (shown first).
const KNOWN: &[&str] = &[
    "server.properties",
    "pumpkin.toml",
    "bukkit.yml",
    "spigot.yml",
    "config/paper-global.yml",
    "config/paper-world-defaults.yml",
    "paper.yml",
    "purpur.yml",
    "pufferfish.yml",
    "config/leaf-global.yml",
    "velocity.toml",
    "config.yml",
    "waterfall.yml",
    "commands.yml",
    "permissions.yml",
    "help.yml",
    "eula.txt",
    "ops.json",
    "whitelist.json",
    "banned-players.json",
    "banned-ips.json",
    "usercache.json",
    "data/ops.json",
    "data/whitelist.json",
    "data/banned-players.json",
    "data/banned-ips.json",
    "data/usercache.json",
];

/// Folders the browser starts with: the server root (config files), plugins, mod configs, worlds.
pub async fn list(ctx: &Ctx, dir: &str) -> anyhow::Result<Vec<DirEntry>> {
    let dir = if dir.is_empty() { String::new() } else { safe_path(dir)? };
    let fs: &dyn ServerFs = &ctx.fs;
    let entries = fs.list(&dir).await?.ok_or_else(|| anyhow::anyhow!("{dir} not found"))?;
    let mut out: Vec<DirEntry> = entries
        .into_iter()
        .filter(|e| !e.name.starts_with('.'))
        .filter_map(|e| {
            let path = fs::join(&[&dir, &e.name]);
            let format = if e.directory { None } else { format_of(&e.name) };
            if !e.directory && format.is_none() {
                return None;
            }
            // chunk data and logs aren't configs
            if e.directory && ["region", "entities", "poi", "logs", "crash-reports", "libraries", "versions", "cache", "mods", "backups"].contains(&e.name.as_str()) {
                return None;
            }
            Some(DirEntry { known: KNOWN.contains(&path.as_str()), name: e.name, path, directory: e.directory, size: e.size, modified: e.modified, format })
        })
        .collect();
    out.sort_by(|a, b| b.known.cmp(&a.known).then(b.directory.cmp(&a.directory)).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(out)
}

// ---------------------------------------------------------------- reading

#[derive(Serialize, utoipa::ToSchema)]
pub struct Entry {
    /// Keys from the root (a dotted name could be ambiguous).
    pub path: Vec<String>,
    #[schema(value_type = Object)]
    pub value: Value,
    /// The value in a fresh file of this build (mcjars.app), if known.
    #[schema(value_type = Option<Object>)]
    pub default: Option<Value>,
    /// `bool`, `int`, `float`, `string`, `list`, `map`, `null`
    pub kind: &'static str,
    /// Editable in the settings view: a single-line value or a list of them (else through the text).
    pub editable: bool,
    /// For lists of single values: the type of their items (`bool`, `int`, `float`, `string`).
    pub item_kind: Option<&'static str>,
    pub description: Option<String>,
    pub choices: Option<Vec<String>>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// Only in the defaults (the file doesn't set it).
    pub missing: bool,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ConfigFile {
    pub path: String,
    pub format: Format,
    pub text: String,
    /// SHA-256 of the text read (saves are refused when the file changed since).
    pub sha256: String,
    pub entries: Vec<Entry>,
    /// The file as a fresh server of this build writes it, from mcjars.app.
    pub defaults_text: Option<String>,
    /// Both sides with sorted keys and without comments, so the diff shows only values.
    pub diff_current: Option<String>,
    pub diff_default: Option<String>,
    pub parse_error: Option<String>,
    pub running: bool,
}

fn sha256_hex(s: &[u8]) -> String {
    use sha2::Digest;
    hex::encode(sha2::Sha256::digest(s))
}

/// Parses the text into a JSON tree (properties: a flat map of strings).
pub fn parse(format: Format, text: &str) -> anyhow::Result<Value> {
    Ok(match format {
        Format::Properties => Value::Object(crate::mc::world::parse_properties(text).into_iter().map(|(k, v)| (k, Value::String(v))).collect()),
        Format::Yaml => {
            if text.trim().is_empty() {
                Value::Object(Default::default())
            } else {
                serde_json::to_value(serde_norway::from_str::<serde_norway::Value>(text)?)?
            }
        }
        Format::Toml => serde_json::to_value(text.parse::<toml::Table>()?)?,
        Format::Json => serde_json::from_str(text)?,
        Format::Text | Format::Nbt => Value::Null,
    })
}

fn kind_of(v: &Value) -> &'static str {
    match v {
        Value::Bool(_) => "bool",
        Value::Number(n) if n.is_f64() => "float",
        Value::Number(_) => "int",
        Value::String(_) => "string",
        Value::Array(_) => "list",
        Value::Object(_) => "map",
        Value::Null => "null",
    }
}

/// The item type of a list of single values; `None` when it holds lists or sections.
fn list_item_kind(items: &[Value]) -> Option<&'static str> {
    if items.iter().any(|i| matches!(i, Value::Array(_) | Value::Object(_))) {
        return None;
    }
    let kinds: Vec<&str> = items.iter().filter(|i| !i.is_null()).map(kind_of).collect();
    Some(match () {
        _ if kinds.is_empty() => "string",
        _ if kinds.iter().all(|k| *k == "bool") => "bool",
        _ if kinds.iter().all(|k| *k == "int") => "int",
        _ if kinds.iter().all(|k| matches!(*k, "int" | "float")) => "float",
        _ => "string",
    })
}

/// Leaves of the tree (lists count as leaves), in file order.
fn flatten(v: &Value, prefix: &mut Vec<String>, out: &mut Vec<(Vec<String>, Value)>) {
    match v {
        Value::Object(m) if !m.is_empty() => {
            for (k, child) in m {
                prefix.push(k.clone());
                flatten(child, prefix, out);
                prefix.pop();
            }
        }
        _ if !prefix.is_empty() => out.push((prefix.clone(), v.clone())),
        _ => {}
    }
}

/// Highest integer JavaScript numbers represent without rounding (2^53 - 1).
const MAX_SAFE_INT: i64 = (1i64 << 53) - 1;

/// Properties keep every value as text: typed by the default (or the value) for the editor.
fn typed_property(v: &str) -> Value {
    match v {
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        _ => v
            .parse::<i64>()
            .ok()
            .filter(|n| n.abs() <= MAX_SAFE_INT)
            .map(Value::from)
            .unwrap_or_else(|| Value::String(v.to_string())),
    }
}

fn is_unsafe_js_int(v: &Value) -> bool {
    match v {
        Value::Number(n) => n.as_i64().is_some_and(|i| i.abs() > MAX_SAFE_INT) || n.as_u64().is_some_and(|u| u > MAX_SAFE_INT as u64),
        Value::Array(a) => a.iter().any(is_unsafe_js_int),
        _ => false,
    }
}

/// Decodes a config file's bytes without corrupting non-UTF-8 characters: Java `.properties`
/// accepts ISO-8859-1; all other formats require valid UTF-8.
fn decode_config(format: Format, bytes: &[u8]) -> anyhow::Result<String> {
    if format == Format::Properties {
        return Ok(crate::mc::world::decode_properties(bytes));
    }
    std::str::from_utf8(bytes)
        .map(str::to_string)
        .map_err(|_| anyhow::anyhow!("this file is not valid UTF-8; convert it to UTF-8 before editing"))
}

/// The docs entry of a key: the file's own list, then the generic spigot/purpur world sections.
fn doc_for(file: &str, path: &[String]) -> Option<&'static Value> {
    let docs = DOCS.get(file)?;
    let key = path.join(".");
    if let Some(d) = docs.get(&key) {
        return Some(d);
    }
    // `world-settings.<world>.x` is documented as `world-settings.default.x`
    if path.len() > 2 && path[0] == "world-settings" {
        let generic = format!("world-settings.default.{}", path[2..].join("."));
        return docs.get(&generic);
    }
    None
}

fn docs_name(path: &str) -> &str {
    // per-world Paper overrides use the world defaults' descriptions
    if path.ends_with("/paper-world.yml") {
        return "config/paper-world-defaults.yml";
    }
    path
}

/// Default config files of the running build (mcjars.app, by the jar's hash), by location.
async fn defaults(ctx: &Ctx) -> IndexMap<String, String> {
    if !ctx.settings.mcjars_lookups {
        return IndexMap::new();
    }
    let Ok(info) = ctx.info(false).await else { return IndexMap::new() };
    let Some(hash) = info.jar_sha256.clone() else { return IndexMap::new() };
    let key = format!("dev.xcrafttm.mcmanager::mcjars::configs::{hash}");
    #[derive(Serialize, Deserialize)]
    struct Cached(IndexMap<String, String>);
    let client = ctx.state.client.clone();
    let result: anyhow::Result<Cached> = crate::content::cached(&ctx.state, &key, 86400, false, || async move {
        let url = format!("https://mcjars.app/api/v3/builds/{hash}/configs");
        let v: Value = client.get(&url).timeout(std::time::Duration::from_secs(15)).send().await?.json().await?;
        let mut out = IndexMap::new();
        for c in v["configs"].as_array().into_iter().flatten() {
            if let (Some(loc), Some(val)) = (c["location"].as_str(), c["value"].as_str()) {
                out.insert(loc.to_string(), val.to_string());
            }
        }
        Ok(Cached(out))
    })
    .await;
    result.map(|c| c.0).unwrap_or_default()
}

pub async fn read(ctx: &Ctx, path: &str) -> anyhow::Result<ConfigFile> {
    let path = safe_path(path)?;
    let format = format_of(&path).ok_or_else(|| anyhow::anyhow!("not a config file"))?;
    if format == Format::Nbt {
        anyhow::bail!("NBT files open in the NBT editor");
    }
    let fs: &dyn ServerFs = &ctx.fs;
    let bytes = fs.read(&path, MAX_TEXT).await?.ok_or_else(|| anyhow::anyhow!("{path} not found"))?;
    let text = decode_config(format, &bytes)?;
    let defaults_text = defaults(ctx).await.shift_remove(&path);
    let (tree, parse_error) = match parse(format, &text) {
        Ok(t) => (t, None),
        Err(e) => (Value::Null, Some(format!("{e:#}"))),
    };
    let default_tree = defaults_text.as_deref().and_then(|t| parse(format, t).ok());
    let mut current = Vec::new();
    flatten(&tree, &mut Vec::new(), &mut current);
    let mut defaults_flat = Vec::new();
    if let Some(d) = &default_tree {
        flatten(d, &mut Vec::new(), &mut defaults_flat);
    }
    let docs_file = docs_name(&path);
    let props = format == Format::Properties;
    let mut entries: Vec<Entry> = Vec::new();
    let mut add = |path: Vec<String>, value: Value, default: Option<Value>, missing: bool| {
        let (value, default) = if props {
            (value.as_str().map(typed_property).unwrap_or(value), default.map(|d| d.as_str().map(typed_property).unwrap_or(d)))
        } else {
            (value, default)
        };
        // the type the build uses wins (a property set to "" is still a number)
        let kind = match (&default, &value) {
            (Some(d), _) if !d.is_null() => kind_of(d),
            (_, v) => kind_of(v),
        };
        let doc = doc_for(docs_file, &path);
        let text_doc = doc.and_then(|d| d.as_str().or_else(|| d["desc"].as_str())).map(str::to_string);
        let choices = doc.and_then(|d| d["choices"].as_array()).map(|a| a.iter().filter_map(|c| c.as_str().map(str::to_string)).collect());
        // a list's item type: from its items, else from the default's
        let item_kind = match (&value, &default) {
            (Value::Array(a), _) if !a.is_empty() => list_item_kind(a),
            (Value::Array(_), Some(Value::Array(d))) => list_item_kind(d),
            (Value::Array(_), _) => Some("string"),
            _ => None,
        };
        let editable = !missing
            && !is_unsafe_js_int(&value)
            && (!props
                && match &value {
                    Value::Array(_) => item_kind.is_some(),
                    Value::Object(_) => false,
                    _ => matches!(kind, "bool" | "int" | "float" | "string" | "null"),
                }
                || props);
        entries.push(Entry {
            item_kind,
            min: doc.and_then(|d| d["min"].as_f64()),
            max: doc.and_then(|d| d["max"].as_f64()),
            path,
            value,
            default,
            kind,
            editable,
            description: text_doc,
            choices,
            missing,
        });
    };
    // mcjars.app writes random values (structure seeds) as "xxx": no default for those
    defaults_flat.retain(|(_, v)| v.as_str() != Some("xxx"));
    for (p, v) in &current {
        let d = defaults_flat.iter().find(|(k, _)| k == p).map(|(_, v)| v.clone());
        add(p.clone(), v.clone(), d, false);
    }
    for (p, d) in &defaults_flat {
        if !current.iter().any(|(k, _)| k == p) {
            add(p.clone(), Value::Null, Some(d.clone()), true);
        }
    }
    let (diff_current, diff_default) = match &default_tree {
        Some(d) if parse_error.is_none() => (normalized(format, &tree), normalized(format, d)),
        _ => (None, None),
    };
    Ok(ConfigFile {
        diff_current,
        diff_default,
        sha256: sha256_hex(text.as_bytes()),
        path,
        format,
        text,
        entries,
        defaults_text,
        parse_error,
        running: crate::quick_settings::running(ctx).await,
    })
}

fn sort_keys(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort();
            Value::Object(keys.into_iter().map(|k| (k.clone(), sort_keys(&m[k]))).collect())
        }
        Value::Array(a) => Value::Array(a.iter().map(sort_keys).collect()),
        // `2048.0` and `2048` are the same setting
        Value::Number(n) if n.is_f64() && n.as_f64().is_some_and(|f| f.fract() == 0.0 && f.abs() < 1e15) => Value::from(n.as_f64().unwrap() as i64),
        other => other.clone(),
    }
}

/// The tree in its format with sorted keys (for a diff of values only).
fn normalized(format: Format, tree: &Value) -> Option<String> {
    let sorted = sort_keys(tree);
    match format {
        Format::Properties => Some(
            sorted.as_object()?.iter().map(|(k, v)| format!("{k}={}\n", v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()))).collect(),
        ),
        Format::Yaml => serde_norway::to_string(&sorted).ok(),
        Format::Toml => toml::to_string(&serde_json::from_value::<toml::Table>(sorted).ok()?).ok(),
        Format::Json => serde_json::to_string_pretty(&sorted).ok(),
        _ => None,
    }
}

// ---------------------------------------------------------------- writing

fn check_base(text: &str, base: Option<&str>) -> anyhow::Result<()> {
    if let Some(b) = base
        && sha256_hex(text.as_bytes()) != b
    {
        anyhow::bail!("the file changed on the server since it was opened; reload it");
    }
    Ok(())
}

/// Saves the whole text (after checking its syntax).
pub async fn write_text(ctx: &Ctx, path: &str, text: &str, base: Option<&str>) -> anyhow::Result<String> {
    let path = safe_path(path)?;
    let format = format_of(&path).ok_or_else(|| anyhow::anyhow!("not a config file"))?;
    if format == Format::Nbt {
        anyhow::bail!("NBT files are saved by the NBT editor");
    }
    if text.len() as u64 > MAX_TEXT {
        anyhow::bail!("the file is too large");
    }
    parse(format, text).map_err(|e| anyhow::anyhow!("not saved, the file has a syntax error: {e:#}"))?;
    let fs: &dyn ServerFs = &ctx.fs;
    if let Some(current) = fs.read(&path, MAX_TEXT).await? {
        let current_text = decode_config(format, &current)?;
        check_base(&current_text, base)?;
    }
    fs.write(&path, text.as_bytes().to_vec()).await?;
    if path == "server.properties" || path == crate::pumpkin::CONFIG {
        ctx.invalidate();
    }
    Ok(sha256_hex(text.as_bytes()))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct Change {
    pub path: Vec<String>,
    #[schema(value_type = Object)]
    pub value: Value,
}

/// Applies typed changes to the text, keeping comments and layout.
pub fn apply(format: Format, text: &str, changes: &[Change]) -> anyhow::Result<String> {
    let mut text = text.to_string();
    for c in changes {
        if c.path.is_empty() || c.path.iter().any(|k| k.is_empty() || k.contains(['\n', '\r'])) {
            anyhow::bail!("invalid key");
        }
        if matches!(c.value, Value::Object(_)) {
            anyhow::bail!("{}: sections are edited as text", c.path.join("."));
        }
        if let Value::Array(items) = &c.value
            && (format == Format::Properties || list_item_kind(items).is_none())
        {
            anyhow::bail!("{}: this list is edited as text", c.path.join("."));
        }
        text = match format {
            Format::Properties => {
                let value = match &c.value {
                    Value::String(s) => s.clone(),
                    Value::Null => String::new(),
                    other => other.to_string(),
                };
                if value.contains(['\n', '\r']) {
                    anyhow::bail!("{}: one line only", c.path.join("."));
                }
                let mut changes = IndexMap::new();
                changes.insert(c.path.join("."), value);
                crate::quick_settings::set_properties(&text, &changes)
            }
            Format::Yaml => match &c.value {
                Value::Array(items) => yaml_set_list(&text, &c.path, items)?,
                v => yaml_set(&text, &c.path, &yaml_scalar(v)?)?,
            },
            Format::Toml => toml_set(&text, &c.path, &toml_scalar(&c.value)?)?,
            Format::Json => {
                let mut tree: Value = serde_json::from_str(&text)?;
                let mut node = &mut tree;
                for k in &c.path[..c.path.len() - 1] {
                    node = node.get_mut(k).ok_or_else(|| anyhow::anyhow!("{} not found", c.path.join(".")))?;
                }
                let last = c.path.last().unwrap();
                let obj = node.as_object_mut().ok_or_else(|| anyhow::anyhow!("{} not found", c.path.join(".")))?;
                if !obj.contains_key(last) {
                    anyhow::bail!("{} not found", c.path.join("."));
                }
                obj.insert(last.clone(), c.value.clone());
                serde_json::to_string_pretty(&tree)? + "\n"
            }
            _ => anyhow::bail!("this file has no settings"),
        };
    }
    // the result must still be valid
    parse(format, &text)?;
    Ok(text)
}

pub async fn write_changes(ctx: &Ctx, path: &str, changes: &[Change], base: Option<&str>) -> anyhow::Result<String> {
    let path = safe_path(path)?;
    let format = format_of(&path).ok_or_else(|| anyhow::anyhow!("not a config file"))?;
    let fs: &dyn ServerFs = &ctx.fs;
    let current = fs.read(&path, MAX_TEXT).await?.ok_or_else(|| anyhow::anyhow!("{path} not found"))?;
    let current = decode_config(format, &current)?;
    check_base(&current, base)?;
    // the documented limits
    for c in changes {
        if let Some(doc) = doc_for(docs_name(&path), &c.path) {
            let n = match &c.value {
                Value::Number(n) => n.as_f64(),
                Value::String(s) => s.parse::<f64>().ok(),
                _ => None,
            };
            if let Some(n) = n
                && (doc["min"].as_f64().is_some_and(|m| n < m) || doc["max"].as_f64().is_some_and(|m| n > m))
            {
                anyhow::bail!("{}: between {} and {}", c.path.join("."), doc["min"], doc["max"]);
            }
            if let (Some(choices), Some(v)) = (doc["choices"].as_array(), c.value.as_str())
                && !choices.iter().any(|ch| ch.as_str().is_some_and(|c| c.eq_ignore_ascii_case(v)))
            {
                anyhow::bail!("{}: one of {}", c.path.join("."), choices.iter().filter_map(|c| c.as_str()).collect::<Vec<_>>().join(", "));
            }
        }
    }
    let text = apply(format, &current, changes)?;
    fs.write(&path, text.as_bytes().to_vec()).await?;
    if path == "server.properties" || path == crate::pumpkin::CONFIG {
        ctx.invalidate();
    }
    Ok(sha256_hex(text.as_bytes()))
}

fn yaml_scalar(v: &Value) -> anyhow::Result<String> {
    Ok(match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => {
            if s.contains(['\n', '\r']) {
                anyhow::bail!("one line only");
            }
            yaml_quote(s)
        }
        _ => anyhow::bail!("not a single value"),
    })
}

/// A string as YAML for SnakeYAML (YAML 1.1, which Bukkit uses): quoted when it would read as
/// something else (`yes`, `off`, `~`, numbers, `1_000`, `20:00`, `.inf`, ISO dates) or holds YAML syntax.
fn yaml_quote(s: &str) -> String {
    let lower = s.to_lowercase();
    let special = [
        "y", "n", "yes", "no", "on", "off", "true", "false", "null", "~", ".inf", "+.inf", "-.inf", ".nan",
    ]
    .contains(&lower.as_str());
    let no_underscores = s.replace('_', "");
    let numeric = s.parse::<f64>().is_ok()
        || (s.contains('_') && !no_underscores.is_empty() && no_underscores.parse::<f64>().is_ok())
        || lower.starts_with("0x")
        || lower.starts_with("0o")
        || lower.starts_with("0b");
    // YAML 1.1 sexagesimal (`20:00`, `1:2:3`) and ISO dates (`2026-12-18`)
    let sexagesimal = s.contains(':') && s.split(':').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit() || c == '.'));
    let iso_date = s.len() >= 10
        && s.as_bytes()[4] == b'-'
        && s.as_bytes()[7] == b'-'
        && s[..4].bytes().all(|b| b.is_ascii_digit())
        && s[5..7].bytes().all(|b| b.is_ascii_digit())
        && s[8..10].bytes().all(|b| b.is_ascii_digit());
    let syntax = s.is_empty()
        || s.starts_with([' ', '-', '+', '?', ':', ',', '[', ']', '{', '}', '#', '&', '*', '!', '|', '>', '\'', '"', '%', '@', '`'])
        || s.ends_with(' ')
        || s.contains(": ")
        || s.contains(" #")
        || s.ends_with(':');
    if special || numeric || sexagesimal || iso_date || syntax {
        format!("'{}'", s.replace('\'', "''"))
    } else {
        s.to_string()
    }
}

fn toml_scalar(v: &Value) -> anyhow::Result<String> {
    Ok(match v {
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => toml::Value::String(s.clone()).to_string(),
        Value::Array(items) => format!("[{}]", items.iter().map(toml_scalar).collect::<anyhow::Result<Vec<_>>>()?.join(", ")),
        _ => anyhow::bail!("not a single value"),
    })
}

/// A YAML key as written (`'a.b'`, `"x"` or plain).
fn unquote(k: &str) -> String {
    let k = k.trim();
    if (k.starts_with('\'') && k.ends_with('\'') || k.starts_with('"') && k.ends_with('"')) && k.len() >= 2 {
        k[1..k.len() - 1].to_string()
    } else {
        k.to_string()
    }
}

/// Where a value's trailing comment starts (` #`), outside quotes.
fn comment_start(s: &str) -> Option<usize> {
    let mut quote: Option<char> = None;
    let bytes: Vec<char> = s.chars().collect();
    let mut byte_pos = 0;
    for (i, c) in bytes.iter().enumerate() {
        match (quote, c) {
            (None, '\'' | '"') => quote = Some(*c),
            (Some(q), c) if *c == q => quote = None,
            (None, '#') if i == 0 || bytes[i - 1].is_whitespace() => return Some(byte_pos),
            _ => {}
        }
        byte_pos += c.len_utf8();
    }
    None
}

/// The line of the key at `path` in YAML text: (line index, indent, byte offset of the colon in
/// the trimmed line).
fn yaml_find(lines: &[String], path: &[String]) -> Option<(usize, usize, usize)> {
    let mut stack: Vec<(usize, String)> = Vec::new();
    for (n, line) in lines.iter().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('-') || trimmed.starts_with("---") {
            continue;
        }
        let indent = line.len() - trimmed.len();
        // `key: value` with the key possibly quoted
        let colon = {
            let mut quote = None;
            let mut found = None;
            for (i, c) in trimmed.char_indices() {
                match (quote, c) {
                    (None, '\'' | '"') if i == 0 => quote = Some(c),
                    (Some(q), c) if c == q => quote = None,
                    (None, ':') if trimmed[i + 1..].is_empty() || trimmed[i + 1..].starts_with(' ') => {
                        found = Some(i);
                        break;
                    }
                    _ => {}
                }
            }
            found
        };
        let Some(colon) = colon else { continue };
        let key = unquote(&trimmed[..colon]);
        while stack.last().is_some_and(|(i, _)| *i >= indent) {
            stack.pop();
        }
        stack.push((indent, key));
        if stack.len() == path.len() && stack.iter().map(|(_, k)| k).eq(path.iter()) {
            return Some((n, indent, colon));
        }
    }
    None
}

fn join_lines(lines: &[String], like: &str) -> String {
    let mut out = lines.join("\n");
    if like.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// The trailing comment of a value (` # …`), with a leading space, or nothing.
fn trailing_comment(rest: &str) -> String {
    comment_start(rest).map(|i| format!(" {}", rest[i..].trim_start())).unwrap_or_default()
}

/// Replaces the single-line value at `path` in YAML text.
pub fn yaml_set(text: &str, path: &[String], value: &str) -> anyhow::Result<String> {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let (n, indent, colon) = yaml_find(&lines, path).ok_or_else(|| anyhow::anyhow!("{} not found in the file", path.join(".")))?;
    let line = &lines[n];
    let trimmed = &line[indent..];
    let rest = &trimmed[colon + 1..];
    let value_part = rest[..comment_start(rest).unwrap_or(rest.len())].trim();
    if value_part.is_empty() || value_part.starts_with('|') || value_part.starts_with('>') || value_part.starts_with('&') {
        anyhow::bail!("{} is a block value; edit it as text", path.join("."));
    }
    // refuse scalars folded onto continuation lines: replacing only line `n` would leave the tail behind
    let unclosed_quote = (value_part.starts_with('\'') && (value_part.len() < 2 || !value_part.ends_with('\'')))
        || (value_part.starts_with('"') && (value_part.len() < 2 || !value_part.ends_with('"')));
    let has_continuation = lines.iter().skip(n + 1).find_map(|next| {
        let t = next.trim_start();
        if t.is_empty() || t.starts_with('#') {
            None
        } else {
            let next_indent = next.len() - t.len();
            Some(next_indent > indent)
        }
    }) == Some(true);
    if unclosed_quote || has_continuation {
        anyhow::bail!("{} spans several lines; edit it as text", path.join("."));
    }
    lines[n] = format!("{}{}: {}{}", &line[..indent], &trimmed[..colon], value, trailing_comment(rest));
    Ok(join_lines(&lines, text))
}

/// A list item for YAML flow style (`[a, 'b, c']`): also quoted when it holds flow syntax.
fn yaml_flow_scalar(v: &Value) -> anyhow::Result<String> {
    let s = yaml_scalar(v)?;
    Ok(if v.is_string() && !s.starts_with('\'') && s.contains([',', '[', ']', '{', '}']) { format!("'{}'", s.replace('\'', "''")) } else { s })
}

/// Replaces the list at `path` in YAML text: block lists (`- a` lines, comments between them go)
/// stay block lists, flow lists (`[a, b]`) stay flow lists; an empty list is written as `[]`.
pub fn yaml_set_list(text: &str, path: &[String], items: &[Value]) -> anyhow::Result<String> {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let (n, indent, colon) = yaml_find(&lines, path).ok_or_else(|| anyhow::anyhow!("{} not found in the file", path.join(".")))?;
    let line = lines[n].clone();
    let trimmed = &line[indent..];
    let key = &trimmed[..colon];
    let rest = &trimmed[colon + 1..];
    let value_part = rest[..comment_start(rest).unwrap_or(rest.len())].trim();
    let prefix = &line[..indent];
    if value_part.starts_with('[') {
        // flow list, possibly over several lines
        let mut depth = 0i32;
        let mut end = n;
        'scan: for (i, l) in lines.iter().enumerate().skip(n) {
            let part = if i == n { value_part } else { l.as_str() };
            let mut quote = None;
            for c in part.chars() {
                match (quote, c) {
                    (None, '\'' | '"') => quote = Some(c),
                    (Some(q), c) if c == q => quote = None,
                    (None, '[') => depth += 1,
                    (None, ']') => {
                        depth -= 1;
                        if depth == 0 {
                            end = i;
                            break 'scan;
                        }
                    }
                    _ => {}
                }
            }
            end = i;
        }
        let comment = if end == n { trailing_comment(rest) } else { trailing_comment(&lines[end]) };
        let flow = items.iter().map(yaml_flow_scalar).collect::<anyhow::Result<Vec<_>>>()?.join(", ");
        lines.splice(n..=end, [format!("{prefix}{key}: [{flow}]{comment}")]);
        return Ok(join_lines(&lines, text));
    }
    if !value_part.is_empty() {
        anyhow::bail!("{} is not a list in the file; edit it as text", path.join("."));
    }
    // block list: the following lines that are deeper or `- ` at the key's indent
    let mut last = n;
    let mut dash_indent = None;
    for (i, l) in lines.iter().enumerate().skip(n + 1) {
        let t = l.trim_start();
        let ind = l.len() - t.len();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if ind > indent || (ind == indent && (t == "-" || t.starts_with("- "))) {
            if dash_indent.is_none() && t.starts_with('-') {
                dash_indent = Some(ind);
            }
            last = i;
        } else {
            break;
        }
    }
    let comment = trailing_comment(rest);
    let mut replacement = Vec::new();
    if items.is_empty() {
        replacement.push(format!("{prefix}{key}: []{comment}"));
    } else {
        replacement.push(format!("{prefix}{key}:{comment}"));
        let dash = " ".repeat(dash_indent.unwrap_or(indent + 2));
        for item in items {
            replacement.push(format!("{dash}- {}", yaml_scalar(item)?));
        }
    }
    lines.splice(n..=last, replacement);
    Ok(join_lines(&lines, text))
}

/// Replaces `key = value` at `path` (tables from `[a.b]` headers) in TOML text.
pub fn toml_set(text: &str, path: &[String], value: &str) -> anyhow::Result<String> {
    let mut table: Vec<String> = Vec::new();
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    for n in 0..lines.len() {
        let line = lines[n].clone();
        let trimmed = line.trim();
        if trimmed.starts_with('[') && !trimmed.starts_with("[[") {
            let inner = trimmed.trim_start_matches('[').split(']').next().unwrap_or("");
            table = inner.split('.').map(unquote).collect();
            continue;
        }
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some(eq) = trimmed.find('=') else { continue };
        let key_parts: Vec<String> = trimmed[..eq].trim().split('.').map(unquote).collect();
        let full: Vec<&String> = table.iter().chain(key_parts.iter()).collect();
        if full.len() == path.len() && full.iter().zip(path).all(|(a, b)| *a == b) {
            let rest = &trimmed[eq + 1..];
            let v = rest.trim();
            if v.starts_with("\"\"\"") || v.starts_with("'''") {
                anyhow::bail!("{} spans several lines; edit it as text", path.join("."));
            }
            // an array over several lines ends at its closing bracket
            let mut end = n;
            if v.starts_with('[') {
                let mut depth = 0i32;
                let mut quote = None;
                'scan: for (i, l) in lines.iter().enumerate().skip(n) {
                    let part = if i == n { v } else { l.as_str() };
                    let mut chars = part.chars().peekable();
                    while let Some(c) = chars.next() {
                        match (quote, c) {
                            (None, '#') => break,
                            (None, '\'' | '"') => quote = Some(c),
                            (Some('"'), '\\') => {
                                chars.next();
                            }
                            (Some(q), c) if c == q => quote = None,
                            (None, '[') => depth += 1,
                            (None, ']') => {
                                depth -= 1;
                                if depth == 0 {
                                    end = i;
                                    break 'scan;
                                }
                            }
                            _ => {}
                        }
                    }
                    end = i;
                }
                if depth != 0 {
                    anyhow::bail!("{}: the array never closes", path.join("."));
                }
            }
            let comment = trailing_comment(if end == n { rest } else { &lines[end] });
            let indent = &line[..line.len() - line.trim_start().len()];
            lines.splice(n..=end, [format!("{indent}{} = {value}{comment}", trimmed[..eq].trim())]);
            return Ok(join_lines(&lines, text));
        }
    }
    anyhow::bail!("{} not found in the file", path.join("."))
}

// ---------------------------------------------------------------- NBT

/// A tag as JSON that keeps its type: `{ "type": "int", "value": 5 }`; longs as strings,
/// compounds as `[[key, tag], …]` (keeps the order).
pub fn tag_to_typed(tag: &Tag) -> Value {
    let (t, v) = match tag {
        Tag::Byte(v) => ("byte", json!(v)),
        Tag::Short(v) => ("short", json!(v)),
        Tag::Int(v) => ("int", json!(v)),
        Tag::Long(v) => ("long", json!(v.to_string())),
        Tag::Float(v) => ("float", json!(v)),
        Tag::Double(v) => ("double", json!(v)),
        Tag::String(s) => ("string", json!(s)),
        Tag::ByteArray(a) => ("byte_array", json!(a)),
        Tag::IntArray(a) => ("int_array", json!(a)),
        Tag::LongArray(a) => ("long_array", json!(a.iter().map(|v| v.to_string()).collect::<Vec<_>>())),
        Tag::List(l) => ("list", Value::Array(l.iter().map(tag_to_typed).collect())),
        Tag::Compound(c) => ("compound", Value::Array(c.iter().map(|(k, v)| json!([k, tag_to_typed(v)])).collect())),
    };
    json!({ "type": t, "value": v })
}

pub fn typed_to_tag(v: &Value, depth: usize) -> anyhow::Result<Tag> {
    if depth > 128 {
        anyhow::bail!("nested too deep");
    }
    let t = v["type"].as_str().ok_or_else(|| anyhow::anyhow!("tag without a type"))?;
    let val = &v["value"];
    let int = |min: i64, max: i64| -> anyhow::Result<i64> {
        let n = val.as_i64().or_else(|| val.as_str().and_then(|s| s.trim().parse().ok())).ok_or_else(|| anyhow::anyhow!("{t}: not a number"))?;
        if n < min || n > max {
            anyhow::bail!("{t}: {n} is out of range");
        }
        Ok(n)
    };
    let float = || val.as_f64().or_else(|| val.as_str().and_then(|s| s.trim().parse().ok())).ok_or_else(|| anyhow::anyhow!("{t}: not a number"));
    let items = || val.as_array().ok_or_else(|| anyhow::anyhow!("{t}: not a list"));
    Ok(match t {
        "byte" => Tag::Byte(int(i8::MIN as i64, i8::MAX as i64)? as i8),
        "short" => Tag::Short(int(i16::MIN as i64, i16::MAX as i64)? as i16),
        "int" => Tag::Int(int(i32::MIN as i64, i32::MAX as i64)? as i32),
        "long" => Tag::Long(int(i64::MIN, i64::MAX)?),
        "float" => Tag::Float(float()? as f32),
        "double" => Tag::Double(float()?),
        "string" => Tag::String(val.as_str().ok_or_else(|| anyhow::anyhow!("string: not text"))?.to_string()),
        "byte_array" => Tag::ByteArray(items()?.iter().map(|n| n.as_i64().map(|n| n as i8)).collect::<Option<_>>().ok_or_else(|| anyhow::anyhow!("byte_array: numbers only"))?),
        "int_array" => Tag::IntArray(items()?.iter().map(|n| n.as_i64().map(|n| n as i32)).collect::<Option<_>>().ok_or_else(|| anyhow::anyhow!("int_array: numbers only"))?),
        "long_array" => Tag::LongArray(
            items()?
                .iter()
                .map(|n| n.as_i64().or_else(|| n.as_str().and_then(|s| s.parse().ok())))
                .collect::<Option<_>>()
                .ok_or_else(|| anyhow::anyhow!("long_array: numbers only"))?,
        ),
        "list" => {
            // 1.21.5+ allows heterogeneous lists (wrapped as `{"": value}` on binary write)
            let tags: Vec<Tag> = items()?.iter().map(|i| typed_to_tag(i, depth + 1)).collect::<anyhow::Result<_>>()?;
            Tag::List(tags)
        }
        "compound" => {
            let mut c = Compound::new();
            for pair in items()? {
                let key = pair[0].as_str().ok_or_else(|| anyhow::anyhow!("compound: key missing"))?;
                c.insert(key.to_string(), typed_to_tag(&pair[1], depth + 1)?);
            }
            Tag::Compound(c)
        }
        other => anyhow::bail!("unknown tag type {other}"),
    })
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct NbtFile {
    pub path: String,
    pub root_name: String,
    #[schema(value_type = Object)]
    pub root: Value,
    pub sha256: String,
    pub running: bool,
    /// Files the server keeps in memory and writes back (`level.dat`): saved only while stopped.
    pub needs_stop: bool,
}

fn needs_stop(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with("level.dat")
        || lower.ends_with("level.dat_old")
        || lower.contains("/playerdata/")
        || lower.contains("/players/data/")
        || (lower.contains("/data/") && lower.ends_with(".dat"))
}

pub async fn read_nbt(ctx: &Ctx, path: &str) -> anyhow::Result<NbtFile> {
    let path = safe_path(path)?;
    if format_of(&path) != Some(Format::Nbt) {
        anyhow::bail!("not an NBT file");
    }
    let bytes = ctx.fs.read(&path, MAX_NBT).await?.ok_or_else(|| anyhow::anyhow!("{path} not found"))?;
    let (sha256, root_name, root) = tokio::task::spawn_blocking(move || -> anyhow::Result<(String, String, Value)> {
        let sha = sha256_hex(&bytes);
        let (name, root) = nbt::read_root_with_limit(&bytes, MAX_NBT, 64 * 1024 * 1024)?;
        Ok((sha, name, tag_to_typed(&Tag::Compound(root))))
    })
    .await??;
    Ok(NbtFile {
        sha256,
        root,
        root_name,
        running: crate::quick_settings::running(ctx).await,
        needs_stop: needs_stop(&path),
        path,
    })
}

pub async fn write_nbt(ctx: &Ctx, path: &str, root: &Value, base: Option<&str>) -> anyhow::Result<String> {
    let path = safe_path(path)?;
    if format_of(&path) != Some(Format::Nbt) {
        anyhow::bail!("not an NBT file");
    }
    if needs_stop(&path) && crate::quick_settings::running(ctx).await {
        anyhow::bail!("the server rewrites this file while it runs; stop it to edit this file");
    }
    let fs: &dyn ServerFs = &ctx.fs;
    let current = fs.read(&path, MAX_NBT).await?.ok_or_else(|| anyhow::anyhow!("{path} not found"))?;
    let base_owned = base.map(str::to_string);
    let root_owned = root.clone();
    let (bytes, sha) = tokio::task::spawn_blocking(move || -> anyhow::Result<(Vec<u8>, String)> {
        if let Some(b) = &base_owned
            && sha256_hex(&current) != *b
        {
            anyhow::bail!("the file changed on the server since it was opened; reload it");
        }
        let compression = nbt::detect_compression(&current);
        let (name, _) = nbt::read_root_with_limit(&current, MAX_NBT, 64 * 1024 * 1024)?;
        let Tag::Compound(root) = typed_to_tag(&root_owned, 0)? else { anyhow::bail!("the root must be a compound") };
        let bytes = nbt::write_root(&name, &root, compression)?;
        let sha = sha256_hex(&bytes);
        Ok((bytes, sha))
    })
    .await??;
    fs.write(&path, bytes).await?;
    Ok(sha)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yaml_edits_keep_comments() {
        let text = "# header\nsettings:\n  allow-end: true # end\n  'odd.key': 5\nchunk-gc:\n  period-in-ticks: 600\nlist:\n- a\n";
        let out = yaml_set(text, &["settings".into(), "allow-end".into()], "false").unwrap();
        assert!(out.contains("  allow-end: false # end\n"));
        assert!(out.starts_with("# header\n"));
        let out = yaml_set(&out, &["settings".into(), "odd.key".into()], "7").unwrap();
        assert!(out.contains("  'odd.key': 7\n"));
        let out = yaml_set(&out, &["chunk-gc".into(), "period-in-ticks".into()], "1200").unwrap();
        assert!(out.contains("period-in-ticks: 1200"));
        assert!(yaml_set(text, &["list".into()], "x").is_err());
        assert!(yaml_set(text, &["nope".into()], "x").is_err());
        assert_eq!(yaml_scalar(&json!("yes")).unwrap(), "'yes'");
        assert_eq!(yaml_scalar(&json!("hello")).unwrap(), "hello");
        assert_eq!(yaml_scalar(&json!("off")).unwrap(), "'off'");
        assert_eq!(yaml_scalar(&json!("42")).unwrap(), "'42'");
        assert_eq!(yaml_scalar(&json!("it's")).unwrap(), "it's");
        assert_eq!(yaml_scalar(&json!("a: b")).unwrap(), "'a: b'");
        assert_eq!(yaml_scalar(&json!("&cHi")).unwrap(), "'&cHi'");
        assert_eq!(yaml_scalar(&json!("")).unwrap(), "''");
    }

    #[test]
    fn toml_edits_keep_comments() {
        let text = "# Velocity\nbind = \"0.0.0.0:25577\" # where\n[advanced]\ncompression-threshold = 256\n[servers]\nlobby = \"127.0.0.1:30066\"\ntry = [\n  \"lobby\"\n]\n";
        let out = toml_set(text, &["bind".into()], &toml_scalar(&json!("0.0.0.0:25565")).unwrap()).unwrap();
        assert!(out.contains("bind = \"0.0.0.0:25565\" # where"));
        let out = toml_set(&out, &["advanced".into(), "compression-threshold".into()], "512").unwrap();
        assert!(out.contains("compression-threshold = 512"));
        let out = toml_set(&out, &["servers".into(), "try".into()], &toml_scalar(&json!(["lobby", "hub"])).unwrap()).unwrap();
        assert!(out.contains("try = [\"lobby\", \"hub\"]\n"));
        assert!(!out.contains("  \"lobby\""));
        assert_eq!(parse(Format::Toml, &out).unwrap()["servers"]["try"], json!(["lobby", "hub"]));
    }

    #[test]
    fn yaml_lists() {
        let text = "a:
  names: # who
  - x
  # between
  - y
  other: 1
flow: [1, 2] # nums
empty: []
last:
- q
";
        let out = yaml_set_list(text, &["a".into(), "names".into()], &[json!("x"), json!("yes"), json!("z, w")]).unwrap();
        assert!(out.contains("  names: # who\n  - x\n  - 'yes'\n  - z, w\n  other: 1\n"), "{out}");
        let out = yaml_set_list(&out, &["flow".into()], &[json!(3), json!("a,b")]).unwrap();
        assert!(out.contains("flow: [3, 'a,b'] # nums\n"), "{out}");
        let out = yaml_set_list(&out, &["empty".into()], &[json!(true)]).unwrap();
        assert!(out.contains("empty: [true]\n"), "{out}");
        let out = yaml_set_list(&out, &["last".into()], &[]).unwrap();
        assert!(out.ends_with("last: []\n"), "{out}");
        let tree = parse(Format::Yaml, &out).unwrap();
        assert_eq!(tree["a"]["names"], json!(["x", "yes", "z, w"]));
        assert_eq!(tree["a"]["other"], json!(1));
        assert_eq!(tree["flow"], json!([3, "a,b"]));
        let deep = "language:
  software:
    german:
      key: Hallo
";
        let out = yaml_set(deep, &["language".into(), "software".into(), "german".into(), "key".into()], "Servus").unwrap();
        assert!(out.contains("      key: Servus\n"));
        assert!(apply(Format::Yaml, text, &[Change { path: vec!["a".into(), "names".into()], value: json!([{ "x": 1 }]) }]).is_err());
    }

    #[test]
    fn typed_nbt_round_trip() {
        let mut c = Compound::new();
        c.insert("a".into(), Tag::Long(i64::MAX));
        c.insert("b".into(), Tag::List(vec![Tag::Int(1), Tag::Int(2)]));
        c.insert("z".into(), Tag::Float(1.5));
        let typed = tag_to_typed(&Tag::Compound(c.clone()));
        assert_eq!(typed_to_tag(&typed, 0).unwrap(), Tag::Compound(c));
        assert!(typed_to_tag(&json!({ "type": "byte", "value": 300 }), 0).is_err());
        // 1.21.5+ heterogeneous lists are preserved cleanly
        let mixed = typed_to_tag(&json!({ "type": "list", "value": [{ "type": "int", "value": 1 }, { "type": "string", "value": "x" }] }), 0).unwrap();
        assert_eq!(mixed, Tag::List(vec![Tag::Int(1), Tag::String("x".into())]));
    }

    #[test]
    fn paths_and_formats() {
        assert!(safe_path("../x.yml").is_err());
        assert!(safe_path(".mcmanager/modpack.json").is_err());
        assert_eq!(safe_path("plugins/X/config.yml").unwrap(), "plugins/X/config.yml");
        assert_eq!(format_of("world/level.dat"), Some(Format::Nbt));
        assert_eq!(format_of("server.jar"), None);
        // D12: playerdata and world data/*.dat require stopping the server
        assert!(needs_stop("world/playerdata/abc.dat"));
        assert!(needs_stop("world/data/raids.dat"));
        assert!(!needs_stop("plugins/MyPlugin/cache.dat"));
    }

    #[test]
    fn yaml_quoting_and_folded_and_large_ints() {
        // D11: YAML 1.1 scalars that would parse as sexagesimal/float/date/int must be quoted
        for val in ["20:00", "1_000", ".inf", ".nan", "2026-12-18"] {
            let formatted = yaml_scalar(&json!(val)).unwrap();
            assert!(formatted.starts_with('\''), "{val} -> {formatted}");
        }
        // D11: folded multi-line scalar edit is refused rather than leaving orphaned continuation lines
        let folded = "motd: first line\n  continuation line\nother: 1\n";
        assert!(yaml_set(folded, &["motd".into()], "new").is_err());
        // D12: integers beyond JS safe range (>2^53) stay strings in properties and flagged unsafe for JS editing
        let huge = "9007199254740993";
        assert_eq!(typed_property(huge), json!(huge));
        assert!(is_unsafe_js_int(&json!(9_007_199_254_740_993i64)));
        assert!(!is_unsafe_js_int(&json!(42i64)));
        // D11: non-UTF-8 rejected for YAML, decoded as ISO-8859-1 for .properties
        assert!(decode_config(Format::Yaml, b"motd: \xff").is_err());
        assert_eq!(decode_config(Format::Properties, b"motd=\xa7aHi").unwrap(), "motd=§aHi");
    }
}
