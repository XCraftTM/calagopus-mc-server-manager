//! Texture packs for the browser: each user's own packs and panel-wide defaults chosen by admins,
//! layered between the server's resource pack and the vanilla assets.
//!
//! Pack files are stored content-addressed in the database (in chunks), because the cache
//! directory may be temporary, and unpacked to `<cache>/texture-packs/<sha256>.zip` on first use.
//! Uploads arrive in chunks so that proxies with small body limits don't get in the way.

use crate::{
    mc::assets::{AssetManager, ZipSource},
    settings::ExtensionSettingsData,
};
use parking_lot::Mutex;
use serde::Serialize;
use sha2::Digest;
use sqlx::Row;
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, LazyLock},
    time::{Duration, Instant},
};

const PACKS: &str = "dev_xcrafttm_mcmanager_texture_packs";
const CHUNKS: &str = "dev_xcrafttm_mcmanager_texture_pack_chunks";
const PREFS: &str = "dev_xcrafttm_mcmanager_texture_pack_prefs";

/// Size of the stored chunks.
const BLOB_CHUNK: usize = 8 * 1024 * 1024;
/// Largest upload chunk the API accepts (the frontend starts lower and adapts to proxy limits).
pub const UPLOAD_CHUNK_MAX: usize = 8 * 1024 * 1024;
const UPLOAD_TTL: Duration = Duration::from_secs(3600);

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct TexturePack {
    pub uuid: uuid::Uuid,
    pub name: String,
    pub description: String,
    pub size: i64,
    pub has_icon: bool,
    pub enabled: bool,
    pub position: i32,
    pub created: chrono::NaiveDateTime,
}

#[derive(Serialize, Clone, Debug, Default, utoipa::ToSchema)]
pub struct Preferences {
    pub use_defaults: bool,
    pub disabled_defaults: Vec<uuid::Uuid>,
}

/// Whose packs: a user's, or the panel defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    User(uuid::Uuid),
    Defaults,
}

impl Owner {
    fn user(self) -> Option<uuid::Uuid> {
        match self {
            Owner::User(u) => Some(u),
            Owner::Defaults => None,
        }
    }
}

fn map(row: &sqlx::postgres::PgRow) -> Result<TexturePack, sqlx::Error> {
    Ok(TexturePack {
        uuid: row.try_get("uuid")?,
        name: row.try_get("name")?,
        description: row.try_get("description")?,
        size: row.try_get("size")?,
        has_icon: row.try_get("has_icon")?,
        enabled: row.try_get("enabled")?,
        position: row.try_get("position")?,
        created: row.try_get("created")?,
    })
}

const COLUMNS: &str = "uuid, name, description, size, has_icon, enabled, position, created";

/// Packs of an owner, top first.
pub async fn list(state: &shared::State, owner: Owner) -> anyhow::Result<Vec<TexturePack>> {
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        r#"SELECT {COLUMNS} FROM "{PACKS}" WHERE user_uuid IS NOT DISTINCT FROM $1 ORDER BY position, created"#
    )))
    .bind(owner.user())
    .fetch_all(state.database.read())
    .await?;
    Ok(rows.iter().map(map).collect::<Result<_, _>>()?)
}

/// A pack's zip hash, if it belongs to `owner` (or is a default and `owner` may read defaults).
async fn sha_of(state: &shared::State, pack: uuid::Uuid, owners: &[Owner]) -> anyhow::Result<Option<(String, bool)>> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(r#"SELECT sha256, user_uuid, has_icon FROM "{PACKS}" WHERE uuid = $1"#)))
        .bind(pack)
        .fetch_optional(state.database.read())
        .await?;
    let Some(row) = row else { return Ok(None) };
    let user: Option<uuid::Uuid> = row.try_get("user_uuid")?;
    let owner = user.map_or(Owner::Defaults, Owner::User);
    if !owners.contains(&owner) {
        return Ok(None);
    }
    Ok(Some((row.try_get::<String, _>("sha256")?.trim().to_string(), row.try_get("has_icon")?)))
}

pub async fn preferences(state: &shared::State, user: uuid::Uuid) -> anyhow::Result<Preferences> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(r#"SELECT use_defaults, disabled_defaults FROM "{PREFS}" WHERE user_uuid = $1"#)))
        .bind(user)
        .fetch_optional(state.database.read())
        .await?;
    Ok(match row {
        Some(r) => Preferences { use_defaults: r.try_get("use_defaults")?, disabled_defaults: r.try_get("disabled_defaults")? },
        None => Preferences { use_defaults: true, disabled_defaults: Vec::new() },
    })
}

