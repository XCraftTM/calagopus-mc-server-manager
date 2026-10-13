//! Quick settings of a Velocity proxy (`velocity.toml`): the common options and the backend
//! servers with their connection order. Values are read with a TOML parser and written back line
//! by line, so comments and order stay. A running proxy picks changes up with `velocity reload`.

use crate::{
    ctx::Ctx,
    mc::fs::ServerFs,
    quick_settings::{Kind, Property, QuickResult},
};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

const FILE: &str = "velocity.toml";
const MAX: u64 = 256 * 1024;

const FORWARDING: &[&str] = &["NONE", "LEGACY", "BUNGEEGUARD", "MODERN"];
const PASSTHROUGH: &[&str] = &["DISABLED", "MODS", "DESCRIPTION", "ALL"];

/// `section.key` (empty section = top level), offered when present in the file.
const OPTIONS: &[(&str, Kind)] = &[
    ("motd", Kind::Text { max: 1024 }),
    ("show-max-players", Kind::Int { min: 0, max: 1_000_000 }),
    ("online-mode", Kind::Bool),
    ("force-key-authentication", Kind::Bool),
    ("prevent-client-proxy-connections", Kind::Bool),
    ("player-info-forwarding-mode", Kind::Choice { options: FORWARDING }),
    ("announce-forge", Kind::Bool),
    ("kick-existing-players", Kind::Bool),
    ("sample-players-in-ping", Kind::Bool),
    ("enable-player-address-logging", Kind::Bool),
    // Velocity up to 3.3: one setting; since 3.4 one switch per part
    ("ping-passthrough", Kind::Choice { options: PASSTHROUGH }),
    ("ping-passthrough.version", Kind::Bool),
    ("ping-passthrough.players", Kind::Bool),
    ("ping-passthrough.description", Kind::Bool),
    ("ping-passthrough.favicon", Kind::Bool),
    ("ping-passthrough.modinfo", Kind::Bool),
    ("advanced.compression-threshold", Kind::Int { min: -1, max: 65_535 }),
    ("advanced.login-ratelimit", Kind::Int { min: 0, max: 600_000 }),
    ("advanced.connection-timeout", Kind::Int { min: 0, max: 600_000 }),
    ("advanced.read-timeout", Kind::Int { min: 0, max: 600_000 }),
    ("advanced.haproxy-protocol", Kind::Bool),
    ("advanced.accepts-transfers", Kind::Bool),
    ("advanced.failover-on-unexpected-server-disconnect", Kind::Bool),
    ("advanced.log-player-connections", Kind::Bool),
    ("advanced.log-command-executions", Kind::Bool),
    ("query.enabled", Kind::Bool),
    ("query.port", Kind::Int { min: 1, max: 65_535 }),
];

/// Changes Velocity's reload doesn't apply.
const RESTART: &[&str] = &["query.enabled", "query.port", "advanced.haproxy-protocol"];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, utoipa::ToSchema)]
pub struct BackendServer {
    pub name: String,
    pub address: String,
}

#[derive(Serialize, Clone, Debug, Default, utoipa::ToSchema)]
pub struct ProxySettings {
    pub servers: Vec<BackendServer>,
    /// Servers players connect to first, in order (`try`).
    pub try_order: Vec<String>,
}

fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('.').unwrap_or(("", path))
}

fn lookup<'a>(doc: &'a toml::Table, path: &str) -> Option<&'a toml::Value> {
    let (section, key) = split(path);
    if section.is_empty() { doc.get(key) } else { doc.get(section)?.as_table()?.get(key) }
}

fn as_string(v: &toml::Value) -> Option<String> {
    Some(match v {
        toml::Value::String(s) => s.clone(),
        toml::Value::Integer(i) => i.to_string(),
        toml::Value::Boolean(b) => b.to_string(),
        _ => return None,
    })
}

