//! In-game chat for the panel: what players say, and messages panel users send under their own name.
//!
//! With the helper plugin, messages come from its chat log and are sent as `[Panel] <name> message`.
//! Without it, player chat is read from `logs/latest.log` and messages go out through `tellraw`;
//! the panel remembers what it sent itself, since the log doesn't show `tellraw` output.

use crate::ctx::Ctx;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::{HashMap, VecDeque},
    sync::LazyLock,
};

#[derive(Serialize, Deserialize, Clone, Debug, utoipa::ToSchema)]
pub struct ChatMessage {
    /// Increasing within a source (plugin log id, or log line number).
    pub id: i64,
    /// Unix milliseconds.
    pub t: i64,
    /// `player`, `panel`, `private_out` (a panel user to `target`) or `private_in` (a player's
    /// `/panelreply`; `uuid` is the player)
    pub kind: String,
    pub uuid: Option<String>,
    pub name: String,
    pub message: String,
    /// The formatted message (panel messages sent with colour codes / MiniMessage).
    #[serde(default)]
    pub component: Option<serde_json::Value>,
    /// Private messages from the panel: the player they went to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_name: Option<String>,
}

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct ChatHistory {
    /// `plugin` or `log`
    pub source: String,
    pub messages: Vec<ChatMessage>,
    /// Pass back as `since` for the next poll.
    pub last: i64,
}

/// Panel messages sent without the plugin (per server), newest last.
static SENT: LazyLock<Mutex<HashMap<uuid::Uuid, VecDeque<ChatMessage>>>> = LazyLock::new(Default::default);

const MAX_LOG: u64 = 8 * 1024 * 1024;

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

pub async fn history(ctx: &Ctx, since: i64) -> anyhow::Result<ChatHistory> {
    if let Ok(v) = ctx.bridge("chat.history", json!({ "since": since })).await {
        let messages: Vec<ChatMessage> = serde_json::from_value(v["messages"].clone()).unwrap_or_default();
        return Ok(ChatHistory { source: "plugin".into(), messages, last: v["last"].as_i64().unwrap_or(since) });
    }
    from_log(ctx, since).await
}

/// Chat lines of the current log: `[12:34:56] [Server thread/INFO]: <Name> message`, also with
/// Paper's `[Async Chat Thread - #0/INFO]` and `[Not Secure]` prefixes.
async fn from_log(ctx: &Ctx, since: i64) -> anyhow::Result<ChatHistory> {
    let text = crate::mc::fs::read_string(&ctx.fs, "logs/latest.log", MAX_LOG).await?.unwrap_or_default();
    let today = chrono::Local::now().date_naive();
    let mut messages: Vec<ChatMessage> = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    let last_line = lines.len() as i64;
    // when latest.log rotates, line count drops below the caller's cursor: restart from line 1
    let effective_since = if since > last_line { 0 } else { since };
    for (i, line) in lines.iter().enumerate() {
        let id = i as i64 + 1;
        if id <= effective_since {
            continue;
        }
        if let Some(m) = parse_chat_line(line) {
            let t = chrono::NaiveTime::parse_from_str(m.0, "%H:%M:%S")
                .ok()
                .and_then(|time| today.and_time(time).and_local_timezone(chrono::Local).single())
                .map(|d| d.timestamp_millis())
                .unwrap_or_else(now_ms);
            messages.push(ChatMessage { id, t, kind: "player".into(), uuid: None, name: m.1.into(), message: m.2.into(), component: None, target: None, target_name: None });
        }
    }
    // our own messages since the log was last read, in time order
    let sent: Vec<ChatMessage> = SENT.lock().get(&ctx.uuid()).map(|q| q.iter().cloned().collect()).unwrap_or_default();
    let first_t = messages.first().map(|m| m.t).unwrap_or(0);
    for m in sent {
        if effective_since == 0 && m.t >= first_t || effective_since > 0 && m.id > effective_since {
            messages.push(m);
        }
    }
    messages.sort_by_key(|m| (m.t, m.id));
    if messages.len() > 300 {
        messages.drain(..messages.len() - 300);
    }
    Ok(ChatHistory { source: "log".into(), messages, last: last_line })
}

