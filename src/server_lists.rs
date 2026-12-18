//! The server's player lists as tables: `ops.json`, `whitelist.json`, `banned-players.json`,
//! `banned-ips.json` and `usercache.json` in the server folder (in `data/` on Pumpkin).
//!
//! A running server keeps these lists in memory and writes them back over the files, so edits
//! there go through the game (the helper or console commands, like the Players page): additions and
//! removals apply at once, changes to an existing entry (a reason, an op level) need a stopped
//! server. A stopped server gets the file written, and loads it on the next start.

use crate::{
    ctx::Ctx,
    mc::fs::ServerFs,
    players::{self, PlayerAction},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ListKind {
    Ops,
    Whitelist,
    BannedPlayers,
    BannedIps,
    Usercache,
}

/// Which list a path is (only the files in the server folder, or in Pumpkin's `data/`).
pub fn kind_of(path: &str) -> Option<ListKind> {
    Some(match path.strip_prefix("data/").unwrap_or(path) {
        "ops.json" => ListKind::Ops,
        "whitelist.json" => ListKind::Whitelist,
        "banned-players.json" => ListKind::BannedPlayers,
        "banned-ips.json" => ListKind::BannedIps,
        "usercache.json" => ListKind::Usercache,
        _ => return None,
    })
}

/// What changing this list may do to the server (granting operator, banning).
pub fn is_moderation(kind: ListKind) -> bool {
    kind != ListKind::Usercache
}

/// Returned when applying live list changes fails after some entries were already applied.
#[derive(Debug)]
pub struct PartialWriteError {
    pub added: usize,
    pub removed: usize,
    pub cause: String,
}

impl std::fmt::Display for PartialWriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.cause)
    }
}

impl std::error::Error for PartialWriteError {}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ServerList {
    pub kind: ListKind,
    pub path: String,
    #[schema(value_type = Vec<Object>)]
    pub entries: Vec<Value>,
    /// SHA-256 of the file read (saves are refused when it changed since; empty when missing).
    pub sha256: String,
    pub running: bool,
}

fn sha256_hex(b: &[u8]) -> String {
    use sha2::Digest;
    hex::encode(sha2::Sha256::digest(b))
}

async fn load(ctx: &Ctx, path: &str) -> anyhow::Result<(Vec<Value>, String)> {
    let bytes = ctx.fs.read(path, 16 * 1024 * 1024).await?.unwrap_or_default();
    if bytes.iter().all(|b| b.is_ascii_whitespace()) {
        return Ok((Vec::new(), sha256_hex(&bytes)));
    }
    let entries: Vec<Value> = serde_json::from_slice(&bytes).map_err(|e| anyhow::anyhow!("{path} is not a JSON list: {e}"))?;
    Ok((entries, sha256_hex(&bytes)))
}

pub async fn read(ctx: &Ctx, path: &str) -> anyhow::Result<ServerList> {
    let kind = kind_of(path).ok_or_else(|| anyhow::anyhow!("not a player list"))?;
    let (entries, sha256) = load(ctx, path).await?;
    Ok(ServerList { kind, path: path.to_string(), entries, sha256, running: players::server_running(ctx).await })
}

/// A player for a new entry: the uuid this server uses for the name.
pub async fn lookup(ctx: &Ctx, name: &str) -> anyhow::Result<Value> {
    let uuid = players::uuid_by_name(ctx, name).await?;
    Ok(json!({ "uuid": uuid, "name": name }))
}

fn text<'a>(e: &'a Value, key: &str) -> Option<&'a str> {
    e[key].as_str()
}

fn one_line(s: &str, max: usize) -> bool {
    s.len() <= max && !s.contains(['\n', '\r'])
}

/// The key that identifies an entry: the uuid, or the address for IP bans.
fn key(kind: ListKind, e: &Value) -> Option<String> {
    match kind {
        ListKind::BannedIps => text(e, "ip").map(str::to_string),
        _ => text(e, "uuid").and_then(players::parse_uuid).map(|u| u.to_string()),
    }
}