pub fn read_text(text: &str) -> anyhow::Result<(Vec<Property>, ProxySettings)> {
    let doc: toml::Table = toml::from_str(text)?;
    let properties = OPTIONS
        .iter()
        .filter_map(|(path, kind)| {
            let v = lookup(&doc, path)?;
            // the old string form and the new table form share the name
            if *path == "ping-passthrough" && !v.is_str() {
                return None;
            }
            let mut value = as_string(v)?;
            if matches!(kind, Kind::Choice { .. }) {
                value = value.to_uppercase();
            }
            Some(Property { key: path.to_string(), kind: *kind, value })
        })
        .collect();
    let mut proxy = ProxySettings::default();
    if let Some(servers) = doc.get("servers").and_then(|s| s.as_table()) {
        for (name, v) in servers {
            if name == "try" {
                proxy.try_order = v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
            } else if let Some(address) = v.as_str() {
                proxy.servers.push(BackendServer { name: name.clone(), address: address.to_string() });
            }
        }
    }
    Ok((properties, proxy))
}

pub async fn read(ctx: &Ctx) -> anyhow::Result<(Vec<Property>, ProxySettings)> {
    let text = crate::mc::fs::read_string(&ctx.fs as &dyn ServerFs, FILE, MAX).await?.ok_or_else(|| anyhow::anyhow!("velocity.toml not found"))?;
    read_text(&text)
}