/// `(time, name, message)` of a chat line.
fn parse_chat_line(line: &str) -> Option<(&str, &str, &str)> {
    let rest = line.strip_prefix('[')?;
    let (time, rest) = rest.split_once(']')?;
    let (thread, rest) = rest.trim_start().strip_prefix('[')?.split_once("]: ")?;
    if !thread.ends_with("/INFO") {
        return None;
    }
    let rest = rest.strip_prefix("[Not Secure] ").unwrap_or(rest);
    let rest = rest.strip_prefix('<')?;
    let (name, message) = rest.split_once("> ")?;
    if name.is_empty() || name.len() > 32 || name.contains(' ') {
        return None;
    }
    Some((time, name, message))
}

pub fn validate(message: &str) -> anyhow::Result<String> {
    // no control characters and no formatting codes (§ and the code character after it)
    let mut cleaned = String::new();
    let mut chars = message.chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            chars.next();
        } else if !c.is_control() {
            cleaned.push(c);
        }
    }
    let cleaned = cleaned.trim().to_string();
    if cleaned.is_empty() || cleaned.chars().count() > 256 {
        anyhow::bail!("message: between 1 and 256 characters");
    }
    Ok(cleaned)
}

/// Keeps only styled text from a component the browser built from `&` codes / MiniMessage
/// (no click or hover events, fonts, selectors, …), and bounds its size.
pub fn sanitize_component(v: &serde_json::Value, depth: usize) -> Option<serde_json::Value> {
    use serde_json::Value;
    if depth > 6 {
        return None;
    }
    match v {
        Value::String(s) => Some(Value::String(s.chars().filter(|c| !c.is_control()).take(512).collect())),
        Value::Array(a) => Some(Value::Array(a.iter().take(256).filter_map(|e| sanitize_component(e, depth + 1)).collect())),
        Value::Object(o) => {
            let mut out = serde_json::Map::new();
            if let Some(Value::String(t)) = o.get("text") {
                out.insert("text".into(), Value::String(t.chars().filter(|c| !c.is_control()).take(512).collect()));
            } else {
                out.insert("text".into(), Value::String(String::new()));
            }
            if let Some(Value::String(c)) = o.get("color") {
                let ok = (c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|h| h.is_ascii_hexdigit()))
                    || (c.len() <= 16 && c.chars().all(|ch| ch.is_ascii_lowercase() || ch == '_'));
                if ok {
                    out.insert("color".into(), Value::String(c.clone()));
                }
            }
            for flag in ["bold", "italic", "underlined", "strikethrough", "obfuscated"] {
                if let Some(Value::Bool(b)) = o.get(flag) {
                    out.insert(flag.into(), Value::Bool(*b));
                }
            }
            if let Some(extra) = o.get("extra").and_then(|e| sanitize_component(e, depth + 1)) {
                out.insert("extra".into(), extra);
            }
            Some(Value::Object(out))
        }
        _ => None,
    }
}

pub async fn send(ctx: &Ctx, name: &str, message: &str, component: Option<&serde_json::Value>) -> anyhow::Result<()> {
    let message = validate(message)?;
    let component = component.and_then(|c| sanitize_component(c, 0)).filter(|c| c.to_string().len() <= 16 * 1024);
    let mut req = json!({ "name": name, "message": message });
    if let Some(c) = &component {
        req["component"] = c.clone();
    }
    match ctx.bridge("chat.send", req).await {
        Ok(_) => return Ok(()),
        // no helper, or one that certainly did nothing: through the console
        Err(e) if e.may_fall_back() => {}
        // also a request whose outcome is unknown: sending it again could show the message twice
        Err(e) => anyhow::bail!("{e}"),
    }
    let mut body = component.clone().unwrap_or_else(|| json!({ "text": message }));
    if body.get("color").is_none() {
        body["color"] = json!("white");
    }
    // the first element of a JSON text array is the parent of the rest: keep it empty
    let text = json!([
        "",
        { "text": "[Panel] ", "color": "aqua" },
        { "text": format!("<{name}> "), "color": "white" },
        body
    ]);
    ctx.console(vec![format!("tellraw @a {text}")]).await?;
    remember(ctx, ChatMessage { id: 0, t: 0, kind: "panel".into(), uuid: None, name: name.into(), message, component, target: None, target_name: None });
    Ok(())
}

