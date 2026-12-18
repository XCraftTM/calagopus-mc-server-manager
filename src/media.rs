//! Skins, map tiles and game assets for the browser.

use crate::{
    ctx::Ctx,
    mc::{
        colors::{self, ColorTable},
        fs::{self, ServerFs},
        region,
    },
    players,
};
use base64::Engine;
use parking_lot::Mutex;
use serde::Serialize;
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock},
};

static COLOR_TABLES: LazyLock<Mutex<HashMap<String, Arc<ColorTable>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

async fn fetch_bytes(client: &reqwest::Client, url: &str, max: usize) -> anyhow::Result<Vec<u8>> {
    let resp = client.get(url).timeout(std::time::Duration::from_secs(8)).send().await?.error_for_status()?;
    let bytes = resp.bytes().await?;
    if bytes.len() > max {
        anyhow::bail!("response too large");
    }
    Ok(bytes.to_vec())
}

/// Skin texture URL of a profile via the Mojang session server (cached for 6 hours).
async fn profile_skin_url(ctx: &Ctx, uuid: uuid::Uuid) -> Option<String> {
    let client = ctx.state.client.clone();
    let key = format!("dev.xcrafttm.mcmanager::profile::{uuid}");
    ctx.state
        .cache
        .cached(&key, 6 * 3600, || async move {
            let url = format!("https://sessionserver.mojang.com/session/minecraft/profile/{}", uuid.simple());
            let resp = client.get(url).timeout(std::time::Duration::from_secs(6)).send().await?;
            if !resp.status().is_success() {
                return Ok::<Option<String>, anyhow::Error>(None);
            }
            let json: serde_json::Value = resp.json().await?;
            let value = json["properties"]
                .as_array()
                .and_then(|p| p.iter().find(|p| p["name"] == "textures"))
                .and_then(|p| p["value"].as_str())
                .unwrap_or_default()
                .to_string();
            let decoded = base64::engine::general_purpose::STANDARD.decode(value).unwrap_or_default();
            let textures: serde_json::Value = serde_json::from_slice(&decoded).unwrap_or_default();
            Ok(textures["textures"]["SKIN"]["url"].as_str().map(str::to_string))
        })
        .await
        .ok()
        .flatten()
        .filter(|u| players::is_texture_url(u))
}

/// Mojang uuid for a name (offline-mode servers show the skin of the matching premium account).
pub async fn uuid_for_name(ctx: &Ctx, name: &str) -> Option<uuid::Uuid> {
    if name.is_empty() || name.len() > 16 || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    let client = ctx.state.client.clone();
    let key = format!("dev.xcrafttm.mcmanager::name::{}", name.to_ascii_lowercase());
    let name = name.to_string();
    ctx.state
        .cache
        .cached(&key, 24 * 3600, || async move {
            let resp = client
                .get(format!("https://api.mojang.com/users/profiles/minecraft/{name}"))
                .timeout(std::time::Duration::from_secs(6))
                .send()
                .await?;
            if !resp.status().is_success() {
                return Ok::<Option<uuid::Uuid>, anyhow::Error>(None);
            }
            let json: serde_json::Value = resp.json().await?;
            Ok(json["id"].as_str().and_then(|s| uuid::Uuid::parse_str(s).ok()))
        })
        .await
        .ok()
        .flatten()
}

