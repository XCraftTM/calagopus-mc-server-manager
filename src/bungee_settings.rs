//! Quick settings of a BungeeCord or Waterfall proxy (`config.yml`): the common options, the first
//! listener's options and the backend servers with the connection order (`priorities`). BungeeCord
//! writes the file itself without comments, so it is read and written as YAML. The proxy reads it
//! at startup.

use crate::{
    ctx::Ctx,
    mc::fs::ServerFs,
    proxy_settings::{BackendServer, ProxyPatch, ProxySettings},
    quick_settings::{Kind, Property, QuickResult},
};
use indexmap::IndexMap;
use serde_norway::{Mapping, Value};

const FILE: &str = "config.yml";
const MAX: u64 = 256 * 1024;

/// Top-level keys, and `listeners.<key>` for the first listener; offered when present in the file.
const OPTIONS: &[(&str, Kind)] = &[
    ("listeners.motd", Kind::Text { max: 1024 }),
    ("listeners.max_players", Kind::Int { min: 0, max: 1_000_000 }),
    ("player_limit", Kind::Int { min: -1, max: 1_000_000 }),
    ("online_mode", Kind::Bool),
    ("ip_forward", Kind::Bool),
    ("enforce_secure_profile", Kind::Bool),
    ("prevent_proxy_connections", Kind::Bool),
    ("listeners.force_default_server", Kind::Bool),
    ("listeners.ping_passthrough", Kind::Bool),
    ("log_commands", Kind::Bool),
    ("log_pings", Kind::Bool),
    ("connection_throttle", Kind::Int { min: 0, max: 600_000 }),
    ("connection_throttle_limit", Kind::Int { min: 0, max: 10_000 }),
    ("network_compression_threshold", Kind::Int { min: -1, max: 65_535 }),
    ("timeout", Kind::Int { min: 0, max: 600_000 }),
    ("listeners.proxy_protocol", Kind::Bool),
    ("listeners.query_enabled", Kind::Bool),
    ("listeners.query_port", Kind::Int { min: 1, max: 65_535 }),
];

fn listener(doc: &Value) -> Option<&Mapping> {
    doc.get("listeners")?.as_sequence()?.first()?.as_mapping()
}

fn lookup<'a>(doc: &'a Value, path: &str) -> Option<&'a Value> {
    match path.strip_prefix("listeners.") {
        Some(key) => listener(doc)?.get(key),
        None => doc.get(path),
    }
}

fn as_string(v: &Value) -> Option<String> {
    Some(match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => return None,
    })
}

pub fn read_text(text: &str) -> anyhow::Result<(Vec<Property>, ProxySettings)> {
    let doc: Value = serde_norway::from_str(text)?;
    let properties = OPTIONS
        .iter()
        .filter_map(|(path, kind)| Some(Property { key: path.to_string(), kind: *kind, value: as_string(lookup(&doc, path)?)? }))
        .collect();
    let mut proxy = ProxySettings::default();
    if let Some(servers) = doc.get("servers").and_then(Value::as_mapping) {
        for (name, v) in servers {
            if let (Some(name), Some(address)) = (name.as_str(), v.get("address").and_then(Value::as_str)) {
                proxy.servers.push(BackendServer { name: name.to_string(), address: address.to_string() });
            }
        }
    }
    if let Some(priorities) = listener(&doc).and_then(|l| l.get("priorities")).and_then(Value::as_sequence) {
        proxy.try_order = priorities.iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
    }
    Ok((properties, proxy))
}

pub async fn read(ctx: &Ctx) -> anyhow::Result<(Vec<Property>, ProxySettings)> {
    let text = crate::mc::fs::read_string(&ctx.fs as &dyn ServerFs, FILE, MAX).await?.ok_or_else(|| anyhow::anyhow!("config.yml not found"))?;
    read_text(&text)
}

fn yaml_value(kind: Kind, value: &str) -> Value {
    match kind {
        Kind::Bool => Value::Bool(value == "true"),
        Kind::Int { .. } => value.parse::<i64>().map(|n| Value::Number(n.into())).unwrap_or_else(|_| Value::String(value.to_string())),
        Kind::Choice { .. } | Kind::Text { .. } => Value::String(value.to_string()),
    }
}

fn set(doc: &mut Value, path: &str, value: Value) -> anyhow::Result<()> {
    let target = match path.strip_prefix("listeners.") {
        Some(key) => {
            let first = doc
                .get_mut("listeners")
                .and_then(Value::as_sequence_mut)
                .and_then(|s| s.first_mut())
                .and_then(Value::as_mapping_mut)
                .ok_or_else(|| anyhow::anyhow!("config.yml has no listener"))?;
            first.insert(Value::String(key.to_string()), value);
            return Ok(());
        }
        None => doc.as_mapping_mut().ok_or_else(|| anyhow::anyhow!("config.yml is not a map"))?,
    };
    target.insert(Value::String(path.to_string()), value);
    Ok(())
}

fn valid_server(s: &BackendServer) -> bool {
    !s.name.is_empty()
        && s.name.len() <= 64
        && s.name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        && !s.address.is_empty()
        && s.address.len() <= 255
        && !s.address.contains(['"', '\\', '\n', '\r', ' '])
}

