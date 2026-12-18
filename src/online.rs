//! Who is online when the helper plugin isn't there and the status ping doesn't list everyone
//! (it shows at most 12 players, none with `hide-online-players`): the Query protocol when the
//! server has `enable-query=true`, otherwise `/list uuids` in the console, read back from the log.

use crate::{ctx::Ctx, mc::fs::ServerFs};
use parking_lot::Mutex;
use std::{
    collections::HashMap,
    sync::LazyLock,
    time::{Duration, Instant},
};

/// (name, uuid when known)
pub type OnlineList = Vec<(String, Option<uuid::Uuid>)>;

static CACHE: LazyLock<Mutex<HashMap<uuid::Uuid, (Instant, OnlineList)>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
const TTL: Duration = Duration::from_secs(15);

/// Everyone online, or `None` when neither Query nor the console could tell.
pub async fn players(ctx: &Ctx) -> Option<OnlineList> {
    if let Some((at, list)) = CACHE.lock().get(&ctx.uuid())
        && at.elapsed() < TTL
    {
        return Some(list.clone());
    }
    // one lookup per server at a time
    static LOCKS: LazyLock<Mutex<HashMap<uuid::Uuid, std::sync::Arc<tokio::sync::Mutex<()>>>>> = LazyLock::new(Default::default);
    let lock = LOCKS.lock().entry(ctx.uuid()).or_default().clone();
    let _guard = lock.lock().await;
    if let Some((at, list)) = CACHE.lock().get(&ctx.uuid())
        && at.elapsed() < TTL
    {
        return Some(list.clone());
    }
    let list = match query(ctx).await {
        Some(l) => Some(l),
        None => console_list(ctx).await,
    }?;
    CACHE.lock().insert(ctx.uuid(), (Instant::now(), list.clone()));
    Some(list)
}

// ------------------------------------------------------------------------------------------------
// Query (GameSpy 4 over UDP)

async fn query(ctx: &Ctx) -> Option<OnlineList> {
    let info = ctx.info(false).await.ok()?;
    if info.properties.get("enable-query").map(String::as_str) != Some("true") {
        return None;
    }
    let port: u16 = info
        .properties
        .get("query.port")
        .and_then(|p| p.parse().ok())
        .or_else(|| ctx.port())?;
    let host = ctx.query_host()?;
    let result = tokio::time::timeout(Duration::from_millis(1500), full_stat(&host, port)).await;
    match result {
        Ok(Ok(names)) => Some(names.into_iter().map(|n| (n, None)).collect()),
        Ok(Err(e)) => {
            tracing::debug!("query to {host}:{port} failed: {e:#}");
            None
        }
        Err(_) => None,
    }
}

async fn full_stat(host: &str, port: u16) -> anyhow::Result<Vec<String>> {
    let socket = tokio::net::UdpSocket::bind("0.0.0.0:0").await?;
    socket.connect((host, port)).await?;
    let session: u32 = rand::random::<u32>() & 0x0F0F_0F0F;
    let mut handshake = vec![0xFE, 0xFD, 0x09];
    handshake.extend_from_slice(&session.to_be_bytes());
    socket.send(&handshake).await?;
    let mut buf = vec![0u8; 65535];
    let n = socket.recv(&mut buf).await?;
    if n < 6 || buf[0] != 0x09 {
        anyhow::bail!("bad handshake");
    }
    let token: i32 = std::str::from_utf8(&buf[5..n])?.trim_end_matches('\0').parse()?;
    let mut request = vec![0xFE, 0xFD, 0x00];
    request.extend_from_slice(&session.to_be_bytes());
    request.extend_from_slice(&token.to_be_bytes());
    request.extend_from_slice(&[0, 0, 0, 0]);
    socket.send(&request).await?;
    let n = socket.recv(&mut buf).await?;
    parse_full_stat(&buf[..n])
}

