//! Inventory snapshots: a copy of a player's inventory, armor, off hand and ender chest before every
//! change from the panel (edits, kills, restores), per server, to look at and restore later.

use crate::{
    ctx::Ctx,
    mc::{
        item::{self, ItemSpec, ItemView},
        player::{InventoryOp, PlayerView},
    },
    players,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::collections::BTreeMap;

const TABLE: &str = "dev_xcrafttm_mcmanager_inventory_snapshots";
/// Snapshots kept per player and server; older ones go.
pub const KEEP: i64 = 50;
/// Cap across all players on one server so database growth stays bounded.
const KEEP_PER_SERVER: i64 = 2000;
/// Edits by the same user within this time share the snapshot taken before the first of them, so
/// dragging items around doesn't push older snapshots out.
const COALESCE_SECS: i64 = 120;
/// Shulker boxes full of written books add up; a snapshot larger than this isn't kept.
const MAX_BYTES: usize = 8 * 1024 * 1024;

/// Every slot a snapshot covers, in the inventory's order.
pub fn all_slots() -> impl Iterator<Item = String> {
    (0..36)
        .map(|i| format!("inv:{i}"))
        .chain(["armor:head", "armor:chest", "armor:legs", "armor:feet", "offhand"].map(String::from))
        .chain((0..27).map(|i| format!("ender:{i}")))
}

/// Slot → item SNBT of everything a player carries.
pub type Items = BTreeMap<String, String>;

pub fn capture(view: &PlayerView) -> Items {
    let mut items = Items::new();
    for (prefix, list) in [("inv", &view.inventory), ("ender", &view.ender_chest)] {
        for i in list {
            if let Some(slot) = i.slot {
                items.insert(format!("{prefix}:{slot}"), i.raw.clone());
            }
        }
    }
    let eq = &view.equipment;
    for (slot, i) in [
        ("armor:head", &eq.head),
        ("armor:chest", &eq.chest),
        ("armor:legs", &eq.legs),
        ("armor:feet", &eq.feet),
        ("offhand", &eq.offhand),
    ] {
        if let Some(i) = i {
            items.insert(slot.into(), i.raw.clone());
        }
    }
    items
}

#[derive(Serialize, Deserialize)]
struct StoredItem {
    slot: String,
    snbt: String,
}

fn encode(items: &Items) -> String {
    let list: Vec<StoredItem> = items.iter().map(|(slot, snbt)| StoredItem { slot: slot.clone(), snbt: snbt.clone() }).collect();
    serde_json::to_string(&list).unwrap_or_else(|_| "[]".into())
}

fn decode(text: &str) -> Items {
    serde_json::from_str::<Vec<StoredItem>>(text).unwrap_or_default().into_iter().map(|i| (i.slot, i.snbt)).collect()
}

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct Snapshot {
    pub uuid: uuid::Uuid,
    pub user_uuid: Option<uuid::Uuid>,
    pub user_name: String,
    /// What followed: `inventory` (an edit), `kill` or `restore`.
    pub reason: String,
    /// `live` (the helper) or `saved` (the player file, maybe some minutes old for online players).
    pub source: String,
    /// Occupied slots.
    pub count: usize,
    /// Minecraft data version of the player when the snapshot was taken.
    pub data_version: Option<i32>,
    pub created: chrono::NaiveDateTime,
}

fn map_summary(row: &sqlx::postgres::PgRow) -> Result<Snapshot, sqlx::Error> {
    let count: i32 = row.try_get("item_count")?;
    Ok(Snapshot {
        uuid: row.try_get("uuid")?,
        user_uuid: row.try_get("user_uuid")?,
        user_name: row.try_get("user_name")?,
        reason: row.try_get("reason")?,
        source: row.try_get("source")?,
        count: count.max(0) as usize,
        data_version: row.try_get("data_version")?,
        created: row.try_get("created")?,
    })
}

fn map_full(row: &sqlx::postgres::PgRow) -> Result<(Snapshot, String), sqlx::Error> {
    let items: String = row.try_get("items")?;
    let count: Option<i32> = row.try_get("item_count")?;
    Ok((
        Snapshot {
            uuid: row.try_get("uuid")?,
            user_uuid: row.try_get("user_uuid")?,
            user_name: row.try_get("user_name")?,
            reason: row.try_get("reason")?,
            source: row.try_get("source")?,
            count: count.map(|c| c.max(0) as usize).unwrap_or_else(|| decode(&items).len()),
            data_version: row.try_get("data_version")?,
            created: row.try_get("created")?,
        },
        items,
    ))
}

pub struct Author<'a> {
    pub uuid: uuid::Uuid,
    pub name: &'a str,
}