/// Skin PNG for a player: plugin-provided texture (works with skin plugins), Mojang profile, Mojang
/// profile of the same name (offline mode), or `None` (the browser falls back to Steve/Alex).
pub async fn skin(ctx: &Ctx, uuid: uuid::Uuid, name: Option<&str>, texture: Option<&str>) -> anyhow::Result<Option<Vec<u8>>> {
    let mut url = texture.filter(|t| players::is_texture_url(t)).map(str::to_string);
    if url.is_none() && ctx.settings.mojang_lookups {
        if !uuid.is_nil() {
            url = profile_skin_url(ctx, uuid).await;
        }
        if url.is_none()
            && (uuid.is_nil() || uuid.get_version_num() == 3)
            && let Some(name) = name
            && let Some(premium) = uuid_for_name(ctx, name).await
        {
            url = profile_skin_url(ctx, premium).await;
        }
    }
    let Some(url) = url else { return Ok(None) };
    let url = url.replacen("http://", "https://", 1);
    let cache = ctx.settings.cache_dir().join("skins");
    let file = cache.join(format!("{}.png", url.rsplit('/').next().unwrap_or("x")));
    if let Ok(bytes) = tokio::fs::read(&file).await {
        return Ok(Some(bytes));
    }
    let bytes = fetch_bytes(&ctx.state.client, &url, 512 * 1024).await?;
    let _ = tokio::fs::create_dir_all(&cache).await;
    let _ = tokio::fs::write(&file, &bytes).await;
    Ok(Some(bytes))
}

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct SavedPosition {
    pub uuid: uuid::Uuid,
    pub name: Option<String>,
    pub dimension: String,
    pub pos: [f64; 3],
    pub last_seen: i64,
}

type PosCache = HashMap<(uuid::Uuid, i64), SavedPosition>;
static POSITIONS: LazyLock<Mutex<PosCache>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// Last saved positions of the most recently active players (cached by file modification time).
pub async fn saved_positions(ctx: &Ctx, limit: usize) -> anyhow::Result<Vec<SavedPosition>> {
    use crate::nbt::{self, CompoundExt};
    use futures_util::StreamExt;

    let layout = ctx.layout().await?;
    let mut files: Vec<_> = ctx
        .fs
        .list(&layout.player_data)
        .await?
        .unwrap_or_default()
        .into_iter()
        .filter_map(|e| Some((e.name.strip_suffix(".dat").and_then(|n| uuid::Uuid::parse_str(n).ok())?, e.modified)))
        .collect();
    files.sort_by_key(|(_, m)| std::cmp::Reverse(*m));
    files.truncate(limit);

    let layout = &layout;
    let restricted = ctx.restricted();
    let results: Vec<Option<SavedPosition>> = futures_util::stream::iter(files)
        .map(|(uuid, modified)| async move {
            let file_path = players::player_file(layout, uuid);
            if ctx.hidden(&file_path, false) {
                return None;
            }
            if !restricted && let Some(hit) = POSITIONS.lock().get(&(uuid, modified)) {
                return Some(hit.clone());
            }
            let bytes = ctx.fs.read(&file_path, 8 * 1024 * 1024).await.ok()??;
            let layout_owned = layout.clone();
            let entry = tokio::task::spawn_blocking(move || {
                let (_, root) = nbt::read_root_with_limit(&bytes, 8 * 1024 * 1024, 32 * 1024 * 1024).ok()?;
                let pos: Vec<f64> = root.get_list("Pos")?.iter().filter_map(nbt::Tag::as_f64).collect();
                if pos.len() != 3 {
                    return None;
                }
                let dim = root.get_str("Dimension").unwrap_or("minecraft:overworld");
                let world_uuid = root.get_i64("WorldUUIDMost").zip(root.get_i64("WorldUUIDLeast"));
                Some(SavedPosition {
                    uuid,
                    name: root.get_compound("bukkit").and_then(|b| b.get_str("lastKnownName")).map(str::to_string),
                    dimension: layout_owned.player_dimension(dim, world_uuid),
                    pos: [pos[0], pos[1], pos[2]],
                    last_seen: modified,
                })
            })
            .await
            .ok()??;
            if !restricted {
                let mut cache = POSITIONS.lock();
                if cache.len() > 20_000 {
                    cache.clear();
                }
                cache.insert((uuid, modified), entry.clone());
            }
            Some(entry)
        })
        .buffer_unordered(8)
        .collect()
        .await;
    Ok(results.into_iter().flatten().collect())
}

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct RegionInfo {
    pub x: i32,
    pub z: i32,
    pub modified: i64,
    pub size: u64,
}

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct DimensionMap {
    pub id: String,
    pub regions: Vec<RegionInfo>,
}