/// Keeps a message sent without the plugin, so the log source can show it.
fn remember(ctx: &Ctx, mut m: ChatMessage) {
    let mut sent = SENT.lock();
    if sent.len() > 512 && !sent.contains_key(&ctx.uuid()) {
        sent.clear();
    }
    let q = sent.entry(ctx.uuid()).or_default();
    // ids above any log line number, so polls with `since` pick them up once
    m.t = now_ms();
    m.id = i64::MAX / 2 + m.t;
    q.push_back(m);
    while q.len() > 100 {
        q.pop_front();
    }
}

/// A panel user writing to one online player. With the helper the player gets a [Reply] button
/// (`/panelreply`); without it the message goes out through `tellraw` and can't be answered.
pub async fn send_private(ctx: &Ctx, name: &str, player: uuid::Uuid, player_name: &str, message: &str, component: Option<&serde_json::Value>) -> anyhow::Result<()> {
    let message = validate(message)?;
    if player_name.is_empty() || player_name.len() > 16 || !player_name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        anyhow::bail!("invalid player name");
    }
    let component = component.and_then(|c| sanitize_component(c, 0)).filter(|c| c.to_string().len() <= 16 * 1024);
    let mut req = json!({ "uuid": player.to_string(), "name": name, "message": message });
    if let Some(c) = &component {
        req["component"] = c.clone();
    }
    match ctx.bridge("chat.private", req).await {
        Ok(_) => return Ok(()),
        // no helper or an older one without private messages: through the console
        Err(e) if e.may_fall_back() => {}
        Err(e) => anyhow::bail!("{e}"),
    }
    let mut body = component.clone().unwrap_or_else(|| json!({ "text": message }));
    if body.get("color").is_none() {
        body["color"] = json!("white");
    }
    let text = json!(["", { "text": "[Panel] ", "color": "aqua" }, { "text": format!("{name} → you: "), "color": "gray" }, body]);
    ctx.console(vec![format!("tellraw {player_name} {text}")]).await?;
    remember(
        ctx,
        ChatMessage {
            id: 0,
            t: 0,
            kind: "private_out".into(),
            uuid: None,
            name: name.into(),
            message,
            component,
            target: Some(player.to_string()),
            target_name: Some(player_name.into()),
        },
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn components_are_sanitized() {
        let c = serde_json::json!({
            "text": "",
            "extra": [
                { "text": "hi", "color": "red", "bold": true, "clickEvent": { "action": "run_command", "value": "/op x" } },
                { "text": "x", "color": "#12ab3F", "hoverEvent": {} , "font": "uniform" },
                { "selector": "@a" }
            ]
        });
        let s = sanitize_component(&c, 0).unwrap();
        assert_eq!(
            s,
            serde_json::json!({
                "text": "",
                "extra": [
                    { "text": "hi", "color": "red", "bold": true },
                    { "text": "x", "color": "#12ab3F" },
                    { "text": "" }
                ]
            })
        );
    }

    #[test]
    fn chat_lines() {
        assert_eq!(
            parse_chat_line("[12:34:56] [Server thread/INFO]: <Steve> hello world"),
            Some(("12:34:56", "Steve", "hello world"))
        );
        assert_eq!(
            parse_chat_line("[12:34:56] [Async Chat Thread - #3/INFO]: [Not Secure] <Alex> hi > there"),
            Some(("12:34:56", "Alex", "hi > there"))
        );
        assert_eq!(parse_chat_line("[12:34:56] [Server thread/INFO]: Steve joined the game"), None);
        assert_eq!(parse_chat_line("[12:34:56] [Server thread/WARN]: <Steve> nope"), None);
    }
}