/// Checks an entry and fills what the game expects (dates, source, defaults) in its field order.
fn normalize(kind: ListKind, e: &Value, pumpkin: bool) -> anyhow::Result<Value> {
    let name = || -> anyhow::Result<String> {
        let n = text(e, "name").unwrap_or_default();
        if n.is_empty() || n.len() > 16 || !n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            anyhow::bail!("{n:?} is not a player name");
        }
        Ok(n.to_string())
    };
    let uuid = || text(e, "uuid").and_then(players::parse_uuid).map(|u| u.to_string()).ok_or_else(|| anyhow::anyhow!("an entry has no valid uuid"));
    let date = |k: &str, fallback: String| -> anyhow::Result<String> {
        match text(e, k) {
            None | Some("") => Ok(fallback),
            Some("forever") if k == "expires" => Ok("forever".into()),
            // in the form this server reads (Pumpkin's differs from vanilla's)
            Some(d) if let Some(at) = players::parse_ban_date(d) => Ok(players::ban_date(at, pumpkin)),
            Some(d) => anyhow::bail!("{k}: {d:?} is not a date like 2026-10-15 12:00:00 +0200"),
        }
    };
    let ban = |e: &Value| -> anyhow::Result<(String, String, String, String)> {
        let reason = text(e, "reason").unwrap_or("Banned by an operator.").to_string();
        let source = text(e, "source").unwrap_or("Panel").to_string();
        if !one_line(&reason, 512) || !one_line(&source, 64) {
            anyhow::bail!("reason and source: one line, at most 512 characters");
        }
        Ok((date("created", players::now_ban_date(pumpkin))?, source, date("expires", "forever".into())?, reason))
    };
    Ok(match kind {
        ListKind::Whitelist => json!({ "uuid": uuid()?, "name": name()? }),
        ListKind::Ops => {
            let level = e["level"].as_i64().unwrap_or(4);
            if !(0..=4).contains(&level) {
                anyhow::bail!("op levels are 0 to 4");
            }
            json!({ "uuid": uuid()?, "name": name()?, "level": level, "bypassesPlayerLimit": e["bypassesPlayerLimit"].as_bool().unwrap_or(false) })
        }
        ListKind::BannedPlayers => {
            let (created, source, expires, reason) = ban(e)?;
            json!({ "uuid": uuid()?, "name": name()?, "created": created, "source": source, "expires": expires, "reason": reason })
        }
        ListKind::BannedIps => {
            let ip = text(e, "ip").unwrap_or_default();
            if ip.parse::<std::net::IpAddr>().is_err() {
                anyhow::bail!("{ip:?} is not an IP address");
            }
            let (created, source, expires, reason) = ban(e)?;
            json!({ "ip": ip, "created": created, "source": source, "expires": expires, "reason": reason })
        }
        ListKind::Usercache => json!({ "name": text(e, "name").unwrap_or_default(), "uuid": uuid()?, "expiresOn": text(e, "expiresOn").unwrap_or_default() }),
    })
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ListSave {
    pub path: String,
    #[schema(value_type = Vec<Object>)]
    pub entries: Vec<Value>,
    #[serde(default)]
    pub base: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ListResult {
    /// `game` (applied by the running server) or `file`
    pub channel: &'static str,
    pub added: usize,
    pub removed: usize,
    pub changed: usize,
}

/// Fields of an entry the running game can't change in place (only by removing and adding it).
fn fixed_fields(kind: ListKind) -> &'static [&'static str] {
    match kind {
        ListKind::Ops => &["level", "bypassesPlayerLimit"],
        ListKind::BannedPlayers | ListKind::BannedIps => &["expires", "reason"],
        _ => &[],
    }
}

