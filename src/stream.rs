//! Live updates as a stream (Server-Sent Events) instead of the browser asking every second.
//!
//! One poller per server and topic asks the game (helper or files) while anybody watches, at the
//! pace the polling had, and broadcasts an answer only when it changed. Every open page holds one
//! stream for its topics; a new subscriber gets the last answer at once. When the last subscriber
//! leaves, the poller stops. The answers are exactly what the matching GET routes return, so the
//! browser puts them into the same caches.

use crate::ctx::Ctx;
use parking_lot::Mutex;
use serde_json::Value;
use shared::{State, models::server::Server};
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock},
    time::{Duration, Instant},
};
use tokio::sync::broadcast;

/// What a page can follow.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Topic {
    /// The player list (`GET /players`).
    Players,
    /// One player (`GET /players/{uuid}`).
    Player(uuid::Uuid),
    /// Time, weather, spawn and border of the main world (`GET /quick-settings/world`).
    World,
    /// Where online players are and which way they face (the map), several times a second.
    Positions,
}

impl Topic {
    pub fn parse(s: &str) -> Option<Self> {
        match s.split_once(':') {
            None if s == "players" => Some(Topic::Players),
            None if s == "world" => Some(Topic::World),
            None if s == "positions" => Some(Topic::Positions),
            Some(("player", id)) => uuid::Uuid::parse_str(id).ok().map(Topic::Player),
            _ => None,
        }
    }

    /// The SSE event name (`players`, `player:<uuid>`).
    pub fn name(&self) -> String {
        match self {
            Topic::Players => "players".into(),
            Topic::Player(u) => format!("player:{u}"),
            Topic::World => "world".into(),
            Topic::Positions => "positions".into(),
        }
    }
}

struct Feed {
    tx: broadcast::Sender<Arc<Value>>,
    last: Mutex<Option<Arc<Value>>>,
}

/// Whether a new answer is worth sending: something that matters changed, or the volatile parts
/// are older than `VOLATILE_EVERY`.
fn worth_sending(last: Option<&Value>, sent_at: Instant, v: &Value) -> bool {
    match last {
        None => true,
        Some(last) if last == v => false,
        Some(last) => significant(last) != significant(v) || sent_at.elapsed() >= VOLATILE_EVERY,
    }
}

/// The running pollers by server and topic.
type Feeds = HashMap<(uuid::Uuid, Topic), Arc<Feed>>;
static FEEDS: LazyLock<Mutex<Feeds>> = LazyLock::new(Default::default);

/// One answer of a topic, and how long until the next one (the pace the polling had).
async fn poll(ctx: &Ctx, topic: &Topic) -> anyhow::Result<(Value, Duration)> {
    Ok(match topic {
        Topic::Players => {
            let list = crate::players::list(ctx).await?;
            let v = serde_json::to_value(&list)?;
            let live = v.get("plugin").and_then(Value::as_bool).unwrap_or(false);
            (v, Duration::from_secs(if live { 2 } else { 10 }))
        }
        Topic::Player(uuid) => {
            let detail = crate::players::detail(ctx, *uuid).await?;
            let v = serde_json::to_value(&detail)?;
            let live = v.get("source").and_then(Value::as_str) == Some("live");
            (v, Duration::from_secs(if live { 1 } else { 5 }))
        }
        Topic::World => (serde_json::to_value(crate::world_settings::read(ctx).await?)?, Duration::from_secs(10)),
        Topic::Positions => positions(ctx).await?,
    })
}

/// Online players' positions: from the helper four times a second (it answers in milliseconds), else
/// from the player list (saved files, every 5 s). Positions are rounded to a hundredth of a block,
/// facing to a degree, so standing still sends nothing.
async fn positions(ctx: &Ctx) -> anyhow::Result<(Value, Duration)> {
    let round = |v: f64, step: f64| (v / step).round() * step;
    let entry = |uuid: &str, pos: &Value, yaw: &Value, dimension: &Value| -> Option<Value> {
        let p: Vec<f64> = pos.as_array()?.iter().filter_map(Value::as_f64).collect();
        (p.len() == 3).then(|| {
            serde_json::json!({
                "uuid": uuid,
                "pos": [round(p[0], 0.01), round(p[1], 0.01), round(p[2], 0.01)],
                "yaw": yaw.as_f64().map(|y| round(y, 1.0)),
                "dimension": dimension,
            })
        })
    };
    if let Ok(v) = ctx.bridge("players", serde_json::json!({})).await {
        let list: Vec<Value> = v["players"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| entry(p["uuid"].as_str()?, &p["pos"], &p["yaw"], &p["dimension"]))
            .collect();
        return Ok((serde_json::json!({ "players": list, "live": true }), Duration::from_millis(250)));
    }
    let list = serde_json::to_value(crate::players::list(ctx).await?)?;
    let players: Vec<Value> = list["players"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["online"].as_bool() == Some(true))
        .filter_map(|p| entry(p["uuid"].as_str()?, &p["pos"], &p["yaw"], &p["dimension"]))
        .collect();
    Ok((serde_json::json!({ "players": players, "live": false }), Duration::from_secs(5)))
}

/// An answer without what changes on every poll anyway (the server's uptime, tick time and memory):
/// a change elsewhere is sent at once, these at most every 10 seconds.
fn significant(v: &Value) -> Value {
    let mut v = v.clone();
    if let Some(server) = v.get_mut("server").and_then(Value::as_object_mut) {
        for k in ["uptime_ms", "mspt", "memory_used"] {
            server.remove(k);
        }
    }
    v
}

/// How long the volatile parts may lag behind.
const VOLATILE_EVERY: Duration = Duration::from_secs(10);