pub async fn set_preferences(state: &shared::State, user: uuid::Uuid, prefs: &Preferences) -> anyhow::Result<()> {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        r#"INSERT INTO "{PREFS}" (user_uuid, use_defaults, disabled_defaults) VALUES ($1, $2, $3)
           ON CONFLICT (user_uuid) DO UPDATE SET use_defaults = $2, disabled_defaults = $3"#
    )))
    .bind(user)
    .bind(prefs.use_defaults)
    .bind(&prefs.disabled_defaults)
    .execute(state.database.write())
    .await?;
    invalidate(Some(user));
    Ok(())
}

pub async fn update(
    state: &shared::State,
    owner: Owner,
    pack: uuid::Uuid,
    name: Option<&str>,
    enabled: Option<bool>,
) -> anyhow::Result<TexturePack> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        r#"UPDATE "{PACKS}" SET name = COALESCE($3, name), enabled = COALESCE($4, enabled)
           WHERE uuid = $1 AND user_uuid IS NOT DISTINCT FROM $2 RETURNING {COLUMNS}"#
    )))
    .bind(pack)
    .bind(owner.user())
    .bind(name)
    .bind(enabled)
    .fetch_optional(state.database.write())
    .await?
    .ok_or_else(|| anyhow::anyhow!("texture pack not found"))?;
    invalidate(owner.user());
    Ok(map(&row)?)
}

/// New order (top first); packs missing from `order` keep their place below the listed ones.
pub async fn reorder(state: &shared::State, owner: Owner, order: &[uuid::Uuid]) -> anyhow::Result<()> {
    let mut tx = state.database.write().begin().await?;
    for (i, pack) in order.iter().enumerate() {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            r#"UPDATE "{PACKS}" SET position = $3 WHERE uuid = $1 AND user_uuid IS NOT DISTINCT FROM $2"#
        )))
        .bind(pack)
        .bind(owner.user())
        .bind(i as i32)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    invalidate(owner.user());
    Ok(())
}

pub async fn delete(state: &shared::State, settings: &ExtensionSettingsData, owner: Owner, pack: uuid::Uuid) -> anyhow::Result<()> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        r#"DELETE FROM "{PACKS}" WHERE uuid = $1 AND user_uuid IS NOT DISTINCT FROM $2 RETURNING sha256"#
    )))
    .bind(pack)
    .bind(owner.user())
    .fetch_optional(state.database.write())
    .await?
    .ok_or_else(|| anyhow::anyhow!("texture pack not found"))?;
    let sha: String = row.try_get::<String, _>("sha256")?.trim().to_string();
    invalidate(owner.user());
    collect_garbage(state, settings, Some(&sha)).await
}

/// Deletes every user's own packs (the panel defaults stay). Used when an admin turns user packs
/// off. Returns how many were removed.
pub async fn purge_user_packs(state: &shared::State, settings: &ExtensionSettingsData) -> anyhow::Result<u64> {
    let result = sqlx::query(sqlx::AssertSqlSafe(format!(r#"DELETE FROM "{PACKS}" WHERE user_uuid IS NOT NULL"#)))
        .execute(state.database.write())
        .await?;
    invalidate(None);
    collect_garbage(state, settings, None).await?;
    Ok(result.rows_affected())
}

/// Removes stored files no pack refers to any more (`only`: just this one).
pub async fn collect_garbage(state: &shared::State, settings: &ExtensionSettingsData, only: Option<&str>) -> anyhow::Result<()> {
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        r#"DELETE FROM "{CHUNKS}" c WHERE ($1::text IS NULL OR c.sha256 = $1)
           AND NOT EXISTS (SELECT 1 FROM "{PACKS}" p WHERE p.sha256 = c.sha256) RETURNING c.sha256"#
    )))
    .bind(only)
    .fetch_all(state.database.write())
    .await?;
    let removed: std::collections::HashSet<String> =
        rows.iter().filter_map(|r| r.try_get::<String, _>("sha256").ok()).map(|s| s.trim().to_string()).collect();
    let manager = AssetManager::global(&settings.cache_dir(), &state.client, &state.env);
    for sha in removed {
        manager.forget_pack(&format!("tp:{sha}"));
        let _ = tokio::fs::remove_file(pack_path(settings, &sha)).await;
    }
    Ok(())
}