/// Minutes until a ban date, for a temporary ban through the game.
fn minutes_until(expires: &str) -> anyhow::Result<Option<u32>> {
    if expires == "forever" {
        return Ok(None);
    }
    let at = players::parse_ban_date(expires).ok_or_else(|| anyhow::anyhow!("{expires:?} is not a date"))?;
    let minutes = (at.timestamp() - chrono::Utc::now().timestamp()) / 60;
    if minutes < 1 {
        anyhow::bail!("the ban would end in the past");
    }
    Ok(Some(minutes.min(u32::MAX as i64) as u32))
}

pub async fn write(ctx: &Ctx, save: &ListSave) -> anyhow::Result<ListResult> {
    let kind = kind_of(&save.path).ok_or_else(|| anyhow::anyhow!("not a player list"))?;
    if save.entries.len() > 50_000 {
        anyhow::bail!("too many entries");
    }
    let (current, sha) = load(ctx, &save.path).await?;
    if save.base.as_deref().is_some_and(|b| b != sha) {
        anyhow::bail!("{} changed since it was opened; reload it first", save.path);
    }
    let pumpkin = save.path.starts_with("data/");
    let mut wanted = Vec::with_capacity(save.entries.len());
    for e in &save.entries {
        // entries the editor didn't touch stay as the game wrote them
        if let Some(old) = current.iter().find(|c| *c == e) {
            wanted.push(old.clone());
        } else {
            wanted.push(normalize(kind, e, pumpkin)?);
        }
    }
    let mut seen = std::collections::HashSet::new();
    for e in &wanted {
        if let Some(k) = key(kind, e)
            && !seen.insert(k.clone())
        {
            anyhow::bail!("{k} is in the list twice");
        }
    }

    let keyed = |list: &[Value]| -> std::collections::HashMap<String, Value> { list.iter().filter_map(|e| Some((key(kind, e)?, e.clone()))).collect() };
    let (before, after) = (keyed(&current), keyed(&wanted));
    let added: Vec<&Value> = after.iter().filter(|(k, _)| !before.contains_key(*k)).map(|(_, v)| v).collect();
    let removed: Vec<&Value> = before.iter().filter(|(k, _)| !after.contains_key(*k)).map(|(_, v)| v).collect();
    let changed: Vec<(&Value, &Value)> = after.iter().filter_map(|(k, v)| before.get(k).filter(|b| *b != v).map(|b| (b, v))).collect();

    if !players::server_running(ctx).await {
        ctx.fs.write(&save.path, serde_json::to_vec_pretty(&wanted)?).await?;
        ctx.invalidate();
        return Ok(ListResult { channel: "file", added: added.len(), removed: removed.len(), changed: changed.len() });
    }

    // running: through the game, which then writes the file itself
    if kind == ListKind::Usercache {
        anyhow::bail!("the user cache can only be changed while the server is stopped");
    }
    for (old, new) in &changed {
        if let Some(f) = fixed_fields(kind).iter().find(|f| old[**f] != new[**f]) {
            anyhow::bail!("changing {f} of an existing entry needs a stopped server (or remove the entry and add it again)");
        }
    }
    for e in &added {
        if kind == ListKind::Ops && (e["level"].as_i64() != Some(4) || e["bypassesPlayerLimit"].as_bool() == Some(true)) {
            anyhow::bail!("while the server runs, new operators get level 4; set other levels with the server stopped");
        }
    }
    let player = |e: &Value| (text(e, "uuid").and_then(players::parse_uuid), text(e, "name").map(str::to_string));
    let mut console = Vec::new();
    let mut done_removed = 0usize;
    let mut done_added = 0usize;
    for e in &removed {
        match kind {
            ListKind::BannedIps => console.push(format!("pardon-ip {}", text(e, "ip").unwrap_or_default())),
            _ => {
                let (Some(uuid), name) = player(e) else { continue };
                let a = match kind {
                    ListKind::Ops => PlayerAction::Deop,
                    ListKind::Whitelist => PlayerAction::WhitelistRemove,
                    _ => PlayerAction::Unban,
                };
                if let Err(err) = players::action(ctx, uuid, name.as_deref(), &a).await {
                    return Err(PartialWriteError { added: done_added, removed: done_removed, cause: format!("{err:#}") }.into());
                }
                done_removed += 1;
            }
        }
    }
    for e in &added {
        match kind {
            ListKind::BannedIps => {
                if text(e, "expires") != Some("forever") {
                    anyhow::bail!("IP bans through the running game have no end date; stop the server for temporary IP bans");
                }
                console.push(format!("ban-ip {} {}", text(e, "ip").unwrap_or_default(), text(e, "reason").unwrap_or_default()));
            }
            _ => {
                let (Some(uuid), name) = player(e) else { continue };
                let duration_minutes = match minutes_until(text(e, "expires").unwrap_or("forever")) {
                    Ok(m) => m,
                    Err(err) => return Err(PartialWriteError { added: done_added, removed: done_removed, cause: format!("{err:#}") }.into()),
                };
                let a = match kind {
                    ListKind::Ops => PlayerAction::Op,
                    ListKind::Whitelist => PlayerAction::WhitelistAdd,
                    _ => PlayerAction::Ban { reason: text(e, "reason").map(str::to_string), duration_minutes },
                };
                if let Err(err) = players::action(ctx, uuid, name.as_deref(), &a).await {
                    return Err(PartialWriteError { added: done_added, removed: done_removed, cause: format!("{err:#}") }.into());
                }
                done_added += 1;
            }
        }
    }
    if let Err(err) = ctx.console(console).await {
        return Err(PartialWriteError { added: done_added, removed: done_removed, cause: format!("{err:#}") }.into());
    }
    ctx.invalidate();
    Ok(ListResult { channel: "game", added: added.len(), removed: removed.len(), changed: changed.len() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_are_checked_and_filled() {
        let ban = normalize(ListKind::BannedPlayers, &json!({ "uuid": "b50ad385829d3141a2167e7d7539ba7f", "name": "Notch" }), false).unwrap();
        assert_eq!(ban["uuid"], "b50ad385-829d-3141-a216-7e7d7539ba7f");
        assert_eq!(ban["expires"], "forever");
        assert_eq!(ban["source"], "Panel");
        assert!(players::parse_ban_date(ban["created"].as_str().unwrap()).is_some());
        assert!(normalize(ListKind::Whitelist, &json!({ "uuid": "x", "name": "Notch" }), false).is_err());
        assert!(normalize(ListKind::Whitelist, &json!({ "uuid": "b50ad385-829d-3141-a216-7e7d7539ba7f", "name": "No tch" }), false).is_err());
        assert!(normalize(ListKind::Ops, &json!({ "uuid": "b50ad385-829d-3141-a216-7e7d7539ba7f", "name": "Notch", "level": 7 }), false).is_err());
        assert!(normalize(ListKind::BannedIps, &json!({ "ip": "300.1.1.1" }), false).is_err());
        let ip = normalize(ListKind::BannedIps, &json!({ "ip": "::1", "expires": "2030-01-01 00:00:00 +0000", "reason": "spam" }), false).unwrap();
        assert_eq!(ip["expires"], "2030-01-01 00:00:00 +0000");
        assert!(normalize(ListKind::BannedIps, &json!({ "ip": "1.2.3.4", "expires": "tomorrow" }), false).is_err());
        assert_eq!(kind_of("plugins/x/ops.json"), None);
        // Pumpkin: the lists are in data/, and dates have its own form
        assert_eq!(kind_of("data/ops.json"), Some(ListKind::Ops));
        let ip = normalize(ListKind::BannedIps, &json!({ "ip": "::1", "expires": "2030-01-01 00:00:00 +0100" }), true).unwrap();
        assert_eq!(ip["expires"], "2030-01-01 00:00:00+01:00");
        assert_eq!(minutes_until("2000-01-01 00:00:00+00:00").ok(), None);
        assert!(minutes_until("2999-01-01 00:00:00+00:00").unwrap().is_some());
        assert!(minutes_until("2000-01-01 00:00:00 +0000").is_err());
    }
}