pub async fn map_index(ctx: &Ctx) -> anyhow::Result<Vec<DimensionMap>> {
    let layout = ctx.layout().await?;
    let mut out = Vec::new();
    for d in &layout.dimensions {
        let entries = ctx.fs.list(&fs::join(&[&d.path, "region"])).await?.unwrap_or_default();
        // a world converted between Anvil and Pumpkin's format may have a region twice: the newer counts
        let mut by_pos: std::collections::HashMap<(i32, i32), RegionInfo> = std::collections::HashMap::new();
        for e in entries.iter().filter(|e| !e.directory && e.size >= 8192) {
            let Some((x, z)) = region::parse_region_name(&e.name) else { continue };
            if by_pos.get(&(x, z)).is_none_or(|r| r.modified < e.modified) {
                by_pos.insert((x, z), RegionInfo { x, z, modified: e.modified, size: e.size });
            }
        }
        let mut regions: Vec<RegionInfo> = by_pos.into_values().collect();
        regions.sort_by_key(|r| (r.x, r.z));
        out.push(DimensionMap { id: d.id.clone(), regions });
    }
    Ok(out)
}

async fn color_table(ctx: &Ctx) -> anyhow::Result<Arc<ColorTable>> {
    let stack = ctx.assets().await?;
    let key = format!(
        "{}|{}",
        stack.version,
        stack.sources.iter().map(|s| format!("{:p}", Arc::as_ptr(s))).collect::<Vec<_>>().join(",")
    );
    if let Some(t) = COLOR_TABLES.lock().get(&key) {
        return Ok(t.clone());
    }
    let table = Arc::new(tokio::task::spawn_blocking(move || colors::build(&stack)).await?);
    COLOR_TABLES.lock().insert(key, table.clone());
    Ok(table)
}

/// Bumped whenever rendering changes, so cached tiles from older versions are not reused.
const RENDER_VERSION: u32 = 3;

/// Region renders at once across all servers: rendering is CPU-heavy and a big map asks for
/// hundreds of tiles, which must not starve the panel (or a game server on the same machine).
static RENDERS: LazyLock<tokio::sync::Semaphore> = LazyLock::new(|| {
    let cpus = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2);
    tokio::sync::Semaphore::new((cpus / 2).clamp(1, 4))
});

type Listing = (std::time::Instant, Arc<Vec<fs::Entry>>);
/// Region folder listings, reused for a few seconds (every tile request needs the file's mtime).
static LISTINGS: LazyLock<Mutex<HashMap<(uuid::Uuid, String), Listing>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

async fn region_listing(ctx: &Ctx, dir: &str) -> anyhow::Result<Arc<Vec<fs::Entry>>> {
    if ctx.restricted() {
        return Ok(Arc::new(ctx.fs.list(dir).await?.unwrap_or_default()));
    }
    let key = (ctx.uuid(), dir.to_string());
    if let Some((at, entries)) = LISTINGS.lock().get(&key)
        && at.elapsed() < std::time::Duration::from_secs(10)
    {
        return Ok(entries.clone());
    }
    let entries = Arc::new(ctx.fs.list(dir).await?.unwrap_or_default());
    let mut cache = LISTINGS.lock();
    if cache.len() > 256 {
        cache.clear();
    }
    cache.insert(key, (std::time::Instant::now(), entries.clone()));
    Ok(entries)
}

fn tile_file(cache: &std::path::Path, x: i32, z: i32, modified: i64, scale: u32) -> std::path::PathBuf {
    if scale == 1 {
        cache.join(format!("{x}.{z}.{modified}.v{RENDER_VERSION}.png"))
    } else {
        cache.join(format!("{x}.{z}.{modified}.v{RENDER_VERSION}.s{scale}.png"))
    }
}