fn pack_path(settings: &ExtensionSettingsData, sha: &str) -> PathBuf {
    settings.cache_dir().join("texture-packs").join(format!("{sha}.zip"))
}

/// The opened zip for a stored pack, restoring the local copy from the database when needed.
async fn source(state: &shared::State, settings: &ExtensionSettingsData, sha: &str) -> anyhow::Result<Arc<ZipSource>> {
    let key = format!("tp:{sha}");
    let manager = AssetManager::global(&settings.cache_dir(), &state.client, &state.env);
    if let Some(s) = manager.cached_pack(&key) {
        return Ok(s);
    }
    static RESTORING: LazyLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> = LazyLock::new(Default::default);
    let lock = RESTORING.lock().entry(sha.to_string()).or_default().clone();
    let _guard = lock.lock().await;
    if let Some(s) = manager.cached_pack(&key) {
        return Ok(s);
    }
    let path = pack_path(settings, sha);
    if tokio::fs::metadata(&path).await.is_err() {
        use tokio::io::AsyncWriteExt;
        tokio::fs::create_dir_all(path.parent().unwrap()).await?;
        let tmp = path.with_extension(format!("restore-{}", rand::random::<u32>()));
        let mut file = tokio::fs::File::create(&tmp).await?;
        let count: i64 = sqlx::query(sqlx::AssertSqlSafe(format!(r#"SELECT COUNT(*) AS n FROM "{CHUNKS}" WHERE sha256 = $1"#)))
            .bind(sha)
            .fetch_one(state.database.read())
            .await?
            .try_get("n")?;
        if count == 0 {
            drop(file);
            let _ = tokio::fs::remove_file(&tmp).await;
            anyhow::bail!("texture pack file is missing");
        }
        for idx in 0..count {
            let row = sqlx::query(sqlx::AssertSqlSafe(format!(r#"SELECT data FROM "{CHUNKS}" WHERE sha256 = $1 AND idx = $2"#)))
                .bind(sha)
                .bind(idx as i32)
                .fetch_one(state.database.read())
                .await?;
            let data: Vec<u8> = row.try_get("data")?;
            file.write_all(&data).await?;
        }
        file.flush().await?;
        drop(file);
        tokio::fs::rename(&tmp, &path).await?;
    }
    let p = path.clone();
    let src = Arc::new(tokio::task::spawn_blocking(move || ZipSource::open(&p)).await??);
    manager.cache_pack(&key, src.clone());
    Ok(src)
}

// ---------------------------------------------------------------------------------------------
// the layers a user sees

#[derive(Clone, Debug, Default)]
pub struct Layers {
    /// Pack hashes, top first.
    pub shas: Vec<String>,
    /// Changes whenever the effective packs change (cache-busting for asset URLs).
    pub version: String,
}

static LAYERS: LazyLock<Mutex<HashMap<uuid::Uuid, Layers>>> = LazyLock::new(Default::default);

/// Drops cached layers of a user (`None`: everyone, after changing the defaults or settings).
pub fn invalidate(user: Option<uuid::Uuid>) {
    match user {
        Some(u) => {
            LAYERS.lock().remove(&u);
        }
        None => LAYERS.lock().clear(),
    }
}

/// Effective packs of a user: their own enabled packs, then the enabled defaults they didn't switch off.
pub async fn layers(state: &shared::State, settings: &ExtensionSettingsData, user: uuid::Uuid) -> anyhow::Result<Layers> {
    if let Some(l) = LAYERS.lock().get(&user) {
        return Ok(l.clone());
    }
    let prefs = preferences(state, user).await?;
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        r#"SELECT uuid, user_uuid, sha256 FROM "{PACKS}" WHERE enabled AND (user_uuid = $1 OR user_uuid IS NULL)
           ORDER BY (user_uuid IS NULL), position, created"#
    )))
    .bind(user)
    .fetch_all(state.database.read())
    .await?;
    let mut shas = Vec::new();
    for r in &rows {
        let uuid: uuid::Uuid = r.try_get("uuid")?;
        let own = r.try_get::<Option<uuid::Uuid>, _>("user_uuid")?.is_some();
        let keep = if own { settings.texture_packs } else { prefs.use_defaults && !prefs.disabled_defaults.contains(&uuid) };
        if keep {
            shas.push(r.try_get::<String, _>("sha256")?.trim().to_string());
        }
    }
    let version = if shas.is_empty() { String::new() } else { hex::encode(&sha2::Sha256::digest(shas.join(","))[..6]) };
    let layers = Layers { shas, version };
    LAYERS.lock().insert(user, layers.clone());
    Ok(layers)
}

/// Opened zips for `layers` (packs that fail to load are skipped).
pub async fn sources(state: &shared::State, settings: &ExtensionSettingsData, layers: &Layers) -> Vec<Arc<ZipSource>> {
    let mut out = Vec::new();
    for sha in &layers.shas {
        match source(state, settings, sha).await {
            Ok(s) => out.push(s),
            Err(e) => tracing::warn!(sha, "could not load texture pack: {e:#}"),
        }
    }
    out
}

/// `pack.png` of a pack visible to `owners`.
pub async fn icon(state: &shared::State, settings: &ExtensionSettingsData, pack: uuid::Uuid, owners: &[Owner]) -> anyhow::Result<Option<Vec<u8>>> {
    let Some((sha, has_icon)) = sha_of(state, pack, owners).await? else { return Ok(None) };
    if !has_icon {
        return Ok(None);
    }
    let src = source(state, settings, &sha).await?;
    let path = format!("{}pack.png", src.pack_prefix());
    Ok(tokio::task::spawn_blocking(move || src.read(&path)).await?)
}

// ---------------------------------------------------------------------------------------------
// uploads

struct Upload {
    uploader: uuid::Uuid,
    owner: Owner,
    name: String,
    size: u64,
    received: u64,
    busy: bool,
    path: PathBuf,
    started: Instant,
}

static UPLOADS: LazyLock<Mutex<HashMap<uuid::Uuid, Upload>>> = LazyLock::new(Default::default);

/// Forgets uploads that were abandoned.
pub fn expire_uploads() {
    let mut uploads = UPLOADS.lock();
    let stale: Vec<uuid::Uuid> = uploads.iter().filter(|(_, u)| u.started.elapsed() > UPLOAD_TTL && !u.busy).map(|(k, _)| *k).collect();
    for id in stale {
        if let Some(u) = uploads.remove(&id) {
            let _ = std::fs::remove_file(u.path);
        }
    }
}

/// Clears `busy` (or removes the finished upload) even if the request future is cancelled.
struct BusyGuard {
    id: uuid::Uuid,
    remove: bool,
}

impl Drop for BusyGuard {
    fn drop(&mut self) {
        let mut uploads = UPLOADS.lock();
        if self.remove {
            if let Some(u) = uploads.remove(&self.id) {
                let _ = std::fs::remove_file(u.path);
            }
        } else if let Some(u) = uploads.get_mut(&self.id) {
            u.busy = false;
        }
    }
}

/// Serializes quota check + upload registration per user so parallel starts cannot exceed the cap.
static START_LOCK: LazyLock<tokio::sync::Mutex<()>> = LazyLock::new(Default::default);

pub async fn start_upload(
    state: &shared::State,
    settings: &ExtensionSettingsData,
    uploader: uuid::Uuid,
    owner: Owner,
    name: &str,
    size: u64,
) -> anyhow::Result<uuid::Uuid> {
    expire_uploads();
    let max = settings.max_texture_pack_mb as u64 * 1024 * 1024;
    if size == 0 || size > max {
        anyhow::bail!("texture packs may be at most {} MiB", settings.max_texture_pack_mb);
    }
    let _start_guard = START_LOCK.lock().await;
    if let Owner::User(_) = owner {
        if !settings.texture_packs {
            anyhow::bail!("uploading texture packs is disabled by the administrator");
        }
        let existing = list(state, owner).await?.len();
        let pending = UPLOADS.lock().values().filter(|u| u.owner == owner).count();
        if existing + pending >= settings.max_user_texture_packs as usize {
            anyhow::bail!("you can have at most {} texture packs", settings.max_user_texture_packs);
        }
    }
    let name = clean_name(name);
    let id = uuid::Uuid::new_v4();
    let dir = settings.cache_dir().join("uploads");
    tokio::fs::create_dir_all(&dir).await?;
    let path = dir.join(format!("{id}.part"));
    tokio::fs::File::create(&path).await?;
    UPLOADS.lock().insert(id, Upload { uploader, owner, name, size, received: 0, busy: false, path, started: Instant::now() });
    Ok(id)
}

fn clean_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let base = base.strip_suffix(".zip").unwrap_or(base);
    let cleaned: String = base.chars().filter(|c| !c.is_control()).take(100).collect();
    if cleaned.trim().is_empty() { "Texture pack".into() } else { cleaned.trim().to_string() }
}

/// Appends a chunk at `offset`; returns the bytes received so far.
pub async fn append(uploader: uuid::Uuid, id: uuid::Uuid, offset: u64, data: &[u8]) -> anyhow::Result<u64> {
    use tokio::io::AsyncWriteExt;
    let path = {
        let mut uploads = UPLOADS.lock();
        let u = uploads.get_mut(&id).filter(|u| u.uploader == uploader).ok_or_else(|| anyhow::anyhow!("upload not found"))?;
        if u.busy {
            anyhow::bail!("another chunk of this upload is still being written");
        }
        if offset != u.received {
            anyhow::bail!("expected offset {}", u.received);
        }
        if u.received + data.len() as u64 > u.size {
            anyhow::bail!("upload is larger than announced");
        }
        u.busy = true;
        u.path.clone()
    };
    let _guard = BusyGuard { id, remove: false };
    let mut f = tokio::fs::OpenOptions::new().append(true).open(&path).await?;
    f.write_all(data).await?;
    f.flush().await?;
    drop(f);
    let mut uploads = UPLOADS.lock();
    let u = uploads.get_mut(&id).ok_or_else(|| anyhow::anyhow!("upload not found"))?;
    u.received += data.len() as u64;
    Ok(u.received)
}

pub fn cancel(uploader: uuid::Uuid, id: uuid::Uuid) {
    let mut uploads = UPLOADS.lock();
    if uploads.get(&id).is_some_and(|u| u.uploader == uploader && !u.busy)
        && let Some(u) = uploads.remove(&id)
    {
        let _ = std::fs::remove_file(u.path);
    }
}

struct Inspected {
    sha: String,
    description: String,
    has_icon: bool,
}

/// Validates the zip (a resource pack: `pack.mcmeta` or `assets/`), hashes it and reads its metadata.
fn inspect(path: &std::path::Path) -> anyhow::Result<Inspected> {
    use std::io::Read;
    let mut hasher = sha2::Sha256::new();
    let mut f = std::fs::File::open(path)?;
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let sha = hex::encode(hasher.finalize());
    let zip = ZipSource::open(path).map_err(|_| anyhow::anyhow!("not a zip file"))?;
    let prefix = zip.pack_prefix();
    let has_assets = zip.names().iter().any(|n| n.starts_with(&format!("{prefix}assets/")));
    let meta = zip.read(&format!("{prefix}pack.mcmeta"));
    if !has_assets && meta.is_none() {
        anyhow::bail!("this zip is not a resource pack (no pack.mcmeta or assets folder)");
    }
    let description = meta
        .and_then(|m| serde_json::from_slice::<serde_json::Value>(&m).ok())
        .map(|v| plain_text(&v["pack"]["description"]))
        .unwrap_or_default();
    let description: String = strip_formatting(&description).chars().take(500).collect();
    let has_icon = zip.names().iter().any(|n| *n == format!("{prefix}pack.png"));
    Ok(Inspected { sha, description, has_icon })
}

/// A text component (string, object or array) as plain text.
fn plain_text(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Array(a) => a.iter().map(plain_text).collect(),
        serde_json::Value::Object(o) => {
            let mut s = o.get("text").and_then(|t| t.as_str()).or_else(|| o.get("translate").and_then(|t| t.as_str())).unwrap_or("").to_string();
            if let Some(extra) = o.get("extra") {
                s.push_str(&plain_text(extra));
            }
            s
        }
        _ => String::new(),
    }
}

fn strip_formatting(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            chars.next();
        } else {
            out.push(c);
        }
    }
    out
}

