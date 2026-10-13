//! Per-server settings: software / Minecraft version overrides and the CurseForge API key.

use serde::Serialize;
use sqlx::Row;

const TABLE: &str = "dev_xcrafttm_mcmanager_server_settings";
const SOURCES: &str = "dev_xcrafttm_mcmanager_content_sources";

#[derive(Clone, Debug, Default)]
pub struct ServerSettings {
    pub software: Option<String>,
    pub minecraft_version: Option<String>,
    pub curseforge_key: Option<String>,
    /// Install folder per content kind (`plugin`, `mod`, `datapack`) when not the default.
    pub folders: std::collections::BTreeMap<String, String>,
}

pub async fn get(state: &shared::State, server: uuid::Uuid) -> anyhow::Result<ServerSettings> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        r#"SELECT software, minecraft_version, curseforge_key, folders FROM "{TABLE}" WHERE server_uuid = $1"#
    )))
    .bind(server)
    .fetch_optional(state.database.read())
    .await?;
    let Some(row) = row else { return Ok(ServerSettings::default()) };
    let key: Option<Vec<u8>> = row.try_get("curseforge_key")?;
    let curseforge_key = match key {
        Some(k) if !k.is_empty() => state.database.decrypt(k).await.ok().map(|s| s.to_string()),
        _ => None,
    };
    let folders: Option<String> = row.try_get("folders")?;
    Ok(ServerSettings {
        software: row.try_get("software")?,
        minecraft_version: row.try_get("minecraft_version")?,
        curseforge_key,
        folders: folders.and_then(|f| serde_json::from_str(&f).ok()).unwrap_or_default(),
    })
}

/// A changed setting: `None` leaves a field as it is; `Some("")` clears it (folders: per kind).
#[derive(Default)]
pub struct Update<'a> {
    pub software: Option<&'a str>,
    pub minecraft_version: Option<&'a str>,
    pub curseforge_key: Option<&'a str>,
    pub folders: Option<&'a std::collections::BTreeMap<String, String>>,
}

pub async fn update(state: &shared::State, server: uuid::Uuid, change: Update<'_>) -> anyhow::Result<()> {
    let Update { software, minecraft_version, curseforge_key, folders } = change;
    let mut current = get(state, server).await?;
    if let Some(s) = software {
        current.software = Some(s.trim().to_string()).filter(|s| !s.is_empty());
    }
    if let Some(v) = minecraft_version {
        current.minecraft_version = Some(v.trim().to_string()).filter(|s| !s.is_empty());
    }
    if let Some(k) = curseforge_key {
        current.curseforge_key = Some(k.trim().to_string()).filter(|s| !s.is_empty());
    }
    if let Some(f) = folders {
        for (kind, folder) in f {
            let folder = folder.trim().trim_matches('/');
            if folder.is_empty() {
                current.folders.remove(kind);
            } else {
                current.folders.insert(kind.clone(), folder.to_string());
            }
        }
    }
    let folders_json = (!current.folders.is_empty()).then(|| serde_json::to_string(&current.folders).unwrap_or_default());
    let key = match &current.curseforge_key {
        Some(k) => Some(state.database.encrypt(k.clone().into_bytes()).await?),
        None => None,
    };
    sqlx::query(sqlx::AssertSqlSafe(format!(
        r#"INSERT INTO "{TABLE}" (server_uuid, software, minecraft_version, curseforge_key, folders, updated)
           VALUES ($1, $2, $3, $4, $5, now())
           ON CONFLICT (server_uuid) DO UPDATE SET software = $2, minecraft_version = $3, curseforge_key = $4, folders = $5, updated = now()"#
    )))
    .bind(server)
    .bind(&current.software)
    .bind(&current.minecraft_version)
    .bind(key)
    .bind(folders_json)
    .execute(state.database.write())
    .await?;
    Ok(())
}

#[derive(Serialize, Clone, Debug)]
pub struct Source {
    pub store: String,
    pub project_id: String,
    pub version_id: Option<String>,
    pub version_name: Option<String>,
}

pub async fn sources(state: &shared::State, server: uuid::Uuid, hashes: &[String]) -> anyhow::Result<std::collections::HashMap<String, Source>> {
    if hashes.is_empty() {
        return Ok(Default::default());
    }
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        r#"SELECT sha256, store, project_id, version_id, version_name FROM "{SOURCES}" WHERE server_uuid = $1 AND sha256 = ANY($2)"#
    )))
    .bind(server)
    .bind(hashes)
    .fetch_all(state.database.read())
    .await?;
    let mut out = std::collections::HashMap::new();
    for r in rows {
        let sha: String = r.try_get("sha256")?;
        out.insert(
            sha.trim().to_string(),
            Source {
                store: r.try_get("store")?,
                project_id: r.try_get("project_id")?,
                version_id: r.try_get("version_id")?,
                version_name: r.try_get("version_name")?,
            },
        );
    }
    Ok(out)
}

pub async fn remember(state: &shared::State, server: uuid::Uuid, sha256: &str, source: &Source) -> anyhow::Result<()> {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        r#"INSERT INTO "{SOURCES}" (server_uuid, sha256, store, project_id, version_id, version_name)
           VALUES ($1, $2, $3, $4, $5, $6)
           ON CONFLICT (server_uuid, sha256) DO UPDATE SET store = $3, project_id = $4, version_id = $5, version_name = $6"#
    )))
    .bind(server)
    .bind(sha256)
    .bind(&source.store)
    .bind(&source.project_id)
    .bind(&source.version_id)
    .bind(&source.version_name)
    .execute(state.database.write())
    .await?;
    Ok(())
}