/// Stores a snapshot unless it is the same as the newest one, or the same user's edits follow
/// each other closely (the snapshot before the first edit covers them).
pub async fn save(ctx: &Ctx, player: uuid::Uuid, author: &Author<'_>, reason: &str, source: &str, items: &Items, data_version: Option<i32>) -> anyhow::Result<()> {
    let text = encode(items);
    if text.len() > MAX_BYTES {
        anyhow::bail!("the inventory is too large for a snapshot");
    }
    let state = &ctx.state;
    let server = ctx.uuid();
    let newest = sqlx::query(sqlx::AssertSqlSafe(format!(
        r#"SELECT user_uuid, reason, items, EXTRACT(EPOCH FROM (now() - created))::bigint AS age FROM "{TABLE}"
           WHERE server_uuid = $1 AND player_uuid = $2 ORDER BY created DESC LIMIT 1"#
    )))
    .bind(server)
    .bind(player)
    .fetch_optional(state.database.read())
    .await?;
    if let Some(row) = newest {
        let same_items = row.try_get::<String, _>("items")? == text;
        let user: Option<uuid::Uuid> = row.try_get("user_uuid")?;
        let last_reason: String = row.try_get("reason")?;
        let age: i64 = row.try_get::<Option<i64>, _>("age")?.unwrap_or(i64::MAX);
        if same_items || (reason == "inventory" && last_reason == "inventory" && user == Some(author.uuid) && age < COALESCE_SECS) {
            return Ok(());
        }
    }
    sqlx::query(sqlx::AssertSqlSafe(format!(
        r#"INSERT INTO "{TABLE}" (uuid, server_uuid, player_uuid, user_uuid, user_name, reason, source, items, item_count, data_version)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)"#
    )))
    .bind(uuid::Uuid::new_v4())
    .bind(server)
    .bind(player)
    .bind(author.uuid)
    .bind(author.name)
    .bind(reason)
    .bind(source)
    .bind(&text)
    .bind(items.len() as i32)
    .bind(data_version)
    .execute(state.database.write())
    .await?;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        r#"DELETE FROM "{TABLE}" WHERE server_uuid = $1 AND player_uuid = $2 AND uuid NOT IN (
               SELECT uuid FROM "{TABLE}" WHERE server_uuid = $1 AND player_uuid = $2 ORDER BY created DESC LIMIT $3
           )"#
    )))
    .bind(server)
    .bind(player)
    .bind(KEEP)
    .execute(state.database.write())
    .await?;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        r#"DELETE FROM "{TABLE}" WHERE server_uuid = $1 AND uuid NOT IN (
               SELECT uuid FROM "{TABLE}" WHERE server_uuid = $1 ORDER BY created DESC LIMIT $2
           )"#
    )))
    .bind(server)
    .bind(KEEP_PER_SERVER)
    .execute(state.database.write())
    .await?;
    Ok(())
}

/// Takes a snapshot of what the player carries now and returns it, or `None` when there is none to
/// keep (no data, a helper that doesn't answer, the database refused it). Edits go ahead either way
/// (a line in the log); a restore needs it, to be undone.
pub async fn before_change(ctx: &Ctx, player: uuid::Uuid, author: &Author<'_>, reason: &str) -> Option<Items> {
    match players::storage(ctx, player).await {
        Ok(Some((view, source))) => {
            let items = capture(&view);
            if let Err(e) = save(ctx, player, author, reason, source, &items, Some(view.data_version)).await {
                tracing::warn!("could not store an inventory snapshot of {player}: {e:#}");
                return None;
            }
            Some(items)
        }
        Ok(None) => None,
        Err(e) => {
            tracing::debug!("no inventory snapshot of {player}: {e:#}");
            None
        }
    }
}