/// PNG for one region (`scale` 1, 2, 4, 8 or 16: 512/scale pixels wide); cached on disk until the
/// region file changes. `modified` is the region's mtime as the map index reported it: when a
/// render for it is cached, Wings isn't asked at all.
pub async fn map_tile(ctx: &Ctx, dimension: &str, x: i32, z: i32, modified: Option<i64>, scale: u32) -> anyhow::Result<Option<Vec<u8>>> {
    if !ctx.settings.maps {
        anyhow::bail!("maps are disabled by the administrator");
    }
    if !matches!(scale, 1 | 2 | 4 | 8 | 16) {
        anyhow::bail!("scale must be 1, 2, 4, 8 or 16");
    }
    let dim_key = dimension.replace([':', '/'], "_");
    let cache = ctx.settings.cache_dir().join("maps").join(ctx.uuid().to_string()).join(&dim_key);
    if !ctx.restricted()
        && let Some(m) = modified
        && let Ok(bytes) = tokio::fs::read(tile_file(&cache, x, z, m, scale)).await
    {
        return Ok(Some(bytes));
    }

    let layout = ctx.layout().await?;
    let dim = layout.dimension(dimension).ok_or_else(|| anyhow::anyhow!("unknown dimension"))?;
    let dir = fs::join(&[&dim.path, "region"]);
    let names = region::region_names(x, z);
    if names.iter().any(|name| ctx.hidden(&fs::join(&[&dir, name]), false)) {
        return Ok(None);
    }
    let entries = region_listing(ctx, &dir).await?;
    let Some(entry) = entries.iter().filter(|e| names.contains(&e.name)).max_by_key(|e| e.modified) else { return Ok(None) };
    let name = entry.name.clone();
    let file = tile_file(&cache, x, z, entry.modified, scale);
    if let Ok(bytes) = tokio::fs::read(&file).await {
        return Ok(Some(bytes));
    }

    let full_file = tile_file(&cache, x, z, entry.modified, 1);
    let full = tokio::fs::read(&full_file).await.ok();
    let _permit = RENDERS.acquire().await?;
    // another request may have rendered it while this one waited
    if let Ok(bytes) = tokio::fs::read(&file).await {
        return Ok(Some(bytes));
    }
    let full = match full {
        Some(bytes) => bytes,
        None => match tokio::fs::read(&full_file).await {
            Ok(bytes) => bytes,
            Err(_) => {
                let max = ctx.settings.max_region_mb as u64 * 1024 * 1024;
                let Some(data) = ctx.fs.read(&fs::join(&[&dir, &name]), max).await? else { return Ok(None) };
                let colors = color_table(ctx).await?;
                let mode = region::mode_for(dimension);
                let png = tokio::task::spawn_blocking(move || {
                    let (pixels, _) = region::render(&data, mode, &colors);
                    region::encode_png(&pixels, region::TILE, region::TILE)
                })
                .await??;
                let _ = tokio::fs::create_dir_all(&cache).await;
                // drop older renders of this region
                if let Ok(mut rd) = tokio::fs::read_dir(&cache).await {
                    let prefix = format!("{x}.{z}.");
                    let current = format!("{x}.{z}.{}.", entry.modified);
                    while let Ok(Some(e)) = rd.next_entry().await {
                        let n = e.file_name().to_string_lossy().into_owned();
                        if n.starts_with(&prefix) && !n.starts_with(&current) {
                            let _ = tokio::fs::remove_file(e.path()).await;
                        }
                    }
                }
                let _ = tokio::fs::write(&full_file, &png).await;
                png
            }
        },
    };
    if scale == 1 {
        return Ok(Some(full));
    }
    let small = tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<u8>> {
        let img = image::load_from_memory_with_format(&full, image::ImageFormat::Png)?.to_rgba8();
        let (w, h) = img.dimensions();
        let (pixels, sw, sh) = region::downscale(img.as_raw(), w, h, scale);
        region::encode_png(&pixels, sw, sh)
    })
    .await??;
    let _ = tokio::fs::create_dir_all(&cache).await;
    let _ = tokio::fs::write(&file, &small).await;
    Ok(Some(small))
}

