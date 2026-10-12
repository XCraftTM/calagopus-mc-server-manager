//! Connection to the optional helper plugin.
//!
//! The plugin listens on a unix socket in the server's root folder (`.mcmanager.sock`). The panel
//! reaches it through a Wings socket tunnel, so the server never needs to reach the panel and no
//! credentials have to be configured: whoever can open a Wings tunnel to the server *is* the panel.
//!
//! Protocol: newline-delimited JSON. On connect the plugin sends `{"hello": {...}}`. Requests are
//! `{"id": n, "type": "...", ...}`, responses `{"id": n, "ok": true, "data": ...}` or
//! `{"id": n, "ok": false, "error": "..."}`. Lines without an `id` are events and are ignored here.

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock},
    time::{Duration, Instant},
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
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

struct Conn {
    reader: BufReader<wings_api::tunnel::QueryStreamTunnel>,
    hello: Hello,
    next_id: u64,
    last_used: Instant,
}

type Slot = Arc<tokio::sync::Mutex<Option<Conn>>>;

static POOL: LazyLock<Mutex<HashMap<uuid::Uuid, Slot>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Debug)]
pub enum BridgeError {
    /// No plugin socket (not installed, or the server is stopped).
    NotConnected(String),
    /// The plugin answered with an error.
    Remote(String),
    Other(anyhow::Error),
}

impl std::fmt::Display for BridgeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BridgeError::NotConnected(m) => write!(f, "helper plugin not reachable: {m}"),
            BridgeError::Remote(m) => write!(f, "{m}"),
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

fn slot(server: uuid::Uuid) -> Slot {
    POOL.lock().entry(server).or_default().clone()
}

async fn read_line(reader: &mut BufReader<wings_api::tunnel::QueryStreamTunnel>, timeout: Duration) -> Result<Value, BridgeError> {
    let mut buf = Vec::new();
    let fut = async {
        loop {
            let chunk = reader.fill_buf().await.map_err(|e| BridgeError::Other(e.into()))?;
            if chunk.is_empty() {
                return Err(BridgeError::NotConnected("connection closed".into()));
            }
            if let Some(pos) = chunk.iter().position(|b| *b == b'\n') {
                buf.extend_from_slice(&chunk[..pos]);
                reader.consume(pos + 1);
                return Ok(());
            }
            let n = chunk.len();
            buf.extend_from_slice(chunk);
            reader.consume(n);
            if buf.len() > MAX_LINE {
                return Err(BridgeError::Other(anyhow::anyhow!("plugin response too large")));
            }
        }
    };
    tokio::time::timeout(timeout, fut)
        .await
        .map_err(|_| BridgeError::Other(anyhow::anyhow!("helper plugin did not answer in time")))??;
    serde_json::from_slice(&buf).map_err(|e| BridgeError::Other(anyhow::anyhow!("invalid plugin message: {e}")))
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
    let mut reader = BufReader::with_capacity(64 * 1024, tunnel);
    let hello = read_line(&mut reader, timeout).await?;
    let hello: Hello = serde_json::from_value(hello.get("hello").cloned().unwrap_or(Value::Null))
        .map_err(|_| BridgeError::NotConnected("unexpected greeting".into()))?;
    if hello.protocol > PROTOCOL {
        return Err(BridgeError::NotConnected(format!(
            "plugin speaks protocol {} but the panel only knows {PROTOCOL}; update the extension",
            hello.protocol
        )));
    }
    Ok(Conn { reader, hello, next_id: 1, last_used: Instant::now() })
}

/// Hello of the connected plugin, connecting if needed.
pub async fn hello(client: &WingsClient, server: uuid::Uuid, timeout: Duration) -> Result<Hello, BridgeError> {
    let slot = slot(server);
    let mut guard = slot.lock().await;
    if guard.as_ref().is_none_or(|c| c.last_used.elapsed() > IDLE) {
        *guard = Some(connect(client, server, timeout).await?);
    }
    Ok(guard.as_ref().unwrap().hello.clone())
}

/// Sends one request and waits for its response.
pub async fn request(client: &WingsClient, server: uuid::Uuid, kind: &str, mut params: Value, timeout: Duration) -> Result<Value, BridgeError> {
    let slot = slot(server);
    let mut guard = slot.lock().await;
    for attempt in 0..2 {
        if guard.as_ref().is_none_or(|c| c.last_used.elapsed() > IDLE) {
            *guard = Some(connect(client, server, timeout).await?);
        }
        let conn = guard.as_mut().unwrap();
        let id = conn.next_id;
        conn.next_id += 1;
        if !params.is_object() {
            params = Value::Object(Default::default());
        }
        params["id"] = Value::from(id);
        params["type"] = Value::from(kind);
        let mut line = serde_json::to_vec(&params).map_err(|e| BridgeError::Other(e.into()))?;
        line.push(b'\n');

        let write = async {
            let w = conn.reader.get_mut();
            w.write_all(&line).await?;
            w.flush().await
        };
        if let Err(e) = write.await {
            *guard = None;
            if attempt == 0 {
                continue;
            }
            return Err(BridgeError::NotConnected(e.to_string()));
        }

        loop {
            let msg = match read_line(&mut conn.reader, timeout).await {
                Ok(m) => m,
                Err(e) => {
                    *guard = None;
                    if attempt == 0 && matches!(e, BridgeError::NotConnected(_)) {
                        break;
                    }
                    return Err(e);
                }
            };
            if msg.get("id").and_then(Value::as_u64) != Some(id) {
                continue; // events or stale answers
            }
            conn.last_used = Instant::now();
            if msg.get("ok").and_then(Value::as_bool) == Some(true) {
                return Ok(msg.get("data").cloned().unwrap_or(Value::Null));
            }
            return Err(BridgeError::Remote(
                msg.get("error").and_then(Value::as_str).unwrap_or("plugin error").to_string(),
            ));
        }
    }
    Err(BridgeError::NotConnected("connection lost".into()))
}

/// Drops idle connections (called from a background task).
pub fn reap_idle() {
    let slots: Vec<(uuid::Uuid, Slot)> = POOL.lock().iter().map(|(k, v)| (*k, v.clone())).collect();
    for (server, slot) in slots {
        if let Ok(mut guard) = slot.try_lock()
            && guard.as_ref().is_none_or(|c| c.last_used.elapsed() > IDLE)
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
