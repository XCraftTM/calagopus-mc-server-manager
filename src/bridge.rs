//! Connection to the optional helper plugin.
//!
//! The plugin listens on a unix socket in the server's root folder (`.mcmanager.sock`). The panel
//! reaches it through a Wings socket tunnel, so the server never needs to reach the panel and no
//! credentials have to be configured: whoever can open a Wings tunnel to the server *is* the panel.
//!
//! Protocol: newline-delimited JSON. On connect the plugin sends `{"hello": {...}}`. Requests are
//! `{"id": n, "type": "...", "timeout_ms": t, ...}`, responses `{"id": n, "ok": true, "data": ...}` or
//! `{"id": n, "ok": false, "error": "...", "code": "..."}`. Lines without an `id` are events and are
//! ignored here.
//!
//! `timeout_ms` is how long the panel waits; the helper gives up a little earlier. The error codes:
//! `unsupported` (the helper doesn't know the request, action or feature), `not_run` (the server never
//! got to it and never will), `still_running` (started, not finished in time).
//!
//! One connection per server carries every request: each is matched to its answer by `id`, so a slow
//! request doesn't hold up the others (the helper works on several at once).

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock},
    time::{Duration, Instant},
};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::oneshot;
use wings_api::client::{ApiHttpError, WingsClient};

pub const SOCKET_PATH: &str = ".mcmanager.sock";
pub const PROTOCOL: i64 = 1;
const MAX_LINE: usize = 16 * 1024 * 1024;
const IDLE: Duration = Duration::from_secs(60);

#[derive(Serialize, Deserialize, Clone, Debug, Default, utoipa::ToSchema)]
pub struct Hello {
    #[serde(default)]
    pub protocol: i64,
    #[serde(default)]
    pub plugin_version: String,
    /// SHA-256 of the plugin's jar, to spot builds that kept the version number.
    #[serde(default)]
    pub jar_sha256: Option<String>,
    /// `bukkit` or `velocity`
    #[serde(default)]
    pub platform: String,
    /// e.g. `Paper`, `Purpur`, `Folia`, `Velocity`
    #[serde(default)]
    pub software: String,
    #[serde(default)]
    pub software_version: String,
    #[serde(default)]
    pub minecraft_version: Option<String>,
    #[serde(default)]
    pub data_version: Option<i32>,
    #[serde(default)]
    pub capabilities: Vec<String>,
}

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Value>>>>;

struct Conn {
    hello: Hello,
    writer: tokio::sync::Mutex<Box<dyn AsyncWrite + Send + Unpin>>,
    /// Requests waiting for their answer. The reader task empties it when the connection ends.
    pending: Pending,
    next_id: AtomicU64,
    last_used: Mutex<Instant>,
    alive: Arc<AtomicBool>,
    reader: tokio::task::JoinHandle<()>,
}

impl Drop for Conn {
    fn drop(&mut self) {
        self.reader.abort();
    }
}

type Slot = Arc<tokio::sync::Mutex<Option<Arc<Conn>>>>;

static POOL: LazyLock<Mutex<HashMap<uuid::Uuid, Slot>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Debug)]
pub enum BridgeError {
    /// No helper socket (not installed, or the server is stopped), or the request never left the panel.
    NotConnected(String),
    /// The helper doesn't know this request, action or feature (an older helper, another platform).
    Unsupported(String),
    /// The helper refused the request or failed at it.
    Remote(String),
    /// The helper never started the request (the server didn't get to it in time) and never will.
    NotRun(String),
    /// Sent, but what became of it is unknown: no answer in time, the connection dropped, or the
    /// helper is still working on it. It may have been applied, or may still be.
    Uncertain(String),
    Other(anyhow::Error),
}

impl BridgeError {
    /// Whether the request certainly did nothing, so doing it another way (console commands, the
    /// files) can't do it twice.
    pub fn may_fall_back(&self) -> bool {
        matches!(self, BridgeError::NotConnected(_) | BridgeError::Unsupported(_) | BridgeError::NotRun(_))
    }
}