fn parse_full_stat(data: &[u8]) -> anyhow::Result<Vec<String>> {
    const MARKER: &[u8] = b"\x01player_\x00\x00";
    let at = data.windows(MARKER.len()).position(|w| w == MARKER).ok_or_else(|| anyhow::anyhow!("no player section"))?;
    let tail = &data[at + MARKER.len()..];
    // a complete GameSpy 4 player list ends with an empty NUL-terminated string (`\x00` after the
    // last name's `\x00`, or `\x00` alone when empty); refuse a truncated response so we fall back
    let complete = tail.starts_with(b"\x00") || tail.windows(2).any(|w| w == b"\x00\x00");
    if !complete {
        anyhow::bail!("truncated query player list");
    }
    Ok(tail
        .split(|b| *b == 0)
        .take_while(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect())
}

// ------------------------------------------------------------------------------------------------
// /list uuids

async fn console_list(ctx: &Ctx) -> Option<OnlineList> {
    let fs: &dyn ServerFs = &ctx.fs;
    const MAX: u64 = 16 * 1024 * 1024;
    let before = crate::mc::fs::read_string(fs, "logs/latest.log", MAX).await.ok()??.lines().count();
    ctx.console(vec!["list uuids".into()]).await.ok()?;
    for _ in 0..5 {
        tokio::time::sleep(Duration::from_millis(400)).await;
        let Ok(Some(text)) = crate::mc::fs::read_string(fs, "logs/latest.log", MAX).await else { continue };
        // the log rotated: look at everything
        let skip = if text.lines().count() >= before { before } else { 0 };
        if let Some(list) = text.lines().skip(skip).filter_map(parse_list_line).last() {
            return Some(list);
        }
    }
    None
}

/// `[12:00:00] [Server thread/INFO]: There are 2 of a max of 20 players online: Steve (uuid), Alex (uuid)`
fn parse_list_line(line: &str) -> Option<OnlineList> {
    // only the server's own output, never chat (`]: <Name> There are …`)
    let (_, message) = line.split_once("]: ")?;
    if !message.starts_with("There are ") || !message.contains(" of a max of ") {
        return None;
    }
    let (_, rest) = message.split_once("players online:")?;
    let rest = rest.trim();
    if rest.is_empty() {
        return Some(Vec::new());
    }
    Some(
        rest.split(", ")
            .map(|entry| {
                let entry = entry.trim();
                match entry.rsplit_once(" (") {
                    Some((name, id)) => (name.to_string(), uuid::Uuid::parse_str(id.trim_end_matches(')')).ok()),
                    None => (entry.to_string(), None),
                }
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_lines() {
        let l = parse_list_line(
            "[12:00:00] [Server thread/INFO]: There are 2 of a max of 20 players online: Steve (30fecbe1-2271-3418-8553-d3ded0e95f56), Alex",
        )
        .unwrap();
        assert_eq!(l[0].0, "Steve");
        assert!(l[0].1.is_some());
        assert_eq!(l[1], ("Alex".to_string(), None));
        assert_eq!(parse_list_line("[12:00:00] [Server thread/INFO]: There are 0 of a max of 20 players online: ").unwrap().len(), 0);
        assert!(parse_list_line("[12:00:00] [Async Chat Thread - #0/INFO]: <Steve> There are 1 of a max of 9 players online: Fake").is_none());
    }

    #[test]
    fn full_stat_players() {
        let mut data = b"\x00\x00\x00\x00\x01splitnum\x00\x80\x00hostname\x00A Server\x00\x00".to_vec();
        data.extend_from_slice(b"\x01player_\x00\x00Steve\x00Alex\x00\x00");
        assert_eq!(parse_full_stat(&data).unwrap(), vec!["Steve", "Alex"]);
        // D12: truncated packet without double-NUL terminator is rejected
        let truncated = &data[..data.len() - 2];
        assert!(parse_full_stat(truncated).is_err());
    }
}
