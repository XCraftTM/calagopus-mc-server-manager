//! The last live data of each player (ping, client, locale, IP, backend, …), kept per server so the
//! player's page can still show it, as the last known values, while they are offline.

use parking_lot::Mutex;
use serde_json::Value;
use sqlx::Row;
use std::{
    collections::HashMap,
    sync::LazyLock,
    time::{Duration, Instant},
};

const TABLE: &str = "dev_xcrafttm_mcmanager_player_live";
/// The list and an open player are polled every second or two while someone watches: write each
/// player at most this often (and right away when something but the volatile values changed).
const WRITE_EVERY: Duration = Duration::from_secs(30);
/// What the player file keeps anyway, and what changes on every poll.
const LEFT_OUT: &[&str] = &["inventory", "ender_chest", "equipment"];
const VOLATILE: &[&str] = &["pos", "yaw", "pitch", "ping", "health", "food", "saturation", "exhaustion", "air", "fire", "on_ground", "gliding", "last_played", "xp_progress"];

/// Last write per server and player: when, and the non-volatile part that was written.
type Written = HashMap<(uuid::Uuid, uuid::Uuid), (Instant, Value)>;
static WRITTEN: LazyLock<Mutex<Written>> = LazyLock::new(Default::default);

fn stored(data: &Value) -> Option<serde_json::Map<String, Value>> {
    let mut o = data.as_object()?.clone();
    for k in LEFT_OUT {
        o.remove(*k);
    }
    Some(o)
}

fn significant(o: &serde_json::Map<String, Value>) -> Value {
    Value::Object(o.iter().filter(|(k, _)| !VOLATILE.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect())
}

/// Remembers what the helper sent about an online player (the full player or the list's summary);
/// it is merged into what is stored, so the summary keeps the client and locale of the full one.
/// Runs in the background and never fails the request.
pub fn remember(state: &shared::State, server: uuid::Uuid, player: uuid::Uuid, data: &Value) {
    let Some(o) = stored(data) else { return };
    let key = (server, player);
    let sig = significant(&o);
    {
        let mut written = WRITTEN.lock();
        if let Some((at, last)) = written.get(&key)
            && at.elapsed() < WRITE_EVERY
            && sig.as_object().is_some_and(|s| s.iter().all(|(k, v)| last.get(k) == Some(v)))
        {
            return;
        }
        let merged = match written.get(&key) {
            Some((_, Value::Object(last))) => {
                let mut m = last.clone();
                m.extend(sig.as_object().cloned().unwrap_or_default());
                Value::Object(m)
            }
            _ => sig,
        };
        written.insert(key, (Instant::now(), merged));
    }
    let state = state.clone();
    let json = Value::Object(o).to_string();
    tokio::spawn(async move {
        let result = sqlx::query(sqlx::AssertSqlSafe(format!(
            r#"INSERT INTO "{TABLE}" (server_uuid, player_uuid, data, updated) VALUES ($1, $2, $3, $4)
               ON CONFLICT (server_uuid, player_uuid)
               DO UPDATE SET data = ("{TABLE}".data::jsonb || EXCLUDED.data::jsonb)::text, updated = EXCLUDED.updated"#
        )))
        .bind(server)
        .bind(player)
        .bind(json)
        .bind(chrono::Utc::now().timestamp_millis())
        .execute(state.database.write())
        .await;
        if let Err(e) = result {
            tracing::debug!("could not store the last live data of {player}: {e}");
            WRITTEN.lock().remove(&key);
        }
    });
}

/// Moves the player's "last seen online" forward to `at` (the game's logout time from the player
/// file), so the player list shows the same time as the player's page.
pub fn seen_at(state: &shared::State, server: uuid::Uuid, player: uuid::Uuid, at: i64) {
    let state = state.clone();
    tokio::spawn(async move {
        let result = sqlx::query(sqlx::AssertSqlSafe(format!(
            r#"INSERT INTO "{TABLE}" (server_uuid, player_uuid, data, updated) VALUES ($1, $2, '{{}}', $3)
               ON CONFLICT (server_uuid, player_uuid) DO UPDATE SET updated = GREATEST("{TABLE}".updated, EXCLUDED.updated)"#
        )))
        .bind(server)
        .bind(player)
        .bind(at)
        .execute(state.database.write())
        .await;
        if let Err(e) = result {
            tracing::debug!("could not store when {player} was last seen: {e}");
        }
    });
}

/// The player's last live data and when it was seen (unix ms).
pub async fn get(state: &shared::State, server: uuid::Uuid, player: uuid::Uuid) -> Option<(Value, i64)> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(r#"SELECT data, updated FROM "{TABLE}" WHERE server_uuid = $1 AND player_uuid = $2"#)))
        .bind(server)
        .bind(player)
        .fetch_optional(state.database.read())
        .await
        .ok()??;
    let data: String = row.try_get("data").ok()?;
    Some((serde_json::from_str(&data).ok()?, row.try_get("updated").ok()?))
}

/// When each player of the server was last seen online (unix ms).
pub async fn seen(state: &shared::State, server: uuid::Uuid) -> HashMap<uuid::Uuid, i64> {
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(r#"SELECT player_uuid, updated FROM "{TABLE}" WHERE server_uuid = $1"#)))
        .bind(server)
        .fetch_all(state.database.read())
        .await
        .unwrap_or_default();
    rows.iter().filter_map(|r| Some((r.try_get("player_uuid").ok()?, r.try_get("updated").ok()?))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn leaves_out_inventories_and_volatile_values() {
        let o = stored(&json!({ "uuid": "x", "ping": 20, "locale": "de_de", "inventory": [1], "equipment": {} })).unwrap();
        assert!(!o.contains_key("inventory") && !o.contains_key("equipment"));
        assert_eq!(significant(&o), json!({ "uuid": "x", "locale": "de_de" }));
    }
}