impl std::fmt::Display for BridgeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BridgeError::NotConnected(m) => write!(f, "helper plugin not reachable: {m}"),
            BridgeError::Unsupported(m) | BridgeError::Remote(m) | BridgeError::NotRun(m) | BridgeError::Uncertain(m) => write!(f, "{m}"),
            BridgeError::Other(e) => write!(f, "{e:#}"),
        }
    }
}

impl std::error::Error for BridgeError {}

impl From<anyhow::Error> for BridgeError {
    fn from(e: anyhow::Error) -> Self {
        BridgeError::Other(e)
    }
}

/// Requests that only read (or save what is already there): sending one twice changes nothing, so a
/// connection that dropped before the answer came is no reason to give up.
fn is_idempotent(kind: &str) -> bool {
    matches!(
        kind,
        "ping"
            | "info"
            | "players"
            | "player"
            | "player.save"
            | "server.save"
            | "chat.history"
            | "luckperms.lookup"
            | "registry.enchantments"
            | "world.gamerules"
            | "world.list"
            | "world.surface"
            | "world.pregenerate.status"
    )
}

fn slot(server: uuid::Uuid) -> Slot {
    POOL.lock().entry(server).or_default().clone()
}

/// One line as JSON; `None` at the end of the connection. Lines that aren't JSON are skipped.
async fn read_message<R: AsyncBufRead + Unpin>(reader: &mut R) -> Result<Option<Value>, BridgeError> {
    loop {
        let mut buf = Vec::new();
        loop {
            let chunk = reader.fill_buf().await.map_err(|e| BridgeError::Other(e.into()))?;
            if chunk.is_empty() {
                return Ok(None);
            }
            if let Some(pos) = chunk.iter().position(|b| *b == b'\n') {
                buf.extend_from_slice(&chunk[..pos]);
                reader.consume(pos + 1);
                break;
            }
            let n = chunk.len();
            buf.extend_from_slice(chunk);
            reader.consume(n);
            if buf.len() > MAX_LINE {
                return Err(BridgeError::Other(anyhow::anyhow!("plugin response too large")));
            }
        }
        if let Ok(v) = serde_json::from_slice::<Value>(&buf) {
            return Ok(Some(v));
        }
    }
}