/// Saves a snapshot from a [`PlayerView`] already loaded (avoids a second read on inventory edits).
pub async fn save_view(ctx: &Ctx, player: uuid::Uuid, author: &Author<'_>, reason: &str, source: &str, view: &PlayerView) -> Option<Items> {
    let items = capture(view);
    if let Err(e) = save(ctx, player, author, reason, source, &items, Some(view.data_version)).await {
        tracing::warn!("could not store an inventory snapshot of {player}: {e:#}");
        return None;
    }
    Some(items)
}

pub async fn list(ctx: &Ctx, player: uuid::Uuid) -> anyhow::Result<Vec<Snapshot>> {
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        r#"SELECT uuid, user_uuid, user_name, reason, source,
                  COALESCE(item_count, json_array_length(items::json)) AS item_count,
                  data_version, created
           FROM "{TABLE}"
           WHERE server_uuid = $1 AND player_uuid = $2 ORDER BY created DESC LIMIT $3"#
    )))
    .bind(ctx.uuid())
    .bind(player)
    .bind(KEEP)
    .fetch_all(ctx.state.database.read())
    .await?;
    Ok(rows.iter().map(map_summary).collect::<Result<_, _>>()?)
}

pub async fn get(ctx: &Ctx, player: uuid::Uuid, id: uuid::Uuid) -> anyhow::Result<Option<(Snapshot, Items)>> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        r#"SELECT uuid, user_uuid, user_name, reason, source, items, item_count, data_version, created FROM "{TABLE}"
           WHERE uuid = $1 AND server_uuid = $2 AND player_uuid = $3"#
    )))
    .bind(id)
    .bind(ctx.uuid())
    .bind(player)
    .fetch_optional(ctx.state.database.read())
    .await?;
    Ok(match row {
        Some(r) => {
            let (s, text) = map_full(&r)?;
            Some((s, decode(&text)))
        }
        None => None,
    })
}

/// The snapshot's items as the player page shows them.
pub fn views(items: &Items, dv: i32) -> Vec<(String, ItemView)> {
    items
        .iter()
        .filter_map(|(slot, snbt)| {
            let c = crate::nbt::snbt::parse_compound(snbt).ok()?;
            let index = slot.split_once(':').and_then(|(_, i)| i.parse::<i32>().ok());
            Some((slot.clone(), item::view(&c, index, dv)))
        })
        .collect()
}

/// The operations that put the snapshot back: only slots that differ from `current` when it is
/// known, else every slot (empty ones cleared).
pub fn restore_ops(snapshot: &Items, current: Option<&Items>) -> Vec<InventoryOp> {
    all_slots()
        .filter(|slot| current.is_none_or(|c| c.get(slot) != snapshot.get(slot)))
        .map(|slot| InventoryOp::Set {
            item: snapshot.get(&slot).map(|snbt| Box::new(ItemSpec { raw: Some(snbt.clone()), ..Default::default() })),
            slot,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_cover_every_storage_once() {
        let slots: Vec<String> = all_slots().collect();
        assert_eq!(slots.len(), 36 + 5 + 27);
        let unique: std::collections::HashSet<&String> = slots.iter().collect();
        assert_eq!(unique.len(), slots.len());
        for s in &slots {
            assert!(crate::mc::player::SlotRef::parse(s).is_some(), "{s}");
        }
    }

    #[test]
    fn restore_sets_only_changed_slots() {
        let mut snap = Items::new();
        snap.insert("inv:0".into(), r#"{id:"minecraft:stone",count:1}"#.into());
        snap.insert("ender:3".into(), r#"{id:"minecraft:dirt",count:2}"#.into());
        let mut now = Items::new();
        now.insert("inv:0".into(), r#"{id:"minecraft:stone",count:1}"#.into());
        now.insert("inv:5".into(), r#"{id:"minecraft:diamond",count:64}"#.into());
        let ops = restore_ops(&snap, Some(&now));
        let touched: Vec<(String, bool)> = ops
            .iter()
            .map(|o| match o {
                InventoryOp::Set { slot, item } => (slot.clone(), item.is_some()),
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(touched, vec![("inv:5".to_string(), false), ("ender:3".to_string(), true)]);
        // without the current state every slot is written
        assert_eq!(restore_ops(&snap, None).len(), 68);
    }

    #[test]
    fn items_round_trip() {
        let mut items = Items::new();
        items.insert("offhand".into(), r#"{id:"minecraft:shield",count:1}"#.into());
        assert_eq!(decode(&encode(&items)), items);
    }
}