pub async fn finish(state: &shared::State, settings: &ExtensionSettingsData, uploader: uuid::Uuid, id: uuid::Uuid) -> anyhow::Result<TexturePack> {
    let (path, owner, name) = {
        let mut uploads = UPLOADS.lock();
        let u = uploads.get_mut(&id).filter(|u| u.uploader == uploader).ok_or_else(|| anyhow::anyhow!("upload not found"))?;
        if u.busy {
            anyhow::bail!("the upload is still being written");
        }
        if u.received != u.size {
            anyhow::bail!("upload incomplete: {} of {} bytes", u.received, u.size);
        }
        u.busy = true;
        (u.path.clone(), u.owner, u.name.clone())
    };
    let _guard = BusyGuard { id, remove: true };
    store(state, settings, &path, owner, &name).await
}

async fn store(state: &shared::State, settings: &ExtensionSettingsData, path: &std::path::Path, owner: Owner, name: &str) -> anyhow::Result<TexturePack> {
    let p = path.to_path_buf();
    let info = tokio::task::spawn_blocking(move || inspect(&p)).await??;
    let size = tokio::fs::metadata(path).await?.len() as i64;

    let mut tx = state.database.write().begin().await?;
    if let Owner::User(user) = owner {
        if !settings.texture_packs {
            anyhow::bail!("uploading texture packs is disabled by the administrator");
        }
        // serialize inserts per user inside the database so concurrent finishes cannot bypass quota
        let (hi, lo) = user.as_u64_pair();
        let lock_key = (hi ^ lo) as i64;
        sqlx::query("SELECT pg_advisory_xact_lock($1)").bind(lock_key).execute(&mut *tx).await?;
        let count: i64 = sqlx::query(sqlx::AssertSqlSafe(format!(r#"SELECT COUNT(*) AS n FROM "{PACKS}" WHERE user_uuid = $1"#)))
            .bind(user)
            .fetch_one(&mut *tx)
            .await?
            .try_get("n")?;
        if count >= settings.max_user_texture_packs as i64 {
            anyhow::bail!("you can have at most {} texture packs", settings.max_user_texture_packs);
        }
    }
    let stored: i64 = sqlx::query(sqlx::AssertSqlSafe(format!(r#"SELECT COUNT(*) AS n FROM "{CHUNKS}" WHERE sha256 = $1"#)))
        .bind(&info.sha)
        .fetch_one(&mut *tx)
        .await?
        .try_get("n")?;
    if stored == 0 {
        use tokio::io::AsyncReadExt;
        let mut f = tokio::fs::File::open(path).await?;
        let mut idx = 0i32;
        loop {
            let mut chunk = Vec::with_capacity(BLOB_CHUNK);
            (&mut f).take(BLOB_CHUNK as u64).read_to_end(&mut chunk).await?;
            if chunk.is_empty() {
                break;
            }
            sqlx::query(sqlx::AssertSqlSafe(format!(r#"INSERT INTO "{CHUNKS}" (sha256, idx, data) VALUES ($1, $2, $3)"#)))
                .bind(&info.sha)
                .bind(idx)
                .bind(&chunk)
                .execute(&mut *tx)
                .await?;
            idx += 1;
        }
    }
    // new packs go on top, like enabling a pack in the game
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        r#"INSERT INTO "{PACKS}" (uuid, user_uuid, name, description, sha256, size, has_icon, position)
           VALUES ($1, $2, $3, $4, $5, $6, $7,
                   COALESCE((SELECT MIN(position) - 1 FROM "{PACKS}" WHERE user_uuid IS NOT DISTINCT FROM $2), 0))
           RETURNING {COLUMNS}"#
    )))
    .bind(uuid::Uuid::new_v4())
    .bind(owner.user())
    .bind(name)
    .bind(&info.description)
    .bind(&info.sha)
    .bind(size)
    .bind(info.has_icon)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;

    // keep the upload as the local copy
    let dest = pack_path(settings, &info.sha);
    if tokio::fs::metadata(&dest).await.is_err() {
        tokio::fs::create_dir_all(dest.parent().unwrap()).await?;
        if tokio::fs::rename(path, &dest).await.is_err() {
            tokio::fs::copy(path, &dest).await?;
        }
    }
    invalidate(owner.user());
    Ok(map(&row)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_text() {
        assert_eq!(clean_name("C:\\packs\\Faithful 32x - 1.21.zip"), "Faithful 32x - 1.21");
        assert_eq!(clean_name("   .zip"), "Texture pack");
        let v = serde_json::json!([{ "text": "§6Faithful" }, " 32x"]);
        assert_eq!(strip_formatting(&plain_text(&v)), "Faithful 32x");
    }
}