impl Conn {
    /// Reads the greeting and starts the task that hands every answer to the request waiting for it.
    async fn open<S: AsyncRead + AsyncWrite + Send + Unpin + 'static>(stream: S, timeout: Duration) -> Result<Conn, BridgeError> {
        let (read, write) = tokio::io::split(stream);
        let mut reader = BufReader::with_capacity(64 * 1024, read);
        let greeting = tokio::time::timeout(timeout, read_message(&mut reader))
            .await
            .map_err(|_| BridgeError::NotConnected("the helper did not greet in time".into()))??
            .ok_or_else(|| BridgeError::NotConnected("connection closed".into()))?;
        let hello: Hello = serde_json::from_value(greeting.get("hello").cloned().unwrap_or(Value::Null))
            .map_err(|_| BridgeError::NotConnected("unexpected greeting".into()))?;
        if hello.protocol > PROTOCOL {
            return Err(BridgeError::NotConnected(format!(
                "plugin speaks protocol {} but the panel only knows {PROTOCOL}; update the extension",
                hello.protocol
            )));
        }
        let pending: Pending = Default::default();
        let alive = Arc::new(AtomicBool::new(true));
        let reader = tokio::spawn({
            let (pending, alive) = (pending.clone(), alive.clone());
            async move {
                while let Ok(Some(msg)) = read_message(&mut reader).await {
                    // lines without an id are events; an id nobody waits for is a late answer
                    let waiting = msg.get("id").and_then(Value::as_u64).and_then(|id| pending.lock().remove(&id));
                    if let Some(tx) = waiting {
                        let _ = tx.send(msg);
                    }
                }
                // dropping the senders tells everyone still waiting that no answer will come
                alive.store(false, Ordering::SeqCst);
                pending.lock().clear();
            }
        });
        Ok(Conn {
            hello,
            writer: tokio::sync::Mutex::new(Box::new(write)),
            pending,
            next_id: AtomicU64::new(1),
            last_used: Mutex::new(Instant::now()),
            alive,
            reader,
        })
    }

    fn usable(&self) -> bool {
        self.alive.load(Ordering::SeqCst) && self.last_used.lock().elapsed() <= IDLE
    }

    /// Sends one request and waits for its answer until `deadline`. `Err` means the connection is
    /// gone: `sent` says whether the request had left by then.
    async fn call(&self, kind: &str, params: &Value, deadline: Instant) -> Result<Result<Value, BridgeError>, Lost> {
        let left = |what: &str| {
            let d = deadline.saturating_duration_since(Instant::now());
            if d.is_zero() { Err(BridgeError::NotRun(format!("the helper connection was busy ({what})"))) } else { Ok(d) }
        };
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let mut request = params.as_object().cloned().unwrap_or_default();
        request.insert("id".into(), Value::from(id));
        request.insert("type".into(), Value::from(kind));
        let wait = match left("before sending") {
            Ok(d) => d,
            Err(e) => return Ok(Err(e)),
        };
        request.insert("timeout_ms".into(), Value::from(wait.as_millis() as u64));
        let mut line = match serde_json::to_vec(&request) {
            Ok(l) => l,
            Err(e) => return Ok(Err(BridgeError::Other(e.into()))),
        };
        line.push(b'\n');

        let (tx, rx) = oneshot::channel();
        self.pending.lock().insert(id, tx);
        if !self.alive.load(Ordering::SeqCst) {
            self.pending.lock().remove(&id);
            return Err(Lost { sent: false });
        }
        let written = tokio::time::timeout(wait, async {
            let mut w = self.writer.lock().await;
            w.write_all(&line).await?;
            w.flush().await
        })
        .await;
        match written {
            Ok(Ok(())) => {}
            // a line cut off in the middle is no request: the helper can't parse it
            Ok(Err(_)) | Err(_) => {
                self.pending.lock().remove(&id);
                self.alive.store(false, Ordering::SeqCst);
                return Err(Lost { sent: false });
            }
        }
        *self.last_used.lock() = Instant::now();
        let wait = deadline.saturating_duration_since(Instant::now());
        match tokio::time::timeout(wait, rx).await {
            Ok(Ok(msg)) => {
                *self.last_used.lock() = Instant::now();
                Ok(answer(&msg))
            }
            Ok(Err(_)) => Err(Lost { sent: true }),
            Err(_) => {
                self.pending.lock().remove(&id);
                Ok(Err(BridgeError::Uncertain("the helper did not answer in time".into())))
            }
        }
    }
}

struct Lost {
    sent: bool,
}

/// What a response line means.
fn answer(msg: &Value) -> Result<Value, BridgeError> {
    if msg.get("ok").and_then(Value::as_bool) == Some(true) {
        return Ok(msg.get("data").cloned().unwrap_or(Value::Null));
    }
    let text = msg.get("error").and_then(Value::as_str).unwrap_or("plugin error").to_string();
    Err(match msg.get("code").and_then(Value::as_str) {
        Some("unsupported") => BridgeError::Unsupported(text),
        Some("not_run") => BridgeError::NotRun(text),
        Some("still_running") => BridgeError::Uncertain(text),
        // helpers before the codes: by their texts
        _ if text.contains("unknown request type") || text.contains("unsupported action") || text.contains("not supported") => BridgeError::Unsupported(text),
        // those let a request that waited too long run later anyway
        _ if text.contains("did not run the request in time") => BridgeError::Uncertain(text),
        _ => BridgeError::Remote(text),
    })
}

