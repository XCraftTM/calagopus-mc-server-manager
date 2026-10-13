//! Item templates: a few slots per panel user (on every server) to keep items as SNBT and copy
//! them into inventories.

use sqlx::Row;

pub const SLOTS: i16 = 6;
/// Generous for shulker boxes full of written books, small enough for a table row.
pub const MAX_SNBT: usize = 256 * 1024;
const TABLE: &str = "dev_xcrafttm_mcmanager_item_templates";

pub async fn list(state: &shared::State, user: uuid::Uuid) -> anyhow::Result<Vec<(i16, String)>> {
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(r#"SELECT slot, snbt FROM "{TABLE}" WHERE user_uuid = $1 ORDER BY slot"#)))
        .bind(user)
        .fetch_all(state.database.read())
        .await?;
    Ok(rows.iter().map(|r| Ok((r.try_get("slot")?, r.try_get("snbt")?))).collect::<Result<_, sqlx::Error>>()?)
}

/// Stores (or with `None` clears) one slot.
pub async fn set(state: &shared::State, user: uuid::Uuid, slot: i16, snbt: Option<&str>) -> anyhow::Result<()> {
    match snbt {
        Some(snbt) => {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                r#"INSERT INTO "{TABLE}" (user_uuid, slot, snbt) VALUES ($1, $2, $3)
                   ON CONFLICT (user_uuid, slot) DO UPDATE SET snbt = EXCLUDED.snbt, updated = now()"#
            )))
            .bind(user)
            .bind(slot)
            .bind(snbt)
            .execute(state.database.write())
            .await?;
        }
        None => {
            sqlx::query(sqlx::AssertSqlSafe(format!(r#"DELETE FROM "{TABLE}" WHERE user_uuid = $1 AND slot = $2"#)))
                .bind(user)
                .bind(slot)
                .execute(state.database.write())
                .await?;
        }
    }
    Ok(())
}