/// A TOML string literal.
fn quoted(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

/// TOML keys that need quotes (`"lobby.example.com"`) get them.
fn key(k: &str) -> String {
    if !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') { k.to_string() } else { quoted(k) }
}

fn header(line: &str) -> Option<&str> {
    let t = line.trim();
    (t.starts_with('[') && !t.starts_with("[[") && t.ends_with(']')).then(|| t[1..t.len() - 1].trim())
}

/// Line range of a section's body (top level: from the start to the first header).
fn section_range(lines: &[String], section: &str) -> Option<(usize, usize)> {
    let start = if section.is_empty() { 0 } else { lines.iter().position(|l| header(l) == Some(section))? + 1 };
    let end = lines[start..].iter().position(|l| header(l).is_some()).map(|i| start + i).unwrap_or(lines.len());
    Some((start, end))
}

fn line_key(line: &str) -> Option<String> {
    let t = line.trim_start();
    if t.is_empty() || t.starts_with('#') {
        return None;
    }
    let (k, _) = t.split_once('=')?;
    Some(k.trim().trim_matches('"').to_string())
}

/// Sets `section.key = value` (a TOML literal), adding the line (and section) when missing.
pub fn set_value(text: &str, path: &str, literal: &str) -> String {
    let (section, k) = split(path);
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    match section_range(&lines, section) {
        Some((start, end)) => {
            if let Some(i) = (start..end).find(|&i| line_key(&lines[i]).as_deref() == Some(k)) {
                lines[i] = format!("{} = {literal}", key(k));
            } else {
                // after the section's last key
                let at = (start..end).rev().find(|&i| line_key(&lines[i]).is_some()).map(|i| i + 1).unwrap_or(start);
                lines.insert(at, format!("{} = {literal}", key(k)));
            }
        }
        None => {
            lines.push(String::new());
            lines.push(format!("[{section}]"));
            lines.push(format!("{} = {literal}", key(k)));
        }
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// Replaces the `[servers]` entries and `try` list, keeping the section's comments.
pub fn set_servers(text: &str, servers: &[BackendServer], try_order: &[String]) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let (start, end) = match section_range(&lines, "servers") {
        Some(r) => r,
        None => {
            lines.push(String::new());
            lines.push("[servers]".into());
            (lines.len(), lines.len())
        }
    };
    let mut kept = Vec::new();
    let mut in_array = false;
    for line in &lines[start..end] {
        let t = line.trim();
        if in_array {
            if t.starts_with(']') || t.ends_with(']') {
                in_array = false;
            }
            continue;
        }
        if line_key(line).is_some() {
            // a multi-line array (`try = [`) continues until its closing bracket
            if t.contains('[') && !t.contains(']') {
                in_array = true;
            }
            continue;
        }
        kept.push(line.clone());
    }
    // the entries go after the comments that describe them, before trailing blank lines
    while kept.last().is_some_and(|l| l.trim().is_empty()) {
        kept.pop();
    }
    for s in servers {
        kept.push(format!("{} = {}", key(&s.name), quoted(&s.address)));
    }
    kept.push("try = [".into());
    for (i, name) in try_order.iter().enumerate() {
        kept.push(format!("    {}{}", quoted(name), if i + 1 < try_order.len() { "," } else { "" }));
    }
    kept.push("]".into());
    if end < lines.len() {
        kept.push(String::new());
    }
    lines.splice(start..end, kept);
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// Removes servers that no longer exist from `[forced-hosts]` (Velocity refuses to load a config
/// where a forced host names an unknown server); hosts left without servers go too.
pub fn prune_forced_hosts(text: &str, servers: &[BackendServer]) -> anyhow::Result<String> {
    let doc: toml::Table = toml::from_str(text)?;
    let Some(hosts) = doc.get("forced-hosts").and_then(|h| h.as_table()) else { return Ok(text.to_string()) };
    let known = |n: &str| servers.iter().any(|s| s.name == n);
    let pruned: Vec<(String, Vec<String>)> = hosts
        .iter()
        .map(|(host, list)| {
            let names = list.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect::<Vec<_>>()).unwrap_or_default();
            (host.clone(), names)
        })
        .collect();
    if pruned.iter().all(|(_, names)| names.iter().all(|n| known(n))) {
        return Ok(text.to_string());
    }
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let (start, end) = section_range(&lines, "forced-hosts").ok_or_else(|| anyhow::anyhow!("forced-hosts section not found"))?;
    let mut kept = Vec::new();
    let mut in_array = false;
    for line in &lines[start..end] {
        let t = line.trim();
        if in_array {
            if t.starts_with(']') || t.ends_with(']') {
                in_array = false;
            }
            continue;
        }
        if line_key(line).is_some() {
            if t.contains('[') && !t.contains(']') {
                in_array = true;
            }
            continue;
        }
        kept.push(line.clone());
    }
    while kept.last().is_some_and(|l| l.trim().is_empty()) {
        kept.pop();
    }
    for (host, names) in pruned {
        let names: Vec<String> = names.into_iter().filter(|n| known(n)).collect();
        if names.is_empty() {
            continue;
        }
        kept.push(format!("{} = [", quoted(&host)));
        for (i, n) in names.iter().enumerate() {
            kept.push(format!("    {}{}", quoted(n), if i + 1 < names.len() { "," } else { "" }));
        }
        kept.push("]".into());
    }
    if end < lines.len() {
        kept.push(String::new());
    }
    lines.splice(start..end, kept);
    let mut out = lines.join("\n");
    out.push('\n');
    Ok(out)
}

fn literal(kind: Kind, value: &str) -> String {
    match kind {
        Kind::Bool | Kind::Int { .. } => value.to_string(),
        Kind::Choice { .. } | Kind::Text { .. } => quoted(value),
    }
}

#[derive(Deserialize, Clone, Debug, Default, utoipa::ToSchema)]
pub struct ProxyPatch {
    pub servers: Option<Vec<BackendServer>>,
    pub try_order: Option<Vec<String>>,
}

fn valid_server(s: &BackendServer) -> bool {
    !s.name.is_empty()
        && s.name.len() <= 64
        && s.name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        && !s.address.is_empty()
        && s.address.len() <= 255
        && !s.address.contains(['"', '\\', '\n', '\r', ' '])
}

pub async fn write(ctx: &Ctx, properties: &IndexMap<String, String>, patch: &ProxyPatch, running: bool) -> anyhow::Result<QuickResult> {
    let fs: &dyn ServerFs = &ctx.fs;
    let mut text = crate::mc::fs::read_string(fs, FILE, MAX).await?.ok_or_else(|| anyhow::anyhow!("velocity.toml not found"))?;
    let (current, current_proxy) = read_text(&text)?;
    let mut changed = Vec::new();
    for (path, value) in properties {
        let (_, kind) = OPTIONS.iter().find(|(k, _)| k == path).ok_or_else(|| anyhow::anyhow!("{path}: not a quick setting"))?;
        let value = crate::quick_settings::validate(*kind, value).map_err(|e| anyhow::anyhow!("{path}: {e}"))?;
        if current.iter().any(|p| &p.key == path && p.value == value) {
            continue;
        }
        text = set_value(&text, path, &literal(*kind, &value));
        changed.push(path.clone());
    }
    if patch.servers.is_some() || patch.try_order.is_some() {
        let servers = patch.servers.clone().unwrap_or(current_proxy.servers.clone());
        let try_order = patch.try_order.clone().unwrap_or(current_proxy.try_order.clone());
        if servers.len() > 200 || servers.iter().any(|s| !valid_server(s)) {
            anyhow::bail!("servers: names are letters, digits, - and _; addresses look like host:port");
        }
        if try_order.iter().any(|n| !servers.iter().any(|s| &s.name == n)) {
            anyhow::bail!("try: every server in the connection order must be in the list");
        }
        if servers != current_proxy.servers || try_order != current_proxy.try_order {
            text = set_servers(&text, &servers, &try_order);
            text = prune_forced_hosts(&text, &servers)?;
            changed.push("servers".into());
        }
    }
    // never write something Velocity can't read
    toml::from_str::<toml::Table>(&text).map_err(|e| anyhow::anyhow!("the edited velocity.toml would be invalid: {e}"))?;
    let mut result = QuickResult::default();
    if changed.is_empty() {
        return Ok(result);
    }
    fs.write(FILE, text.into_bytes()).await?;
    if running {
        ctx.console(vec!["velocity reload".into()]).await?;
        for c in changed {
            if RESTART.contains(&c.as_str()) { result.restart.push(c) } else { result.live.push(c) }
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"# Config version. Do not change this
config-version = "2.9"
# What should be the MOTD?
motd = "<#09add3>A Velocity Server"
show-max-players = 500
online-mode = true
player-info-forwarding-mode = "NONE"

[ping-passthrough]
version = false
players = false

[servers]
# Configure your servers here.
lobby = "127.0.0.1:30066"
factions = "127.0.0.1:30067"
try = [
    "lobby"
]

[forced-hosts]
"lobby.example.com" = [
    "lobby"
]

[advanced]
compression-threshold = 256
"#;

    #[test]
    fn reads_options_and_servers() {
        let (props, proxy) = read_text(SAMPLE).unwrap();
        let get = |k: &str| props.iter().find(|p| p.key == k).map(|p| p.value.clone());
        assert_eq!(get("motd").as_deref(), Some("<#09add3>A Velocity Server"));
        assert_eq!(get("ping-passthrough.players").as_deref(), Some("false"));
        assert_eq!(get("ping-passthrough"), None);
        assert_eq!(get("advanced.compression-threshold").as_deref(), Some("256"));
        assert_eq!(proxy.servers.len(), 2);
        assert_eq!(proxy.try_order, vec!["lobby"]);
    }

    #[test]
    fn edits_keep_comments() {
        let out = set_value(SAMPLE, "motd", &quoted("<red>Hi \"there\""));
        assert!(out.contains("# What should be the MOTD?\nmotd = \"<red>Hi \\\"there\\\"\""));
        let out = set_value(&out, "ping-passthrough.favicon", "true");
        assert!(out.contains("players = false\nfavicon = true"));
        let out = set_servers(
            &out,
            &[BackendServer { name: "lobby".into(), address: "10.0.0.2:25565".into() }, BackendServer { name: "survival".into(), address: "10.0.0.3:25565".into() }],
            &["survival".into(), "lobby".into()],
        );
        let (_, proxy) = read_text(&out).unwrap();
        assert_eq!(proxy.servers.len(), 2);
        assert_eq!(proxy.servers[1].name, "survival");
        assert_eq!(proxy.try_order, vec!["survival", "lobby"]);
        assert!(out.contains("# Configure your servers here."));
        // the next section is untouched
        assert!(out.contains("[forced-hosts]\n\"lobby.example.com\" = ["));
        toml::from_str::<toml::Table>(&out).unwrap();
        // a forced host of a removed server goes
        let only_survival = [BackendServer { name: "survival".into(), address: "10.0.0.3:25565".into() }];
        let out = prune_forced_hosts(&set_servers(&out, &only_survival, &["survival".into()]), &only_survival).unwrap();
        let doc: toml::Table = toml::from_str(&out).unwrap();
        assert!(doc["forced-hosts"].as_table().unwrap().is_empty());
        assert!(out.contains("[advanced]\ncompression-threshold = 256"));
    }
}