async fn connect(client: &WingsClient, server: uuid::Uuid, timeout: Duration) -> Result<Conn, BridgeError> {
    let tunnel = match tokio::time::timeout(timeout, client.open_tunnel_unix(server, SOCKET_PATH, &[])).await {
        Err(_) => return Err(BridgeError::NotConnected("timed out".into())),
        Ok(Ok(t)) => t,
        Ok(Err(ApiHttpError::Http(status, e))) => {
            return Err(BridgeError::NotConnected(match status.as_u16() {
                404 => "plugin socket not found (plugin not installed or server stopped)".into(),
                409 => "plugin socket is stale (server stopped)".into(),
                501 => "node does not support socket tunnels".into(),
                _ => e.error.to_string(),
            }));
        }
        Ok(Err(e)) => return Err(BridgeError::NotConnected(anyhow::Error::from(e).to_string())),
    };
    Conn::open(tunnel, timeout).await
}

/// The server's connection, opened if there is none (or it is dead or has been idle for long).
async fn connection(client: &WingsClient, server: uuid::Uuid, timeout: Duration) -> Result<Arc<Conn>, BridgeError> {
    let slot = slot(server);
    let mut guard = tokio::time::timeout(timeout, slot.lock())
        .await
        .map_err(|_| BridgeError::NotConnected("timed out waiting for the connection".into()))?;
    if let Some(conn) = guard.as_ref()
        && conn.usable()
    {
        return Ok(conn.clone());
    }
    *guard = None;
    let conn = Arc::new(connect(client, server, timeout).await?);
    *guard = Some(conn.clone());
    Ok(conn)
}

/// Forgets `conn` (and only it: somebody else may have reconnected already).
async fn discard(server: uuid::Uuid, conn: &Arc<Conn>) {
    let slot = slot(server);
    let mut guard = slot.lock().await;
    if guard.as_ref().is_some_and(|c| Arc::ptr_eq(c, conn)) {
        *guard = None;
    }
}

/// Hello of the connected plugin, connecting if needed.
pub async fn hello(client: &WingsClient, server: uuid::Uuid, timeout: Duration) -> Result<Hello, BridgeError> {
    Ok(connection(client, server, timeout).await?.hello.clone())
}

/// Sends one request and waits for its response, `timeout` in all. A connection that turns out to be
/// dead is replaced once; a request that had already left is only sent again when it is one that
/// changes nothing.
pub async fn request(client: &WingsClient, server: uuid::Uuid, kind: &str, params: Value, timeout: Duration) -> Result<Value, BridgeError> {
    let deadline = Instant::now() + timeout;
    for attempt in 0..2 {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        let conn = connection(client, server, left).await?;
        match conn.call(kind, &params, deadline).await {
            Ok(result) => return result,
            Err(lost) => {
                discard(server, &conn).await;
                if lost.sent && !is_idempotent(kind) {
                    return Err(BridgeError::Uncertain("the connection to the helper dropped before it answered".into()));
                }
                if attempt == 1 {
                    return Err(BridgeError::NotConnected("connection lost".into()));
                }
            }
        }
    }
    Err(BridgeError::NotConnected("timed out".into()))
}

/// Drops idle and dead connections (called from a background task).
pub fn reap_idle() {
    let slots: Vec<(uuid::Uuid, Slot)> = POOL.lock().iter().map(|(k, v)| (*k, v.clone())).collect();
    for (server, slot) in slots {
        if let Ok(mut guard) = slot.try_lock()
            && guard.as_ref().is_none_or(|c| !c.usable())
        {
            *guard = None;
            drop(guard);
            POOL.lock().remove(&server);
        }
    }
}