/// Where a player can stand at block x/z: the plugin asks the live world, otherwise the region file.
pub async fn standing_y(ctx: &Ctx, dimension: &str, x: i32, z: i32) -> anyhow::Result<Option<i32>> {
    if ctx.restricted() {
        let layout = ctx.layout().await?;
        let dim = layout.dimension(dimension).ok_or_else(|| anyhow::anyhow!("unknown dimension"))?;
        if region::region_names(x >> 9, z >> 9).iter().any(|name| ctx.hidden(&fs::join(&[&dim.path, "region", name]), false)) {
            return Ok(None);
        }
    }
    // the helper answers without a height where the chunk isn't loaded (it won't load one for this)
    if let Ok(v) = ctx.bridge("world.surface", serde_json::json!({ "dimension": dimension, "x": x, "z": z })).await
        && let Some(y) = v["y"].as_i64()
    {
        return Ok(Some(y as i32));
    }
    let layout = ctx.layout().await?;
    let dim = layout.dimension(dimension).ok_or_else(|| anyhow::anyhow!("unknown dimension"))?;
    let max = ctx.settings.max_region_mb as u64 * 1024 * 1024;
    let mut data = None;
    for name in region::region_names(x >> 9, z >> 9) {
        data = ctx.fs.read(&fs::join(&[&dim.path, "region", &name]), max).await?;
        if data.is_some() {
            break;
        }
    }
    let Some(data) = data else { return Ok(None) };
    let mode = region::mode_for(dimension);
    let _permit = RENDERS.acquire().await?;
    Ok(tokio::task::spawn_blocking(move || region::standing_y(&data, x, z, mode)).await?)
}

#[derive(Serialize, Clone, Debug, Default, utoipa::ToSchema)]
pub struct PregenStatus {
    /// A fresh world (nobody joined yet) on a running server with the plugin.
    pub eligible: bool,
    pub running: bool,
    pub done: i64,
    pub total: i64,
    pub radius: i64,
    pub error: Option<String>,
}

/// Fresh worlds have almost nothing on disk until someone joins; the plugin can generate the area
/// around spawn (as far as the view distance) so the map shows it.
pub async fn pregen_status(ctx: &Ctx) -> anyhow::Result<PregenStatus> {
    let Ok(status) = ctx.bridge("world.pregenerate.status", serde_json::json!({})).await else {
        return Ok(PregenStatus::default());
    };
    let info = ctx.info(false).await?;
    let radius = info.properties.get("view-distance").and_then(|v| v.parse::<i64>().ok()).unwrap_or(10).clamp(2, 32);
    let layout = ctx.layout().await?;
    let nobody_joined = ctx
        .fs
        .list(&layout.player_data)
        .await?
        .map(|entries| !entries.iter().any(|e| e.name.ends_with(".dat")))
        .unwrap_or(true);
    let total = status["total"].as_i64().unwrap_or(0);
    let running = status["running"].as_bool().unwrap_or(false);
    Ok(PregenStatus {
        // once per server start: after a run the plugin reports its total
        eligible: nobody_joined && (total == 0 || running),
        running,
        done: status["done"].as_i64().unwrap_or(0),
        total,
        radius,
        error: status["error"].as_str().map(str::to_string),
    })
}

pub async fn pregen_start(ctx: &Ctx) -> anyhow::Result<PregenStatus> {
    let status = pregen_status(ctx).await?;
    if !status.eligible || status.running {
        return Ok(status);
    }
    ctx.bridge("world.pregenerate", serde_json::json!({ "dimension": "minecraft:overworld", "radius": status.radius })).await?;
    pregen_status(ctx).await
}