/// Applies the changes to the file's text (keeping each server's other keys, like `motd` and `restricted`).
pub fn edit(text: &str, properties: &IndexMap<String, String>, patch: &ProxyPatch) -> anyhow::Result<(String, Vec<String>)> {
    let (current, current_proxy) = read_text(text)?;
    let mut doc: Value = serde_norway::from_str(text)?;
    let mut changed = Vec::new();
    for (path, value) in properties {
        let (_, kind) = OPTIONS.iter().find(|(k, _)| k == path).ok_or_else(|| anyhow::anyhow!("{path}: not a quick setting"))?;
        let value = crate::quick_settings::validate(*kind, value).map_err(|e| anyhow::anyhow!("{path}: {e}"))?;
        if current.iter().any(|p| &p.key == path && p.value == value) {
            continue;
        }
        set(&mut doc, path, yaml_value(*kind, &value))?;
        changed.push(path.clone());
    }
    if patch.servers.is_some() || patch.try_order.is_some() {
        let servers = patch.servers.clone().unwrap_or(current_proxy.servers.clone());
        let try_order = patch.try_order.clone().unwrap_or(current_proxy.try_order.clone());
        if servers.len() > 200 || servers.iter().any(|s| !valid_server(s)) {
            anyhow::bail!("servers: names are letters, digits, - and _; addresses look like host:port");
        }
        if try_order.iter().any(|n| !servers.iter().any(|s| &s.name == n)) {
            anyhow::bail!("priorities: every server in the connection order must be in the list");
        }
        if servers != current_proxy.servers || try_order != current_proxy.try_order {
            let old = doc.get("servers").and_then(Value::as_mapping).cloned().unwrap_or_default();
            let mut map = Mapping::new();
            for s in &servers {
                let mut entry = old.get(s.name.as_str()).and_then(Value::as_mapping).cloned().unwrap_or_else(|| {
                    let mut m = Mapping::new();
                    m.insert("motd".into(), Value::String(format!("&1{}", s.name)));
                    m.insert("restricted".into(), Value::Bool(false));
                    m
                });
                entry.insert("address".into(), Value::String(s.address.clone()));
                map.insert(Value::String(s.name.clone()), Value::Mapping(entry));
            }
            set(&mut doc, "servers", Value::Mapping(map))?;
            set(&mut doc, "listeners.priorities", Value::Sequence(try_order.iter().map(|n| Value::String(n.clone())).collect()))?;
            changed.push("servers".into());
        }
    }
    Ok((serde_norway::to_string(&doc)?, changed))
}

pub async fn write(ctx: &Ctx, properties: &IndexMap<String, String>, patch: &ProxyPatch, running: bool) -> anyhow::Result<QuickResult> {
    let fs: &dyn ServerFs = &ctx.fs;
    let text = crate::mc::fs::read_string(fs, FILE, MAX).await?.ok_or_else(|| anyhow::anyhow!("config.yml not found"))?;
    let (out, changed) = edit(&text, properties, patch)?;
    let mut result = QuickResult::default();
    if changed.is_empty() {
        return Ok(result);
    }
    fs.write(FILE, out.into_bytes()).await?;
    // BungeeCord reads config.yml at startup
    if running {
        result.restart = changed;
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"player_limit: -1
ip_forward: false
online_mode: true
listeners:
- query_port: 25577
  motd: '&1Another Bungee server'
  priorities:
  - lobby
  host: 0.0.0.0:25577
  max_players: 1
  force_default_server: false
servers:
  lobby:
    motd: '&1Just another BungeeCord - Forced Host'
    address: localhost:25565
    restricted: false
"#;

    #[test]
    fn reads_and_edits() {
        let (props, proxy) = read_text(SAMPLE).unwrap();
        let get = |k: &str| props.iter().find(|p| p.key == k).map(|p| p.value.clone());
        assert_eq!(get("listeners.motd").as_deref(), Some("&1Another Bungee server"));
        assert_eq!(get("player_limit").as_deref(), Some("-1"));
        assert_eq!(proxy.servers, vec![BackendServer { name: "lobby".into(), address: "localhost:25565".into() }]);
        assert_eq!(proxy.try_order, vec!["lobby"]);

        let mut properties = IndexMap::new();
        properties.insert("listeners.max_players".to_string(), "50".to_string());
        properties.insert("ip_forward".to_string(), "true".to_string());
        let patch = ProxyPatch {
            servers: Some(vec![
                BackendServer { name: "lobby".into(), address: "10.0.0.2:25565".into() },
                BackendServer { name: "survival".into(), address: "10.0.0.3:25565".into() },
            ]),
            try_order: Some(vec!["survival".into(), "lobby".into()]),
        };
        let (out, changed) = edit(SAMPLE, &properties, &patch).unwrap();
        assert_eq!(changed, vec!["listeners.max_players", "ip_forward", "servers"]);
        let (props, proxy) = read_text(&out).unwrap();
        assert_eq!(props.iter().find(|p| p.key == "listeners.max_players").unwrap().value, "50");
        assert_eq!(proxy.servers.len(), 2);
        assert_eq!(proxy.try_order, vec!["survival", "lobby"]);
        // the lobby keeps its own motd
        assert!(out.contains("Forced Host"));
    }
}