pub fn forget(server: uuid::Uuid) {
    POOL.lock().remove(&server);
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncReadExt;

    /// A helper on the other end of a pipe: greets, then answers every request line through `reply`
    /// (`None`: no answer).
    fn helper(reply: impl Fn(Value) -> Option<Value> + Send + 'static) -> tokio::io::DuplexStream {
        let (panel, mut server) = tokio::io::duplex(64 * 1024);
        tokio::spawn(async move {
            server.write_all(b"{\"hello\":{\"protocol\":1,\"platform\":\"bukkit\"}}\n").await.unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                let n = match server.read(&mut chunk).await {
                    Ok(0) | Err(_) => return,
                    Ok(n) => n,
                };
                buf.extend_from_slice(&chunk[..n]);
                while let Some(pos) = buf.iter().position(|b| *b == b'\n') {
                    let line: Vec<u8> = buf.drain(..=pos).collect();
                    let request: Value = serde_json::from_slice(&line).unwrap();
                    if let Some(mut answer) = reply(request.clone()) {
                        answer["id"] = request["id"].clone();
                        let mut out = serde_json::to_vec(&answer).unwrap();
                        out.push(b'\n');
                        if server.write_all(&out).await.is_err() {
                            return;
                        }
                    }
                }
            }
        });
        panel
    }

    fn soon() -> Instant {
        Instant::now() + Duration::from_millis(300)
    }

    #[tokio::test]
    async fn answers_reach_their_requests() {
        // answers come back in the opposite order; "slow" gets none at all
        let stream = helper(|r| match r["type"].as_str()? {
            "slow" => None,
            kind => Some(serde_json::json!({ "ok": true, "data": { "kind": kind, "timeout_ms": r["timeout_ms"] } })),
        });
        let conn = Conn::open(stream, Duration::from_secs(1)).await.unwrap();
        assert_eq!(conn.hello.platform, "bukkit");
        let params = serde_json::json!({ "x": 1 });
        let (slow, a, b) = tokio::join!(
            conn.call("slow", &Value::Null, soon()),
            conn.call("a", &params, soon()),
            conn.call("b", &Value::Null, soon()),
        );
        assert!(matches!(slow, Ok(Err(BridgeError::Uncertain(_)))));
        let a = a.ok().unwrap().unwrap();
        assert_eq!(a["kind"], "a");
        assert!(a["timeout_ms"].as_u64().is_some_and(|t| t > 0 && t <= 300));
        assert_eq!(b.ok().unwrap().unwrap()["kind"], "b");
        // the connection is still good after a request timed out
        assert!(conn.usable());
        assert!(conn.pending.lock().is_empty());
    }

    #[tokio::test]
    async fn a_dropped_connection_is_reported_as_sent() {
        let (panel, mut server) = tokio::io::duplex(1024);
        tokio::spawn(async move {
            server.write_all(b"{\"hello\":{\"protocol\":1}}\n").await.unwrap();
            let mut one = [0u8; 1];
            let _ = server.read(&mut one).await;
            // gone without an answer
        });
        let conn = Conn::open(panel, Duration::from_secs(1)).await.unwrap();
        let lost = conn.call("player.action", &Value::Null, soon()).await.err().unwrap();
        assert!(lost.sent);
        assert!(!conn.usable());
        // a dead connection takes nothing more
        assert!(!conn.call("ping", &Value::Null, soon()).await.err().unwrap().sent);
    }

    #[test]
    fn error_codes() {
        let kind = |v: Value| answer(&v).unwrap_err();
        assert!(matches!(kind(serde_json::json!({ "ok": false, "error": "x", "code": "unsupported" })), BridgeError::Unsupported(_)));
        assert!(matches!(kind(serde_json::json!({ "ok": false, "error": "x", "code": "not_run" })), BridgeError::NotRun(_)));
        assert!(matches!(kind(serde_json::json!({ "ok": false, "error": "x", "code": "still_running" })), BridgeError::Uncertain(_)));
        assert!(matches!(kind(serde_json::json!({ "ok": false, "error": "unknown request type: x" })), BridgeError::Unsupported(_)));
        assert!(matches!(kind(serde_json::json!({ "ok": false, "error": "the server did not run the request in time (lagging?)" })), BridgeError::Uncertain(_)));
        assert!(matches!(kind(serde_json::json!({ "ok": false, "error": "no such player" })), BridgeError::Remote(_)));
        assert!(BridgeError::Unsupported(String::new()).may_fall_back());
        assert!(BridgeError::NotRun(String::new()).may_fall_back());
        assert!(!BridgeError::Uncertain(String::new()).may_fall_back());
        assert!(!BridgeError::Remote(String::new()).may_fall_back());
        assert!(is_idempotent("players") && !is_idempotent("player.inventory"));
    }
}
