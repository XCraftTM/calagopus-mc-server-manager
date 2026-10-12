//! Staff notes on players (per server).

use serde::Serialize;
use sqlx::Row;

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct Note {
    pub uuid: uuid::Uuid,
    pub author_uuid: Option<uuid::Uuid>,
    pub author_name: String,
    pub content: String,
    pub created: chrono::NaiveDateTime,
}

const TABLE: &str = "dev_xcrafttm_mcmanager_player_notes";

fn map(row: &sqlx::postgres::PgRow) -> Result<Note, sqlx::Error> {
    Ok(Note {
        uuid: row.try_get("uuid")?,
        author_uuid: row.try_get("author_uuid")?,
        author_name: row.try_get("author_name")?,
        content: row.try_get("content")?,
        created: row.try_get("created")?,
    })
}

pub async fn list(state: &shared::State, server: uuid::Uuid, player: uuid::Uuid) -> anyhow::Result<Vec<Note>> {
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        r#"SELECT uuid, author_uuid, author_name, content, created FROM "{TABLE}"
           WHERE server_uuid = $1 AND player_uuid = $2 ORDER BY created DESC LIMIT 500"#
    )))
    .bind(server)
    .bind(player)
    .fetch_all(state.database.read())
    .await?;
    Ok(rows.iter().map(map).collect::<Result<_, _>>()?)
}

pub async fn add(
    state: &shared::State,
    server: uuid::Uuid,
    player: uuid::Uuid,
    author: uuid::Uuid,
    author_name: &str,
    content: &str,
) -> anyhow::Result<Note> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        r#"INSERT INTO "{TABLE}" (uuid, server_uuid, player_uuid, author_uuid, author_name, content)
           VALUES ($1, $2, $3, $4, $5, $6)
           RETURNING uuid, author_uuid, author_name, content, created"#
    )))
    .bind(uuid::Uuid::new_v4())
    .bind(server)
    .bind(player)
    .bind(author)
    .bind(author_name)
    .bind(content)
    .fetch_one(state.database.write())
    .await?;
    Ok(map(&row)?)
}

pub async fn delete(state: &shared::State, server: uuid::Uuid, player: uuid::Uuid, note: uuid::Uuid) -> anyhow::Result<()> {
    let result = sqlx::query(sqlx::AssertSqlSafe(format!(
        r#"DELETE FROM "{TABLE}" WHERE uuid = $1 AND server_uuid = $2 AND player_uuid = $3"#
    )))
    .bind(note)
    .bind(server)
    .bind(player)
    .execute(state.database.write())
    .await?;
    if result.rows_affected() == 0 {
        anyhow::bail!("note not found");
    }
    Ok(())
}