/// Follows a topic: the receiver, and the last answer to send first.
pub fn subscribe(state: &State, server: &Server, topic: Topic) -> (broadcast::Receiver<Arc<Value>>, Option<Arc<Value>>) {
    let key = (server.uuid, topic.clone());
    let mut feeds = FEEDS.lock();
    if let Some(feed) = feeds.get(&key) {
        return (feed.tx.subscribe(), feed.last.lock().clone());
    }
    let (tx, rx) = broadcast::channel(8);
    let feed = Arc::new(Feed { tx, last: Mutex::new(None) });
    feeds.insert(key.clone(), feed.clone());
    drop(feeds);
    let state = state.clone();
    let server = server.clone();
    tokio::spawn(async move {
        let mut ctx: Option<(Ctx, Instant)> = None;
        let mut sent_at = Instant::now();
        loop {
            if feed.tx.receiver_count() == 0 {
                let mut feeds = FEEDS.lock();
                // a subscriber may have come in between: only leave when there is still nobody
                if feed.tx.receiver_count() == 0 {
                    feeds.remove(&key);
                    break;
                }
            }
            // a fresh context now and then (settings, egg, detection)
            if ctx.as_ref().is_none_or(|(_, at)| at.elapsed() > Duration::from_secs(60)) {
                ctx = Ctx::new(&state, server.clone()).await.ok().map(|c| (c, Instant::now()));
            }
            // the pace counts from the start of a poll (the helper's answer takes its share)
            let started = Instant::now();
            let wait = match &ctx {
                Some((c, _)) => match poll(c, &key.1).await {
                    Ok((v, wait)) => {
                        let changed = worth_sending(feed.last.lock().as_deref(), sent_at, &v);
                        if changed {
                            sent_at = Instant::now();
                            let v = Arc::new(v);
                            *feed.last.lock() = Some(v.clone());
                            let _ = feed.tx.send(v);
                        }
                        wait
                    }
                    Err(e) => {
                        tracing::debug!("stream {:?}: {e:#}", key.1);
                        Duration::from_secs(5)
                    }
                },
                None => Duration::from_secs(5),
            };
            tokio::time::sleep(wait.saturating_sub(started.elapsed())).await;
        }
    });
    (rx, None)
}

/// One SSE message.
pub fn event(name: &str, data: &Value) -> String {
    format!("event: {name}\ndata: {data}\n\n")
}

/// The stream of one page: its topics' answers as events, a comment every 15 s to keep proxies
/// from closing it, and an end after 10 minutes (the browser reconnects, and permissions are
/// checked again). `shape` adjusts an answer for this viewer (e.g. hides the IP).
pub fn open(
    state: &State,
    server: &Server,
    topics: Vec<Topic>,
    shape: impl Fn(&Topic, &Value) -> Value + Send + Sync + 'static,
) -> axum::body::Body {
    let (out, rx) = tokio::sync::mpsc::channel::<String>(32);
    let shape = Arc::new(shape);
    for topic in topics {
        let (mut sub, last) = subscribe(state, server, topic.clone());
        let out = out.clone();
        let shape = shape.clone();
        tokio::spawn(async move {
            let name = topic.name();
            if let Some(v) = last
                && out.send(event(&name, &shape(&topic, &v))).await.is_err()
            {
                return;
            }
            loop {
                match sub.recv().await {
                    Ok(v) => {
                        if out.send(event(&name, &shape(&topic, &v))).await.is_err() {
                            return;
                        }
                    }
                    // too slow: the next answer is complete anyway
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => return,
                }
            }
        });
    }
    // keep-alive and the end of the stream
    let keep = out.clone();
    tokio::spawn(async move {
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(600) {
            tokio::time::sleep(Duration::from_secs(15)).await;
            if keep.send(": keep-alive\n\n".into()).await.is_err() {
                return;
            }
        }
        let _ = keep.send("event: end\ndata: {}\n\n".into()).await;
    });
    drop(out);
    let stream = futures_util::stream::unfold((rx, Instant::now()), |(mut rx, started)| async move {
        if started.elapsed() > Duration::from_secs(605) {
            return None;
        }
        let msg = rx.recv().await?;
        Some((Ok::<_, std::convert::Infallible>(axum::body::Bytes::from(msg)), (rx, started)))
    });
    axum::body::Body::from_stream(stream)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn topics() {
        assert_eq!(Topic::parse("players"), Some(Topic::Players));
        let u = uuid::Uuid::nil();
        assert_eq!(Topic::parse(&format!("player:{u}")), Some(Topic::Player(u)));
        assert_eq!(Topic::parse("player:nope"), None);
        assert_eq!(Topic::parse("map"), None);
        assert_eq!(Topic::Player(u).name(), format!("player:{u}"));
        assert_eq!(event("players", &serde_json::json!({ "a": 1 })), "event: players\ndata: {\"a\":1}\n\n");
        assert_eq!(Topic::parse("world"), Some(Topic::World));
        assert_eq!(Topic::parse("positions"), Some(Topic::Positions));
    }

    #[test]
    fn volatile_stats_wait() {
        let a = serde_json::json!({ "players": [], "server": { "tps": 20.0, "uptime_ms": 1000, "mspt": 0.7 } });
        let b = serde_json::json!({ "players": [], "server": { "tps": 20.0, "uptime_ms": 3000, "mspt": 0.8 } });
        let c = serde_json::json!({ "players": [1], "server": { "tps": 20.0, "uptime_ms": 3000, "mspt": 0.8 } });
        let now = Instant::now();
        assert!(!worth_sending(Some(&a), now, &b));
        assert!(worth_sending(Some(&a), now, &c));
        assert!(worth_sending(Some(&a), now - VOLATILE_EVERY, &b));
        assert!(!worth_sending(Some(&a), now - VOLATILE_EVERY, &a));
        assert!(worth_sending(None, now, &a));
    }
}
