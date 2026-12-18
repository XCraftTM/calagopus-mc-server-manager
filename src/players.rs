//! Player management: merges saved data (NBT + JSON files), live data from the helper plugin and the
//! vanilla console as a fallback, and routes every change to the right place:
//!
//! | player  | plugin connected        | no plugin, server running          | server stopped |
//! |---------|-------------------------|------------------------------------|----------------|
//! | online  | plugin                  | console commands (subset)          | –              |
//! | offline | plugin (bans, ops, ...) or player file | player file / console | player file / JSON files |

use crate::{
    ctx::Ctx,
    mc::{
        fs::{self, ServerFs},
        item::{self, ItemView},
        player::{self, InventoryOp, Location, PlayerPatch, PlayerView, SlotRef},
        world::WorldLayout,
    },
    nbt::{self, Compound, CompoundExt},
    ping::{self, PingResult},
};
use base64::Engine;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::HashMap, sync::LazyLock};

#[derive(Serialize, Deserialize, Clone, Debug, Default, utoipa::ToSchema)]
pub struct BanInfo {
    pub reason: Option<String>,
    pub source: Option<String>,
    pub created: Option<String>,
    pub expires: Option<String>,
}

#[derive(Serialize, Clone, Debug, Default, utoipa::ToSchema)]
pub struct PlayerSummary {
    pub uuid: uuid::Uuid,
    pub name: Option<String>,
    pub online: bool,
    pub op_level: Option<i64>,
    pub whitelisted: bool,
    pub banned: Option<BanInfo>,
    /// Unix ms of the last save of the player file (≈ last seen for offline players).
    pub last_seen: Option<i64>,
    /// Unix ms of the last login (`usercache.json` keeps entries for a month after it), or now when online.
    pub last_played: Option<i64>,
    /// Unix ms the player file was last written.
    pub data_updated: Option<i64>,
    /// Unix ms the panel last saw the player online (through the helper), or now when online.
    pub last_online: Option<i64>,
    pub has_data: bool,
    pub gamemode: Option<String>,
    pub health: Option<f64>,
    pub max_health: Option<f64>,
    pub food: Option<i64>,
    pub xp_level: Option<i64>,
    pub dimension: Option<String>,
    pub world: Option<String>,
    pub pos: Option<[f64; 3]>,
    pub yaw: Option<f64>,
    pub ping: Option<i64>,
    /// Backend server name (Velocity).
    pub server: Option<String>,
    pub skin: Option<String>,
    /// LuckPerms rank, when enabled and the helper can read it.
    pub rank: Option<Rank>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, utoipa::ToSchema)]
pub struct Rank {
    /// Primary group (LuckPerms' highest by weight with the default settings).
    pub group: String,
    /// The prefix chat uses, with its `&`/`§` codes, hex colours or MiniMessage tags.
    pub prefix: Option<String>,
    /// The group's display name, when it has one.
    pub display: Option<String>,
}

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct PlayerList {
    pub players: Vec<PlayerSummary>,
    pub plugin: bool,
    pub plugin_error: Option<String>,
    pub ping: Option<PingResult>,
    #[schema(value_type = Option<Object>)]
    pub server: Option<Value>,
    pub online_count: i64,
    pub max_players: Option<i64>,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum OnlineState {
    Online,
    Offline,
    Unknown,
}

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct PlayerDetail {
    pub summary: PlayerSummary,
    pub data: Option<PlayerView>,
    /// `live`, `saved` or `none`
    pub source: String,
    pub saved_at: Option<i64>,
    #[schema(value_type = Option<Object>)]
    pub live: Option<Value>,
    pub online_state: OnlineState,
    /// The helper's data from when the player was last online (ping, client, locale, IP, …), while
    /// they are offline; `last_live_at` is when that was (unix ms).
    #[schema(value_type = Option<Object>)]
    pub last_live: Option<Value>,
    pub last_live_at: Option<i64>,
    /// Frozen and muted, also for offline players (the helper keeps them in its `state.json`).
    pub frozen: Option<bool>,
    pub muted: Option<bool>,
    /// Whether edits will be applied (live through the plugin, or to the saved file).
    pub editable: bool,
    /// What edits go through: `plugin`, `file`, `console` or `none`
    pub edit_channel: String,
    pub plugin: bool,
}

pub(crate) fn parse_uuid(s: &str) -> Option<uuid::Uuid> {
    uuid::Uuid::parse_str(s.trim()).ok()
}

async fn json_list(fs: &dyn ServerFs, path: &str) -> Vec<Value> {
    fs::read_json::<Vec<Value>>(fs, path).await.unwrap_or_default()
}

/// Everything known about players from files only.
struct FileState {
    names: HashMap<uuid::Uuid, String>,
    ops: HashMap<uuid::Uuid, i64>,
    whitelist: HashMap<uuid::Uuid, ()>,
    bans: HashMap<uuid::Uuid, BanInfo>,
    files: HashMap<uuid::Uuid, i64>,
    /// last login, from usercache.json's expiry (one month after it)
    logins: HashMap<uuid::Uuid, i64>,
}

/// Returned when an inventory edit's `expect` preconditions no longer match the player's slots.
#[derive(Debug)]
pub struct ConflictError(pub String);

impl std::fmt::Display for ConflictError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ConflictError {}

pub fn check_expect(view: &PlayerView, expect: &HashMap<String, String>) -> anyhow::Result<()> {
    for (slot_str, want) in expect {
        let slot = player::parse_slot(slot_str)?;
        let actual = view.slot_fp(slot).unwrap_or("");
        if actual != want {
            return Err(ConflictError(format!("slot {slot_str} changed since it was loaded")).into());
        }
    }
    Ok(())
}

async fn file_state(fs: &dyn ServerFs, info: &crate::detect::ServerInfo, include_files: bool) -> FileState {
    let layout = info.layout.as_ref();
    let mut s = FileState {
        names: HashMap::new(),
        ops: HashMap::new(),
        whitelist: HashMap::new(),
        bans: HashMap::new(),
        files: HashMap::new(),
        logins: HashMap::new(),
    };
    for e in json_list(fs, &info.list_path("usercache.json")).await {
        if let (Some(u), Some(n)) = (e["uuid"].as_str().and_then(parse_uuid), e["name"].as_str()) {
            s.names.insert(u, n.to_string());
            if let Some(login) = e["expiresOn"].as_str().and_then(login_from_expiry) {
                s.logins.insert(u, login);
            }
        }
    }
    for e in json_list(fs, &info.list_path("ops.json")).await {
        if let Some(u) = e["uuid"].as_str().and_then(parse_uuid) {
            s.ops.insert(u, e["level"].as_i64().unwrap_or(4));
            if let Some(n) = e["name"].as_str() {
                s.names.entry(u).or_insert_with(|| n.to_string());
            }
        }
    }
    for e in json_list(fs, &info.list_path("whitelist.json")).await {
        if let Some(u) = e["uuid"].as_str().and_then(parse_uuid) {
            s.whitelist.insert(u, ());
            if let Some(n) = e["name"].as_str() {
                s.names.entry(u).or_insert_with(|| n.to_string());
            }
        }
    }
    for e in json_list(fs, &info.list_path("banned-players.json")).await {
        if let Some(u) = e["uuid"].as_str().and_then(parse_uuid) {
            s.bans.insert(
                u,
                BanInfo {
                    reason: e["reason"].as_str().map(str::to_string),
                    source: e["source"].as_str().map(str::to_string),
                    created: e["created"].as_str().map(str::to_string),
                    expires: e["expires"].as_str().map(str::to_string),
                },
            );
            if let Some(n) = e["name"].as_str() {
                s.names.entry(u).or_insert_with(|| n.to_string());
            }
        }
    }
    if include_files
        && let Some(layout) = layout
        && let Ok(Some(entries)) = fs.list(&layout.player_data).await
    {
        for e in entries {
            if let Some(u) = e.name.strip_suffix(".dat").and_then(parse_uuid) {
                s.files.insert(u, e.modified);
            }
        }
    }
    s
}

/// `2026-11-12 07:50:09 +0200` (a month after the login, like the game writes it) → login time.
fn login_from_expiry(s: &str) -> Option<i64> {
    // Pumpkin writes an RFC 3339 time
    let expires = parse_ban_date(s).or_else(|| chrono::DateTime::parse_from_rfc3339(s).ok())?;
    let login = expires.checked_sub_months(chrono::Months::new(1))?;
    // the month may cross a daylight saving change (the game counts it in local time): never in the future
    Some(login.timestamp_millis().min(chrono::Utc::now().timestamp_millis()))
}

fn summary_from_live(p: &Value) -> Option<PlayerSummary> {
    let uuid = p["uuid"].as_str().and_then(parse_uuid)?;
    let pos = p["pos"].as_array().and_then(|a| {
        let v: Vec<f64> = a.iter().filter_map(Value::as_f64).collect();
        (v.len() == 3).then(|| [v[0], v[1], v[2]])
    });
    Some(PlayerSummary {
        uuid,
        name: p["name"].as_str().map(str::to_string),
        online: true,
        op_level: p["op"].as_bool().and_then(|o| o.then_some(4)),
        whitelisted: p["whitelisted"].as_bool().unwrap_or(false),
        banned: None,
        last_seen: None,
        last_played: None,
        data_updated: None,
        last_online: None,
        has_data: true,
        gamemode: p["gamemode"].as_str().map(str::to_string),
        health: p["health"].as_f64(),
        max_health: p["max_health"].as_f64(),
        food: p["food"].as_i64(),
        xp_level: p["xp_level"].as_i64(),
        dimension: p["dimension"].as_str().map(str::to_string),
        world: p["world"].as_str().map(str::to_string),
        pos,
        yaw: p["yaw"].as_f64(),
        ping: p["ping"].as_i64(),
        server: p["server"].as_str().map(str::to_string),
        skin: p["skin"].as_str().filter(|s| is_texture_url(s)).map(str::to_string),
        rank: None,
    })
}

pub fn is_texture_url(url: &str) -> bool {
    let rest = url
        .strip_prefix("http://textures.minecraft.net/texture/")
        .or_else(|| url.strip_prefix("https://textures.minecraft.net/texture/"));
    rest.is_some_and(|h| !h.is_empty() && h.len() <= 128 && h.chars().all(|c| c.is_ascii_hexdigit()))
}

pub async fn list(ctx: &Ctx) -> anyhow::Result<PlayerList> {
    let info = ctx.info(false).await?;
    let layout = info.layout.clone();
    let files = file_state(&ctx.fs, &info, true).await;

    let mut plugin_error = info.plugin_error.clone();
    let mut server_info = None;
    let live = match ctx.bridge("players", json!({})).await {
        Ok(v) => {
            server_info = v.get("server").cloned();
            Some(v["players"].as_array().cloned().unwrap_or_default())
        }
        Err(e) => {
            plugin_error = Some(e.to_string());
            None
        }
    };
    let ping = if live.is_none() {
        match ctx.port() {
            Some(port) => ping::ping(&ctx.client, ctx.uuid(), port).await.ok(),
            None => None,
        }
    } else {
        None
    };

    let seen = crate::last_live::seen(&ctx.state, ctx.uuid()).await;
    let mut players: HashMap<uuid::Uuid, PlayerSummary> = HashMap::new();
    let mut known: Vec<uuid::Uuid> = files.files.keys().copied().collect();
    known.extend(files.names.keys().copied());
    known.extend(files.ops.keys().copied());
    known.extend(files.whitelist.keys().copied());
    known.extend(files.bans.keys().copied());
    for u in known {
        players.entry(u).or_insert_with(|| PlayerSummary {
            uuid: u,
            name: files.names.get(&u).cloned(),
            last_seen: files.files.get(&u).copied(),
            // the user cache also lists players who were only whitelisted (never joined)
            last_played: files.logins.get(&u).copied().filter(|_| files.files.contains_key(&u)),
            data_updated: files.files.get(&u).copied(),
            has_data: files.files.contains_key(&u),
            last_online: seen.get(&u).copied(),
            ..Default::default()
        });
    }
    if let Some(live) = &live {
        for p in live {
            if let Some(mut s) = summary_from_live(p) {
                crate::last_live::remember(&ctx.state, ctx.uuid(), s.uuid, p);
                if let (Some(l), Some(d)) = (&layout, &s.dimension) {
                    s.dimension = Some(l.canonical_dimension(d));
                }
                let entry = players.entry(s.uuid).or_default();
                let (last_seen, last_played, last_online, has_data, data_updated) =
                    (entry.last_seen, entry.last_played, entry.last_online, entry.has_data, entry.data_updated);
                *entry = PlayerSummary {
                    last_seen: s.last_seen.or(last_seen),
                    last_played: s.last_played.or(last_played),
                    last_online: s.last_online.or(last_online),
                    has_data: has_data || s.has_data,
                    data_updated,
                    ..s
                };
            }
        }
    } else if let Some(ping) = &ping {
        for (name, id) in &ping.sample {
            if let Some(u) = parse_uuid(id).filter(|u| !u.is_nil()) {
                let entry = players.entry(u).or_insert_with(|| PlayerSummary { uuid: u, ..Default::default() });
                entry.online = true;
                entry.name.get_or_insert_with(|| name.clone());
            }
        }
        // the sample lists at most 12 (or nobody with hide-online-players): ask Query / `/list`
        if !sample_complete(ping)
            && let Some(list) = crate::online::players(ctx).await
        {
            let by_name: HashMap<String, uuid::Uuid> = files.names.iter().map(|(u, n)| (n.to_lowercase(), *u)).collect();
            for (name, id) in list {
                let Some(u) = id.or_else(|| by_name.get(&name.to_lowercase()).copied()) else { continue };
                let entry = players.entry(u).or_insert_with(|| PlayerSummary { uuid: u, ..Default::default() });
                entry.online = true;
                entry.name.get_or_insert(name);
            }
        }
    }
    for p in players.values_mut() {
        if let Some(level) = files.ops.get(&p.uuid) {
            p.op_level = Some(*level);
        }
        p.whitelisted |= files.whitelist.contains_key(&p.uuid);
        if let Some(b) = files.bans.get(&p.uuid) {
            p.banned = Some(b.clone());
        }
        if p.name.is_none() {
            p.name = files.names.get(&p.uuid).cloned();
        }
    }
    let mut players: Vec<PlayerSummary> = players.into_values().filter(|p| !p.uuid.is_nil()).collect();
    players.sort_by(|a, b| {
        b.online
            .cmp(&a.online)
            .then(b.last_seen.unwrap_or(0).cmp(&a.last_seen.unwrap_or(0)))
            .then(a.name.cmp(&b.name))
    });
    if ctx.settings.luckperms && live.is_some() {
        let ranks = ranks(ctx, &players.iter().map(|p| p.uuid).collect::<Vec<_>>()).await;
        for p in players.iter_mut() {
            p.rank = ranks.get(&p.uuid).cloned();
        }
    }
    let online_count = players.iter().filter(|p| p.online).count() as i64;
    Ok(PlayerList {
        online_count: ping.as_ref().map(|p| p.online).unwrap_or(online_count),
        max_players: server_info
            .as_ref()
            .and_then(|s| s["max_players"].as_i64())
            .or(ping.as_ref().map(|p| p.max)),
        players,
        plugin: live.is_some(),
        plugin_error,
        ping,
        server: server_info,
    })
}

pub fn player_file(layout: &WorldLayout, uuid: uuid::Uuid) -> String {
    fs::join(&[&layout.player_data, &format!("{uuid}.dat")])
}

pub async fn load_saved(ctx: &Ctx, uuid: uuid::Uuid) -> anyhow::Result<Option<(Compound, nbt::Compression, i64)>> {
    load_saved_with_mtime(ctx, uuid, None).await
}

async fn load_saved_with_mtime(ctx: &Ctx, uuid: uuid::Uuid, known_mtime: Option<i64>) -> anyhow::Result<Option<(Compound, nbt::Compression, i64)>> {
    let layout = ctx.layout().await?;
    let path = player_file(&layout, uuid);
    let Some(bytes) = ctx.fs.read(&path, 8 * 1024 * 1024).await? else {
        return Ok(None);
    };
    let (compression, root) = tokio::task::spawn_blocking(move || -> anyhow::Result<(nbt::Compression, Compound)> {
        let compression = nbt::detect_compression(&bytes);
        let (_, root) = nbt::read_root_with_limit(&bytes, 8 * 1024 * 1024, 32 * 1024 * 1024)?;
        Ok((compression, root))
    })
    .await??;
    let mtime = match known_mtime {
        Some(m) => m,
        None => ctx
            .fs
            .list(&layout.player_data)
            .await
            .ok()
            .flatten()
            .and_then(|e| e.into_iter().find(|e| e.name == format!("{uuid}.dat")).map(|e| e.modified))
            .unwrap_or_default(),
    };
    Ok(Some((root, compression, mtime)))
}

async fn save_saved(ctx: &Ctx, uuid: uuid::Uuid, root: &Compound, compression: nbt::Compression) -> anyhow::Result<()> {
    let layout = ctx.layout().await?;
    let path = player_file(&layout, uuid);
    if let Some(old) = ctx.fs.read(&path, 8 * 1024 * 1024).await? {
        ctx.fs.write(&format!("{path}_old"), old).await?;
    }
    let root = root.clone();
    let comp = if compression == nbt::Compression::None { nbt::Compression::Gzip } else { compression };
    let bytes = tokio::task::spawn_blocking(move || nbt::write_root("", &root, comp)).await??;
    ctx.fs.write(&path, bytes).await
}

/// Is the player online? Uses the plugin when present, otherwise the status ping and power state.
pub async fn online_state(ctx: &Ctx, uuid: uuid::Uuid, plugin_players: Option<&[Value]>) -> OnlineState {
    if let Some(list) = plugin_players {
        return if list.iter().any(|p| p["uuid"].as_str().and_then(parse_uuid) == Some(uuid)) {
            OnlineState::Online
        } else {
            OnlineState::Offline
        };
    }
    match ctx.client.get_servers_server(ctx.uuid()).await {
        Ok(s) if matches!(s.state, wings_api::ServerState::Offline) => return OnlineState::Offline,
        Ok(s) if !matches!(s.state, wings_api::ServerState::Running) => return OnlineState::Unknown,
        _ => {}
    }
    let Some(port) = ctx.port() else { return OnlineState::Unknown };
    match ping::ping(&ctx.client, ctx.uuid(), port).await {
        Ok(p) if p.online == 0 => OnlineState::Offline,
        Ok(p) if p.sample.iter().any(|(_, id)| parse_uuid(id) == Some(uuid)) => OnlineState::Online,
        Ok(p) if sample_complete(&p) => OnlineState::Offline,
        Ok(_) => match crate::online::players(ctx).await {
            Some(list) => {
                let cache = ctx.info(false).await.map(|i| i.list_path("usercache.json")).unwrap_or_else(|_| "usercache.json".into());
                let name = json_list(&ctx.fs, &cache)
                    .await
                    .into_iter()
                    .find(|e| e["uuid"].as_str().and_then(parse_uuid) == Some(uuid))
                    .and_then(|e| e["name"].as_str().map(str::to_lowercase));
                let online = list.iter().any(|(n, id)| *id == Some(uuid) || (id.is_none() && name.as_deref() == Some(n.to_lowercase().as_str())));
                if online { OnlineState::Online } else { OnlineState::Offline }
            }
            None => OnlineState::Unknown,
        },
        _ => OnlineState::Unknown,
    }
}

/// The status sample names everyone online (servers may hide it, or send placeholders).
fn sample_complete(p: &ping::PingResult) -> bool {
    p.sample.len() as i64 >= p.online && p.sample.iter().all(|(_, id)| parse_uuid(id).is_some_and(|u| !u.is_nil()))
}

pub(crate) async fn server_running(ctx: &Ctx) -> bool {
    // Stopping also counts as active: the server writes its files once more during shutdown.
    matches!(ctx.client.get_servers_server(ctx.uuid()).await, Ok(s) if !matches!(s.state, wings_api::ServerState::Offline))
}

/// Item from the plugin: `{"nbt": "<base64 NBT>"}` (Paper) or `{"item": "id[components]", "count": n}`.
fn live_item(v: &Value, slot: Option<i32>, dv: i32) -> Option<ItemView> {
    if let Some(b64) = v["nbt"].as_str() {
        let bytes = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
        let (_, root) = nbt::read_root(&bytes).ok()?;
        let item_dv = root.get_i64("DataVersion").map(|n| n as i32).unwrap_or(dv);
        return Some(item::view(&root, slot, item_dv));
    }
    let s = v["item"].as_str()?;
    let count = v["count"].as_i64().unwrap_or(1) as i32;
    let c = item::from_command_string(s, count, dv).ok()?;
    Some(item::view(&c, slot, dv))
}

fn live_items(v: &Value, dv: i32) -> Vec<ItemView> {
    v.as_array()
        .map(|a| a.iter().filter_map(|i| live_item(i, i["slot"].as_i64().map(|s| s as i32), dv)).collect())
        .unwrap_or_default()
}

fn f(v: &Value, k: &str, d: f64) -> f64 {
    v[k].as_f64().unwrap_or(d)
}

fn loc(v: &Value) -> Option<Location> {
    if v.is_null() {
        return None;
    }
    serde_json::from_value(v.clone()).ok()
}

/// Converts the plugin's player object into the common view model.
fn live_view(v: &Value, dv: i32) -> anyhow::Result<PlayerView> {
    let uuid = v["uuid"].as_str().and_then(parse_uuid).ok_or_else(|| anyhow::anyhow!("plugin sent no uuid"))?;
    let pos = v["pos"].as_array().map(|a| {
        let p: Vec<f64> = a.iter().filter_map(Value::as_f64).collect();
        [p.first().copied().unwrap_or(0.0), p.get(1).copied().unwrap_or(0.0), p.get(2).copied().unwrap_or(0.0)]
    });
    let eq = &v["equipment"];
    let get_eq = |k: &str| if eq[k].is_null() { None } else { live_item(&eq[k], None, dv) };
    Ok(PlayerView {
        uuid,
        name: v["name"].as_str().map(str::to_string),
        data_version: dv,
        dimension: v["dimension"].as_str().unwrap_or("minecraft:overworld").to_string(),
        pos: pos.unwrap_or_default(),
        rotation: [f(v, "yaw", 0.0) as f32, f(v, "pitch", 0.0) as f32],
        health: f(v, "health", 20.0) as f32,
        max_health: f(v, "max_health", 20.0),
        absorption: f(v, "absorption", 0.0) as f32,
        food: v["food"].as_i64().unwrap_or(20) as i32,
        saturation: f(v, "saturation", 5.0) as f32,
        exhaustion: f(v, "exhaustion", 0.0) as f32,
        xp_level: v["xp_level"].as_i64().unwrap_or(0) as i32,
        xp_progress: f(v, "xp_progress", 0.0) as f32,
        xp_total: v["xp_total"].as_i64().unwrap_or(0) as i32,
        score: v["score"].as_i64().unwrap_or(0) as i32,
        gamemode: v["gamemode"].as_str().unwrap_or("survival").to_string(),
        previous_gamemode: v["previous_gamemode"].as_str().map(str::to_string),
        abilities: serde_json::from_value(v["abilities"].clone()).unwrap_or_default(),
        air: v["air"].as_i64().unwrap_or(300) as i32,
        fire: v["fire"].as_i64().unwrap_or(-20) as i32,
        on_ground: v["on_ground"].as_bool().unwrap_or(true),
        fall_flying: v["gliding"].as_bool().unwrap_or(false),
        selected_slot: v["selected_slot"].as_i64().unwrap_or(0) as i32,
        effects: serde_json::from_value(v["effects"].clone()).unwrap_or_default(),
        attributes: serde_json::from_value(v["attributes"].clone()).unwrap_or_default(),
        respawn: loc(&v["respawn"]),
        last_death: loc(&v["last_death"]),
        first_played: v["first_played"].as_i64(),
        last_played: v["last_played"].as_i64(),
        inventory: live_items(&v["inventory"], dv),
        equipment: player::Equipment {
            head: get_eq("head"),
            chest: get_eq("chest"),
            legs: get_eq("legs"),
            feet: get_eq("feet"),
            offhand: get_eq("offhand"),
            body: None,
        },
        ender_chest: live_items(&v["ender_chest"], dv),
        recipe_count: v["recipe_count"].as_u64().unwrap_or(0) as usize,
    })
}

pub async fn detail(ctx: &Ctx, uuid: uuid::Uuid) -> anyhow::Result<PlayerDetail> {
    let info = ctx.info(false).await?;
    let dv = info.data_version.unwrap_or(item::DV_NBT_TEXT);

    // live first (avoids listing the whole playerdata directory on 1 Hz online polls)
    let plugin_players = ctx.bridge("players", json!({})).await.ok().map(|v| v["players"].as_array().cloned().unwrap_or_default());
    let plugin = plugin_players.is_some();
    let state = online_state(ctx, uuid, plugin_players.as_deref()).await;
    // the helper mod has no live player view: it saves the player and the file is read instead
    let mut saved_live = false;
    let live_view_json = if state == OnlineState::Online && plugin {
        match ctx.bridge("player", json!({ "uuid": uuid })).await {
            Ok(v) => Some(v),
            Err(e) if is_unsupported(&e) => {
                ctx.bridge("player.save", json!({ "uuid": uuid })).await.map_err(anyhow::Error::from)?;
                saved_live = true;
                None
            }
            Err(e) => return Err(e.into()),
        }
    } else {
        None
    };

    let files = file_state(&ctx.fs, &info, live_view_json.is_none()).await;
    let mut summary = PlayerSummary {
        uuid,
        name: files.names.get(&uuid).cloned(),
        op_level: files.ops.get(&uuid).copied(),
        whitelisted: files.whitelist.contains_key(&uuid),
        banned: files.bans.get(&uuid).cloned(),
        last_seen: files.files.get(&uuid).copied(),
        last_played: files.logins.get(&uuid).copied().filter(|_| files.files.contains_key(&uuid)),
        data_updated: files.files.get(&uuid).copied(),
        has_data: files.files.contains_key(&uuid),
        ..Default::default()
    };

    if let Some(v) = live_view_json {
        crate::last_live::remember(&ctx.state, ctx.uuid(), uuid, &v);
        let mut view = live_view(&v, dv)?;
        if let Some(layout) = &info.layout {
            view.dimension = layout.canonical_dimension(&view.dimension);
            for loc in [view.respawn.as_mut(), view.last_death.as_mut()].into_iter().flatten() {
                loc.dimension = layout.canonical_dimension(&loc.dimension);
            }
        }
        if let Some(mut s) = summary_from_live(&v) {
            s.dimension = Some(view.dimension.clone());
            summary = PlayerSummary {
                op_level: summary.op_level.or(s.op_level),
                whitelisted: summary.whitelisted || s.whitelisted,
                banned: summary.banned.clone(),
                has_data: true,
                ..s
            };
        }
        return Ok(PlayerDetail {
            summary,
            data: Some(view),
            source: "live".into(),
            saved_at: None,
            frozen: v["frozen"].as_bool(),
            muted: v["muted"].as_bool(),
            live: Some(v),
            last_live: None,
            last_live_at: None,
            online_state: state,
            editable: true,
            edit_channel: "plugin".into(),
            plugin,
        });
    }
    summary.online = state == OnlineState::Online;

    let saved = if info.layout.is_some() {
        load_saved_with_mtime(ctx, uuid, files.files.get(&uuid).copied()).await?
    } else {
        None
    };
    let (data, saved_at) = match saved {
        Some((root, _, mtime)) => {
            let mut v = PlayerView::from_nbt(uuid, &root);
            if let Some(layout) = &info.layout {
                let world_uuid = root.get_i64("WorldUUIDMost").zip(root.get_i64("WorldUUIDLeast"));
                v.dimension = layout.player_dimension(&v.dimension, world_uuid);
            }
            if summary.name.is_none() {
                summary.name = v.name.clone();
            }
            summary.gamemode = Some(v.gamemode.clone());
            summary.health = Some(v.health as f64);
            summary.max_health = Some(v.max_health);
            summary.food = Some(v.food as i64);
            summary.xp_level = Some(v.xp_level as i64);
            summary.dimension = Some(v.dimension.clone());
            summary.pos = Some(v.pos);
            summary.yaw = Some(v.rotation[0] as f64);
            (Some(v), Some(mtime))
        }
        None => (None, None),
    };
    let (editable, channel) = match state {
        OnlineState::Offline if data.is_some() => (true, "file"),
        OnlineState::Online if saved_live => (true, "plugin"),
        OnlineState::Online => (true, "console"),
        _ => (false, "none"),
    };
    // the summary's live values (ping, …) from the mod's player list
    let live = if saved_live {
        plugin_players.as_ref().and_then(|l| l.iter().find(|p| p["uuid"].as_str().and_then(parse_uuid) == Some(uuid)).cloned())
    } else {
        None
    };
    if let Some(v) = &live {
        crate::last_live::remember(&ctx.state, ctx.uuid(), uuid, v);
    }
    let (last_live, last_live_at) = match (&live, state == OnlineState::Online) {
        (None, false) => crate::last_live::get(&ctx.state, ctx.uuid(), uuid).await.unzip(),
        _ => (None, None),
    };
    // only a logout time was stored (the player's page was opened, but the panel never saw them online)
    let last_live = last_live.filter(|v| v.as_object().is_some_and(|o| !o.is_empty()));
    summary.last_online = if summary.online { None } else { last_live_at };
    // the game's logout time (Bukkit and Paper write it), for the list, which doesn't read player files
    if !summary.online
        && let Some(logout) = data.as_ref().and_then(|d| d.last_played).filter(|&t| t <= chrono::Utc::now().timestamp_millis())
        && summary.last_online.is_none_or(|seen| logout > seen)
    {
        crate::last_live::seen_at(&ctx.state, ctx.uuid(), uuid, logout);
        summary.last_online = Some(logout);
    }
    let (frozen, muted) = match &live {
        Some(v) => (v["frozen"].as_bool(), v["muted"].as_bool()),
        None => moderation_state(ctx, uuid).await,
    };
    Ok(PlayerDetail {
        summary,
        source: if saved_live && data.is_some() {
            "live".into()
        } else if data.is_some() {
            "saved".into()
        } else {
            "none".into()
        },
        data,
        saved_at,
        live,
        last_live,
        last_live_at,
        frozen,
        muted,
        online_state: state,
        editable,
        edit_channel: channel.into(),
        plugin,
    })
}

/// What a player carries right now (inventory, armor, off hand, ender chest), for a snapshot before
/// a change: from the helper while they are online, else from the player file. The source is
/// `live` or `saved` (an online player without the helper: the file can be some minutes old).
pub async fn storage(ctx: &Ctx, uuid: uuid::Uuid) -> anyhow::Result<Option<(PlayerView, &'static str)>> {
    let plugin_players = ctx.bridge("players", json!({})).await.ok().map(|v| v["players"].as_array().cloned().unwrap_or_default());
    let state = online_state(ctx, uuid, plugin_players.as_deref()).await;
    let mut source = "saved";
    if state == OnlineState::Online && plugin_players.is_some() {
        match ctx.bridge("player", json!({ "uuid": uuid })).await {
            Ok(v) => {
                let dv = ctx.info(false).await?.data_version.unwrap_or(item::DV_NBT_TEXT);
                return Ok(Some((live_view(&v, dv)?, "live")));
            }
            // the helper mod: it saves the player, the file is read
            Err(e) if is_unsupported(&e) => {
                ctx.bridge("player.save", json!({ "uuid": uuid })).await.map_err(anyhow::Error::from)?;
                source = "live";
            }
            Err(e) => return Err(e.into()),
        }
    }
    Ok(load_saved(ctx, uuid).await?.map(|(root, _, _)| (PlayerView::from_nbt(uuid, &root), source)))
}

/// Frozen and muted from the helper's `state.json`, which it keeps for offline players too.
async fn moderation_state(ctx: &Ctx, uuid: uuid::Uuid) -> (Option<bool>, Option<bool>) {
    let Some(state) = fs::read_json::<Value>(&ctx.fs, "plugins/CalagopusMcManager/state.json").await else {
        return (None, None);
    };
    let id = uuid.to_string();
    let frozen = state["frozen"].as_array().is_some_and(|a| a.iter().any(|u| u.as_str() == Some(&id)));
    let muted = state["muted"][&id].as_i64().is_some_and(|until| until > chrono::Utc::now().timestamp_millis());
    (Some(frozen), Some(muted))
}

fn xp_for_level(level: i32) -> i32 {
    match level {
        0..=15 => 2 * level + 7,
        16..=30 => 5 * level - 38,
        _ => 9 * level - 158,
    }
}

fn mc_name(name: &str) -> anyhow::Result<&str> {
    if name.is_empty() || name.len() > 16 || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        anyhow::bail!("player has no valid name; this action needs the helper plugin");
    }
    Ok(name)
}

fn is_unsupported(e: &crate::bridge::BridgeError) -> bool {
    match e {
        crate::bridge::BridgeError::Unsupported(_) => true,
        // helpers from before the error codes
        crate::bridge::BridgeError::Remote(m) => {
            let m = m.to_lowercase();
            m.contains("unsupported") || m.contains("unknown inventory op")
        }
        _ => false,
    }
}

/// Edits an online player through their file: the plugin saves them (`saveData`), the panel changes
/// the file, and the plugin loads it back (`loadData`), for changes the plugin can't apply directly.
async fn edit_loaded(
    ctx: &Ctx,
    uuid: uuid::Uuid,
    edit: impl FnOnce(&mut Compound) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    ctx.bridge("player.save", json!({ "uuid": uuid, "force": true })).await?;
    let (mut root, compression, _) = load_saved(ctx, uuid).await?.ok_or_else(|| anyhow::anyhow!("this player has no saved data"))?;
    edit(&mut root)?;
    save_saved(ctx, uuid, &root, compression).await?;
    ctx.bridge("player.load", json!({ "uuid": uuid })).await?;
    Ok(())
}

pub struct EditResult {
    pub channel: &'static str,
}

/// Applies a patch through the best available channel.
pub async fn update(ctx: &Ctx, uuid: uuid::Uuid, name: Option<&str>, patch: &PlayerPatch) -> anyhow::Result<EditResult> {
    let plugin_players = ctx.bridge("players", json!({})).await.ok().map(|v| v["players"].as_array().cloned().unwrap_or_default());
    let state = online_state(ctx, uuid, plugin_players.as_deref()).await;
    match (state, plugin_players.is_some()) {
        (OnlineState::Online, true) => match ctx.bridge("player.update", json!({ "uuid": uuid, "patch": patch })).await {
            Ok(_) => Ok(EditResult { channel: "plugin" }),
            // things the plugin has no handler for: through the player file and loadData()
            Err(e) if is_unsupported(&e) => {
                let patch = patch.clone();
                edit_loaded(ctx, uuid, move |root| patch.apply(root))
                    .await
                    .map_err(|err| {
                        if err.downcast_ref::<crate::bridge::BridgeError>().is_some_and(is_unsupported) {
                            anyhow::anyhow!("{e}")
                        } else {
                            err
                        }
                    })?;
                Ok(EditResult { channel: "plugin" })
            }
            Err(e) => Err(e.into()),
        },
        (OnlineState::Offline, _) => {
            let (mut root, compression, _) = load_saved(ctx, uuid).await?.ok_or_else(|| anyhow::anyhow!("this player has no saved data"))?;
            let mut patch = patch.clone();
            if let Some(l) = &mut patch.location
                && l.dimension.starts_with("bukkit:")
            {
                anyhow::bail!("moving offline players into other Bukkit worlds needs the helper plugin");
            }
            if let Some(l) = &patch.location
                && let Ok(layout) = ctx.layout().await
                && layout.dimension(&l.dimension).is_none()
                && !l.dimension.starts_with("minecraft:")
            {
                anyhow::bail!("unknown dimension {}", l.dimension);
            }
            patch.apply(&mut root)?;
            save_saved(ctx, uuid, &root, compression).await?;
            Ok(EditResult { channel: "file" })
        }
        (OnlineState::Online, false) => {
            let name = mc_name(name.unwrap_or_default())?;
            let mut unsupported = Vec::new();
            let mut cmds = Vec::new();
            if let Some(g) = &patch.gamemode {
                cmds.push(format!("gamemode {g} {name}"));
            }
            if let Some(l) = patch.xp_level {
                cmds.push(format!("xp set {name} {l} levels"));
            }
            if let Some(p) = patch.xp_progress {
                let level = patch.xp_level.unwrap_or(0);
                cmds.push(format!("xp set {name} {} points", (p * xp_for_level(level) as f32).floor() as i32));
            }
            if let Some(l) = &patch.location {
                if !item::is_resource_location(&l.dimension) {
                    anyhow::bail!("moving an online player to {} needs the helper plugin", l.dimension);
                }
                let rot = l.yaw.map(|y| format!(" {y} 0")).unwrap_or_default();
                cmds.push(format!("execute in {} run tp {name} {} {} {}{rot}", l.dimension, l.x, l.y, l.z));
            }
            if let Some(effects) = &patch.effects {
                cmds.push(format!("effect clear {name}"));
                for e in effects {
                    let id = item::normalize_id(&e.id);
                    if !item::is_resource_location(&id) {
                        anyhow::bail!("invalid effect id: {}", e.id);
                    }
                    let secs = if e.duration < 0 { "infinite".to_string() } else { (e.duration / 20).max(1).to_string() };
                    cmds.push(format!("effect give {name} {id} {secs} {} {}", e.amplifier, !e.show_particles));
                }
            }
            for (field, set) in [
                ("health", patch.health.is_some()),
                ("food", patch.food.is_some()),
                ("saturation", patch.saturation.is_some()),
                ("flying", patch.flying.is_some() || patch.may_fly.is_some()),
                ("invulnerable", patch.invulnerable.is_some()),
                ("speed", patch.walk_speed.is_some() || patch.fly_speed.is_some()),
                ("fire", patch.fire.is_some()),
                ("air", patch.air.is_some()),
                ("absorption", patch.absorption.is_some()),
            ] {
                if set {
                    unsupported.push(field);
                }
            }
            if !unsupported.is_empty() {
                anyhow::bail!(
                    "changing {} of an online player needs the helper plugin (or wait until the player is offline)",
                    unsupported.join(", ")
                );
            }
            ctx.console(cmds).await?;
            Ok(EditResult { channel: "console" })
        }
        _ => anyhow::bail!("can't tell whether this player is online; install the helper plugin or stop the server to edit"),
    }
}

fn vanilla_slot(slot: SlotRef) -> String {
    match slot {
        SlotRef::Inventory(i) => format!("container.{i}"),
        SlotRef::Ender(i) => format!("enderchest.{i}"),
        SlotRef::Head => "armor.head".into(),
        SlotRef::Chest => "armor.chest".into(),
        SlotRef::Legs => "armor.legs".into(),
        SlotRef::Feet => "armor.feet".into(),
        SlotRef::Offhand => "weapon.offhand".into(),
    }
}

fn plugin_item(compound: &Compound, dv: i32) -> anyhow::Result<Value> {
    let mut with_dv = compound.clone();
    with_dv.insert("DataVersion".into(), nbt::Tag::Int(dv));
    let bytes = nbt::write_root("", &with_dv, nbt::Compression::Gzip)?;
    let count = compound.get_i64("count").or_else(|| compound.get_i64("Count")).unwrap_or(1);
    Ok(json!({
        "nbt": base64::engine::general_purpose::STANDARD.encode(bytes),
        "item": item::to_command_string(compound),
        "count": count,
    }))
}

type AsyncLock = std::sync::Arc<tokio::sync::Mutex<()>>;
type KeyedLocks<K> = LazyLock<Mutex<HashMap<K, AsyncLock>>>;

/// Serializes inventory edits for the same player on the same server.
static INVENTORY_LOCKS: KeyedLocks<(uuid::Uuid, uuid::Uuid)> = LazyLock::new(Default::default);

pub async fn inventory(
    ctx: &Ctx,
    uuid: uuid::Uuid,
    name: Option<&str>,
    ops: &[InventoryOp],
    expect: Option<&HashMap<String, String>>,
) -> anyhow::Result<EditResult> {
    if ops.len() > 128 {
        anyhow::bail!("too many operations");
    }
    let lock = {
        let mut map = INVENTORY_LOCKS.lock();
        if map.len() > 2048 {
            map.retain(|_, v| std::sync::Arc::strong_count(v) > 1);
        }
        map.entry((ctx.uuid(), uuid)).or_default().clone()
    };
    let _inv_guard = lock.lock().await;
    let info = ctx.info(false).await?;
    let dv = info.data_version.unwrap_or(item::DV_NBT_TEXT);
    let plugin_players = ctx.bridge("players", json!({})).await.ok().map(|v| v["players"].as_array().cloned().unwrap_or_default());
    let state = online_state(ctx, uuid, plugin_players.as_deref()).await;
    match (state, plugin_players.is_some()) {
        (OnlineState::Online, true) => {
            if let Some(exp) = expect
                && !exp.is_empty()
            {
                match ctx.bridge("player", json!({ "uuid": uuid })).await {
                    Ok(v) => {
                        let view = live_view(&v, dv)?;
                        check_expect(&view, exp)?;
                    }
                    Err(e) if is_unsupported(&e) => {
                        // helper mod: save the live player first so the precondition checks fresh slots
                        if ctx.bridge("player.save", json!({ "uuid": uuid, "force": true })).await.is_ok()
                            && let Some((root, _, _)) = load_saved(ctx, uuid).await?
                        {
                            let view = PlayerView::from_nbt(uuid, &root);
                            check_expect(&view, exp)?;
                        }
                    }
                    Err(_) => {}
                }
            }
            let mut out = Vec::new();
            for op in ops {
                out.push(match op {
                    InventoryOp::Set { slot, item: spec } => {
                        player::parse_slot(slot)?;
                        let item = match spec {
                            Some(spec) => match item::build(spec, dv)? {
                                Some(c) => plugin_item(&c, dv)?,
                                None => Value::Null,
                            },
                            None => Value::Null,
                        };
                        json!({ "op": "set", "slot": slot, "item": item })
                    }
                    InventoryOp::Move { from, to } => {
                        player::parse_slot(from)?;
                        player::parse_slot(to)?;
                        json!({ "op": "move", "from": from, "to": to })
                    }
                    InventoryOp::Clear { target } => json!({ "op": "clear", "target": target }),
                });
            }
            match ctx.bridge("player.inventory", json!({ "uuid": uuid, "ops": out })).await {
                Ok(_) => Ok(EditResult { channel: "plugin" }),
                Err(e) if is_unsupported(&e) => {
                    let ops = ops.to_vec();
                    let expect_owned = expect.cloned();
                    edit_loaded(ctx, uuid, move |root| {
                        if let Some(exp) = &expect_owned {
                            let view = PlayerView::from_nbt(uuid, root);
                            check_expect(&view, exp)?;
                        }
                        player::apply_inventory_ops(root, &ops)
                    })
                    .await
                    .map_err(|err| {
                        if err.downcast_ref::<crate::bridge::BridgeError>().is_some_and(is_unsupported) {
                            anyhow::anyhow!("{e}")
                        } else {
                            err
                        }
                    })?;
                    Ok(EditResult { channel: "plugin" })
                }
                Err(e) => Err(e.into()),
            }
        }
        (OnlineState::Offline, _) => {
            let (mut root, compression, _) = load_saved(ctx, uuid).await?.ok_or_else(|| anyhow::anyhow!("this player has no saved data"))?;
            if let Some(exp) = expect
                && !exp.is_empty()
            {
                let view = PlayerView::from_nbt(uuid, &root);
                check_expect(&view, exp)?;
            }
            player::apply_inventory_ops(&mut root, ops)?;
            save_saved(ctx, uuid, &root, compression).await?;
            Ok(EditResult { channel: "file" })
        }
        (OnlineState::Online, false) => {
            let name = mc_name(name.unwrap_or_default())?;
            let mut cmds = Vec::new();
            for op in ops {
                match op {
                    InventoryOp::Set { slot, item: spec } => {
                        let s = player::parse_slot(slot)?;
                        let with = match spec {
                            Some(spec) => match item::build(spec, dv)? {
                                Some(c) => {
                                    if !item::command_safe(&c) {
                                        anyhow::bail!("this item can't be given through the console; install the helper plugin");
                                    }
                                    let count = c.get_i64("count").or_else(|| c.get_i64("Count")).unwrap_or(1);
                                    format!("{} {count}", item::to_command_string(&c))
                                }
                                None => "minecraft:air".into(),
                            },
                            None => "minecraft:air".into(),
                        };
                        cmds.push(format!("item replace entity {name} {} with {with}", vanilla_slot(s)));
                    }
                    InventoryOp::Move { .. } => anyhow::bail!("moving items of an online player needs the helper plugin"),
                    InventoryOp::Clear { target } => match target.as_str() {
                        "all" => cmds.push(format!("clear {name}")),
                        "inventory" => (0..36).for_each(|i| cmds.push(format!("item replace entity {name} container.{i} with minecraft:air"))),
                        "ender" => (0..27).for_each(|i| cmds.push(format!("item replace entity {name} enderchest.{i} with minecraft:air"))),
                        "armor" => ["armor.head", "armor.chest", "armor.legs", "armor.feet", "weapon.offhand"]
                            .iter()
                            .for_each(|s| cmds.push(format!("item replace entity {name} {s} with minecraft:air"))),
                        _ => anyhow::bail!("unknown clear target"),
                    },
                }
            }
            ctx.console(cmds).await?;
            Ok(EditResult { channel: "console" })
        }
        _ => anyhow::bail!("can't tell whether this player is online; install the helper plugin or stop the server to edit"),
    }
}

#[derive(Deserialize, Serialize, Clone, Debug, utoipa::ToSchema)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum PlayerAction {
    Kick { reason: Option<String> },
    Ban { reason: Option<String>, duration_minutes: Option<u32> },
    Unban,
    BanIp { reason: Option<String> },
    Op,
    Deop,
    WhitelistAdd,
    WhitelistRemove,
    Message {
        #[schema(value_type = Object)]
        message: Value,
    },
    /// Text above the hotbar.
    ActionBar {
        #[schema(value_type = Object)]
        message: Value,
    },
    Title {
        #[schema(value_type = Object)]
        title: Value,
        #[schema(value_type = Option<Object>)]
        subtitle: Option<Value>,
        /// Ticks (the game's defaults: 10, 70, 20).
        fade_in: Option<u32>,
        stay: Option<u32>,
        fade_out: Option<u32>,
    },
    Kill,
    Heal,
    Feed,
    ClearEffects,
    Strike,
    TeleportToPlayer { target: String },
    TeleportToSpawn,
    Freeze { enabled: bool },
    Mute { enabled: bool, minutes: Option<u32> },
    SendToServer { server: String },
}

impl PlayerAction {
    pub fn name(&self) -> &'static str {
        match self {
            PlayerAction::Kick { .. } => "kick",
            PlayerAction::Ban { .. } => "ban",
            PlayerAction::Unban => "unban",
            PlayerAction::BanIp { .. } => "ban_ip",
            PlayerAction::Op => "op",
            PlayerAction::Deop => "deop",
            PlayerAction::WhitelistAdd => "whitelist_add",
            PlayerAction::WhitelistRemove => "whitelist_remove",
            PlayerAction::Message { .. } => "message",
            PlayerAction::ActionBar { .. } => "action_bar",
            PlayerAction::Title { .. } => "title",
            PlayerAction::Kill => "kill",
            PlayerAction::Heal => "heal",
            PlayerAction::Feed => "feed",
            PlayerAction::ClearEffects => "clear_effects",
            PlayerAction::Strike => "strike",
            PlayerAction::TeleportToPlayer { .. } => "teleport_to_player",
            PlayerAction::TeleportToSpawn => "teleport_to_spawn",
            PlayerAction::Freeze { .. } => "freeze",
            PlayerAction::Mute { .. } => "mute",
            PlayerAction::SendToServer { .. } => "send_to_server",
        }
    }

    /// Moderation actions (ban, op, whitelist) vs. actions on the player's state.
    pub fn is_moderation(&self) -> bool {
        matches!(
            self,
            PlayerAction::Kick { .. }
                | PlayerAction::Ban { .. }
                | PlayerAction::Unban
                | PlayerAction::BanIp { .. }
                | PlayerAction::Op
                | PlayerAction::Deop
                | PlayerAction::WhitelistAdd
                | PlayerAction::WhitelistRemove
                | PlayerAction::Freeze { .. }
                | PlayerAction::Mute { .. }
        )
    }

    pub fn validate(&self) -> Vec<String> {
        let mut e = Vec::new();
        let text_ok = |s: &Option<String>| s.as_ref().is_none_or(|s| s.len() <= 512 && !s.contains('\n'));
        match self {
            PlayerAction::Kick { reason } | PlayerAction::Ban { reason, .. } | PlayerAction::BanIp { reason } if !text_ok(reason) => {
                e.push("reason: at most 512 characters, single line".into())
            }
            PlayerAction::Message { message } | PlayerAction::ActionBar { message } | PlayerAction::Title { title: message, .. } if serde_json::to_string(message).map(|s| s.len()).unwrap_or(0) > 32 * 1024 => {
                e.push("message: too long".into())
            }
            PlayerAction::TeleportToPlayer { target } if parse_uuid(target).is_none() && mc_name(target).is_err() => {
                e.push("target: must be a player name or uuid".into())
            }
            PlayerAction::SendToServer { server } if server.is_empty() || server.len() > 64 => e.push("server: invalid".into()),
            PlayerAction::Title { fade_in, stay, fade_out, .. } if [fade_in, stay, fade_out].iter().any(|t| t.is_some_and(|t| t > 72_000)) => {
                e.push("title: times are at most an hour".into())
            }
            _ => {}
        }
        e
    }
}

const BAN_DATE: &str = "%Y-%m-%d %H:%M:%S %z";
/// Pumpkin writes the offset right behind the time, with a colon.
const BAN_DATE_PUMPKIN: &str = "%Y-%m-%d %H:%M:%S%:z";

/// A date of a ban list, as vanilla (`2026-10-15 12:00:00 +0200`) or Pumpkin
/// (`2026-10-15 12:00:00+02:00`) writes it.
pub(crate) fn parse_ban_date(s: &str) -> Option<chrono::DateTime<chrono::FixedOffset>> {
    chrono::DateTime::parse_from_str(s, BAN_DATE).or_else(|_| chrono::DateTime::parse_from_str(s, BAN_DATE_PUMPKIN)).ok()
}

/// A ban list date the way this server reads it: Pumpkin refuses the vanilla form.
pub(crate) fn ban_date<Tz: chrono::TimeZone>(at: chrono::DateTime<Tz>, pumpkin: bool) -> String
where
    Tz::Offset: std::fmt::Display,
{
    at.format(if pumpkin { BAN_DATE_PUMPKIN } else { BAN_DATE }).to_string()
}

pub(crate) fn now_ban_date(pumpkin: bool) -> String {
    ban_date(chrono::Local::now(), pumpkin)
}

/// Serializes stopped-server writes to `ops.json`, `whitelist.json`, `banned-players.json` per server.
static LIST_LOCKS: KeyedLocks<(uuid::Uuid, &'static str)> = LazyLock::new(Default::default);

async fn edit_json_list(ctx: &Ctx, file: &'static str, f: impl FnOnce(&mut Vec<Value>)) -> anyhow::Result<()> {
    let lock = {
        let mut map = LIST_LOCKS.lock();
        if map.len() > 2048 {
            map.retain(|_, v| std::sync::Arc::strong_count(v) > 1);
        }
        map.entry((ctx.uuid(), file)).or_default().clone()
    };
    let _guard = lock.lock().await;
    // only a missing/empty file starts empty; a read or parse error must abort instead of wiping the list
    let path = ctx.info(false).await?.list_path(file);
    let mut list = fs::read_json_strict::<Vec<Value>>(&ctx.fs, &path).await?.unwrap_or_default();
    f(&mut list);
    ctx.fs.write(&path, serde_json::to_vec_pretty(&list)?).await
}

/// The uuid offline-mode servers give a name (`OfflinePlayer:<name>`, version 3).
pub fn offline_uuid(name: &str) -> uuid::Uuid {
    use md5::Digest;
    let mut hash: [u8; 16] = md5::Md5::digest(format!("OfflinePlayer:{name}").as_bytes()).into();
    hash[6] = (hash[6] & 0x0f) | 0x30;
    hash[8] = (hash[8] & 0x3f) | 0x80;
    uuid::Uuid::from_bytes(hash)
}

/// Whitelists a player by name, also one who never joined: their uuid comes from Mojang (online
/// mode) or the offline-mode scheme.
pub async fn whitelist_by_name(ctx: &Ctx, name: &str) -> anyhow::Result<(uuid::Uuid, EditResult)> {
    let uuid = uuid_by_name(ctx, name).await?;
    let result = action(ctx, uuid, Some(name), &PlayerAction::WhitelistAdd).await?;
    Ok((uuid, result))
}

/// The uuid a player name has on this server: from Mojang in online mode, the offline-mode scheme
/// otherwise (also for players who never joined).
pub async fn uuid_by_name(ctx: &Ctx, name: &str) -> anyhow::Result<uuid::Uuid> {
    if name.is_empty() || name.len() > 16 || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        anyhow::bail!("player names are 1 to 16 letters, digits or underscores");
    }
    let name = mc_name(name)?;
    let info = ctx.info(false).await?;
    let online_mode = info.properties.get("online-mode").is_none_or(|v| v != "false");
    Ok(if online_mode {
        crate::media::uuid_for_name(ctx, name).await.ok_or_else(|| anyhow::anyhow!("no Minecraft account is called {name}"))?
    } else {
        offline_uuid(name)
    })
}

/// Heal, feed and clear effects also work for offline players: as a change to their saved data
/// (what the player editor does), applied when they join next.
async fn offline_patch(ctx: &Ctx, uuid: uuid::Uuid, action: &PlayerAction) -> anyhow::Result<Option<PlayerPatch>> {
    if !matches!(action, PlayerAction::Heal | PlayerAction::Feed | PlayerAction::ClearEffects) {
        return Ok(None);
    }
    let plugin_players = ctx.bridge("players", json!({})).await.ok().map(|v| v["players"].as_array().cloned().unwrap_or_default());
    if online_state(ctx, uuid, plugin_players.as_deref()).await != OnlineState::Offline {
        return Ok(None);
    }
    let mut patch = PlayerPatch::default();
    match action {
        PlayerAction::Heal => {
            let (root, _, _) = load_saved(ctx, uuid).await?.ok_or_else(|| anyhow::anyhow!("this player has no saved data"))?;
            let view = crate::mc::player::PlayerView::from_nbt(uuid, &root);
            patch.health = Some(view.max_health as f32);
            patch.fire = Some(0);
        }
        PlayerAction::Feed => {
            patch.food = Some(20);
            patch.saturation = Some(20.0);
        }
        _ => patch.effects = Some(Vec::new()),
    }
    Ok(Some(patch))
}

fn sanitize_action(action: &PlayerAction) -> anyhow::Result<PlayerAction> {
    let clean = |v: &Value| -> anyhow::Result<Value> {
        crate::chat::sanitize_component(v, 0)
            .filter(|c| c.to_string().len() <= 16 * 1024)
            .ok_or_else(|| anyhow::anyhow!("message: invalid text component"))
    };
    Ok(match action {
        PlayerAction::Message { message } => PlayerAction::Message { message: clean(message)? },
        PlayerAction::ActionBar { message } => PlayerAction::ActionBar { message: clean(message)? },
        PlayerAction::Title { title, subtitle, fade_in, stay, fade_out } => PlayerAction::Title {
            title: clean(title)?,
            subtitle: subtitle.as_ref().map(clean).transpose()?,
            fade_in: *fade_in,
            stay: *stay,
            fade_out: *fade_out,
        },
        other => other.clone(),
    })
}

pub async fn action(ctx: &Ctx, uuid: uuid::Uuid, name: Option<&str>, action: &PlayerAction) -> anyhow::Result<EditResult> {
    let action = sanitize_action(action)?;
    let action = &action;
    if let Some(patch) = offline_patch(ctx, uuid, action).await? {
        return update(ctx, uuid, name, &patch).await;
    }
    // the plugin can do everything, for online and offline players
    match ctx.bridge("player.action", json!({ "uuid": uuid, "name": name, "action": action })).await {
        Ok(_) => return Ok(EditResult { channel: "plugin" }),
        // no helper, one without this action, or a server that never got to it: the console can
        // still do it
        Err(e) if e.may_fall_back() => {}
        // also when nobody knows whether the helper ran it: a second kill or strike is no fallback
        Err(e) => anyhow::bail!("{e}"),
    }

    let running = server_running(ctx).await;
    if running {
        let name = mc_name(name.unwrap_or_default())?;
        let quote = |s: &str| s.replace(['\n', '\r'], " ");
        let cmds: Vec<String> = match action {
            PlayerAction::Kick { reason } => vec![format!("kick {name} {}", quote(reason.as_deref().unwrap_or("")))],
            PlayerAction::Ban { reason, duration_minutes: None } => vec![format!("ban {name} {}", quote(reason.as_deref().unwrap_or("")))],
            PlayerAction::Unban => vec![format!("pardon {name}")],
            PlayerAction::BanIp { reason } => vec![format!("ban-ip {name} {}", quote(reason.as_deref().unwrap_or("")))],
            PlayerAction::Op => vec![format!("op {name}")],
            PlayerAction::Deop => vec![format!("deop {name}")],
            PlayerAction::WhitelistAdd => vec![format!("whitelist add {name}")],
            PlayerAction::WhitelistRemove => vec![format!("whitelist remove {name}")],
            PlayerAction::Message { message } => vec![format!("tellraw {name} {}", serde_json::to_string(message)?)],
            PlayerAction::ActionBar { message } => vec![format!("title {name} actionbar {}", serde_json::to_string(message)?)],
            PlayerAction::Title { title, subtitle, fade_in, stay, fade_out } => {
                let mut c = Vec::new();
                if fade_in.is_some() || stay.is_some() || fade_out.is_some() {
                    c.push(format!("title {name} times {} {} {}", fade_in.unwrap_or(10), stay.unwrap_or(70), fade_out.unwrap_or(20)));
                }
                if let Some(s) = subtitle {
                    c.push(format!("title {name} subtitle {}", serde_json::to_string(s)?));
                }
                c.push(format!("title {name} title {}", serde_json::to_string(title)?));
                c
            }
            PlayerAction::Kill => vec![format!("kill {name}")],
            PlayerAction::Heal => vec![format!("effect give {name} minecraft:instant_health 1 10 true")],
            PlayerAction::Feed => vec![format!("effect give {name} minecraft:saturation 1 20 true")],
            PlayerAction::ClearEffects => vec![format!("effect clear {name}")],
            PlayerAction::Strike => vec![format!("execute at {name} run summon minecraft:lightning_bolt ~ ~ ~")],
            PlayerAction::TeleportToPlayer { target } => vec![format!("tp {name} {target}")],
            other => anyhow::bail!("{} needs the helper plugin", other.name().replace('_', " ")),
        };
        ctx.console(cmds).await?;
        return Ok(EditResult { channel: "console" });
    }

    // server stopped: edit the JSON lists directly (the server loads them on start)
    let name_value = Value::from(name.unwrap_or_default());
    match action {
        PlayerAction::Op => {
            edit_json_list(ctx, "ops.json", |l| {
                l.retain(|e| e["uuid"].as_str().and_then(parse_uuid) != Some(uuid));
                l.push(json!({ "uuid": uuid, "name": name_value, "level": 4, "bypassesPlayerLimit": false }));
            })
            .await?
        }
        PlayerAction::Deop => edit_json_list(ctx, "ops.json", |l| l.retain(|e| e["uuid"].as_str().and_then(parse_uuid) != Some(uuid))).await?,
        PlayerAction::WhitelistAdd => {
            edit_json_list(ctx, "whitelist.json", |l| {
                l.retain(|e| e["uuid"].as_str().and_then(parse_uuid) != Some(uuid));
                l.push(json!({ "uuid": uuid, "name": name_value }));
            })
            .await?
        }
        PlayerAction::WhitelistRemove => {
            edit_json_list(ctx, "whitelist.json", |l| l.retain(|e| e["uuid"].as_str().and_then(parse_uuid) != Some(uuid))).await?
        }
        PlayerAction::Ban { reason, duration_minutes } => {
            let pumpkin = ctx.info(false).await.is_ok_and(|i| i.is_pumpkin());
            let expires = match duration_minutes {
                Some(m) => ban_date(chrono::Local::now() + chrono::Duration::minutes(*m as i64), pumpkin),
                None => "forever".into(),
            };
            let reason = reason.clone().unwrap_or_else(|| "Banned by an operator.".into());
            edit_json_list(ctx, "banned-players.json", |l| {
                l.retain(|e| e["uuid"].as_str().and_then(parse_uuid) != Some(uuid));
                l.push(json!({ "uuid": uuid, "name": name_value, "created": now_ban_date(pumpkin), "source": "Panel", "expires": expires, "reason": reason }));
            })
            .await?
        }
        PlayerAction::Unban => {
            edit_json_list(ctx, "banned-players.json", |l| l.retain(|e| e["uuid"].as_str().and_then(parse_uuid) != Some(uuid))).await?
        }
        other => anyhow::bail!("{} needs a running server", other.name().replace('_', " ")),
    }
    Ok(EditResult { channel: "file" })
}

/// Raw statistics (`stats/<uuid>.json`), refreshed through the plugin for online players.
pub async fn stats(ctx: &Ctx, uuid: uuid::Uuid) -> anyhow::Result<Value> {
    let _ = ctx.bridge("player.save", json!({ "uuid": uuid })).await;
    let layout = ctx.layout().await?;
    let path = fs::join(&[&layout.stats, &format!("{uuid}.json")]);
    let stats = fs::read_json::<Value>(&ctx.fs, &path).await.unwrap_or(json!({ "stats": {} }));
    // 1.12 and older: flat "stat.walkOneCm" keys, shown as their 1.13 statistics
    Ok(match stats.as_object() {
        Some(old) if !old.contains_key("stats") && old.keys().any(|k| k.starts_with("stat.") || k.starts_with("achievement.")) => crate::mc::legacy::upgrade_stats(old),
        _ => stats,
    })
}

/// 1.8–1.11 had achievements instead of advancements, kept in the statistics file.
async fn legacy_achievements(ctx: &Ctx, uuid: uuid::Uuid) -> Option<Advancements> {
    let layout = ctx.layout().await.ok()?;
    let path = fs::join(&[&layout.stats, &format!("{uuid}.json")]);
    let old: serde_json::Map<String, Value> = fs::read_json(&ctx.fs, &path).await.unwrap_or_default();
    let done: HashMap<String, (bool, Vec<String>)> =
        crate::mc::legacy::achievements(&old).into_iter().map(|(id, done, progress)| (id, (done, progress))).collect();
    let id = |a: &str| format!("achievement:{a}");
    let definitions = crate::mc::legacy::ACHIEVEMENTS
        .iter()
        .map(|(a, title, description, icon, parent, challenge)| AdvancementDef {
            id: id(a),
            parent: parent.map(id),
            title: json!({ "text": title }),
            description: json!({ "text": description }),
            icon: Some(icon.to_string()),
            frame: if *challenge { "challenge" } else { "task" }.into(),
            hidden: false,
            requirements: 1,
            background: parent.is_none().then(|| "assets/minecraft/textures/gui/advancements/backgrounds/stone.png".to_string()),
        })
        .collect();
    let progress = crate::mc::legacy::ACHIEVEMENTS
        .iter()
        .filter_map(|(a, ..)| {
            let (done, visited) = done.get(*a)?;
            Some(AdvancementProgress {
                id: id(a),
                done: *done,
                criteria: visited.iter().map(|b| (b.clone(), String::new())).collect(),
            })
        })
        .collect();
    Some(Advancements { progress, definitions })
}

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct AdvancementProgress {
    pub id: String,
    pub done: bool,
    pub criteria: indexmap::IndexMap<String, String>,
}

/// An advancement as defined by the game's data (only those with a display, i.e. shown in the game).
#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct AdvancementDef {
    pub id: String,
    pub parent: Option<String>,
    #[schema(value_type = Object)]
    pub title: Value,
    #[schema(value_type = Object)]
    pub description: Value,
    pub icon: Option<String>,
    pub frame: String,
    pub hidden: bool,
    pub requirements: usize,
    /// Tab background texture (asset path), only set on tab roots.
    pub background: Option<String>,
}

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct Advancements {
    pub progress: Vec<AdvancementProgress>,
    pub definitions: Vec<AdvancementDef>,
}

/// `minecraft:gui/advancements/backgrounds/stone` (1.20.5+) or
/// `minecraft:textures/gui/advancements/backgrounds/stone.png` (older) → asset path.
fn background_path(id: &str) -> String {
    let (ns, path) = id.split_once(':').unwrap_or(("minecraft", id));
    if path.starts_with("textures/") {
        format!("assets/{ns}/{path}")
    } else {
        format!("assets/{ns}/textures/{path}.png")
    }
}

fn advancement_defs(stack: &crate::mc::assets::AssetStack) -> Vec<AdvancementDef> {
    let mut out = Vec::new();
    for dir in ["data/minecraft/advancement/", "data/minecraft/advancements/"] {
        for file in stack.list(dir) {
            let Some(path) = file.strip_suffix(".json") else { continue };
            if path.starts_with("recipes/") {
                continue;
            }
            let Some(json) = stack.read_json(&format!("{dir}{file}")) else { continue };
            let Some(display) = json.get("display") else { continue };
            let icon = display["icon"]["id"].as_str().or_else(|| display["icon"]["item"].as_str()).map(str::to_string);
            let requirements = json["requirements"]
                .as_array()
                .map(Vec::len)
                .or_else(|| json["criteria"].as_object().map(|c| c.len()))
                .unwrap_or(1);
            out.push(AdvancementDef {
                id: format!("minecraft:{path}"),
                parent: json["parent"].as_str().map(str::to_string),
                title: display["title"].clone(),
                description: display["description"].clone(),
                icon,
                frame: display["frame"].as_str().unwrap_or("task").to_string(),
                hidden: display["hidden"].as_bool().unwrap_or(false),
                requirements,
                background: display["background"].as_str().map(background_path),
            });
        }
        if !out.is_empty() {
            break;
        }
    }
    out
}

pub async fn advancements(ctx: &Ctx, uuid: uuid::Uuid) -> anyhow::Result<Advancements> {
    let _ = ctx.bridge("player.save", json!({ "uuid": uuid })).await;
    // before 1.12 (data version 1139) there were achievements
    if ctx.info(false).await.ok().and_then(|i| i.data_version).is_some_and(|dv| dv < 1139)
        && let Some(a) = legacy_achievements(ctx, uuid).await
    {
        return Ok(a);
    }
    let layout = ctx.layout().await?;
    let path = fs::join(&[&layout.advancements, &format!("{uuid}.json")]);
    let raw: serde_json::Map<String, Value> = fs::read_json(&ctx.fs, &path).await.unwrap_or_default();
    let progress = raw
        .into_iter()
        .filter(|(k, _)| k != "DataVersion" && !k.contains(":recipes/"))
        .map(|(id, v)| AdvancementProgress {
            id,
            done: v["done"].as_bool().unwrap_or(false),
            criteria: v["criteria"]
                .as_object()
                .map(|c| c.iter().map(|(k, d)| (k.clone(), d.as_str().unwrap_or_default().to_string())).collect())
                .unwrap_or_default(),
        })
        .collect();
    let definitions = match ctx.assets().await {
        Ok(stack) => tokio::task::spawn_blocking(move || advancement_defs(&stack)).await.unwrap_or_default(),
        Err(_) => Vec::new(),
    };
    Ok(Advancements { progress, definitions })
}

/// Join/leave/death/... history recorded by the plugin (`plugins/CalagopusMcManager/history/<uuid>.jsonl`),
/// readable even while the server is stopped.
pub async fn history(ctx: &Ctx, uuid: uuid::Uuid, limit: usize) -> anyhow::Result<Vec<Value>> {
    let path = format!("plugins/CalagopusMcManager/history/{uuid}.jsonl");
    let Some(bytes) = ctx.fs.read(&path, 16 * 1024 * 1024).await? else {
        return Ok(Vec::new());
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut out: Vec<Value> = text.lines().rev().filter_map(|l| serde_json::from_str(l).ok()).take(limit).collect();
    out.reverse();
    Ok(out)
}

/// Ranks per server: refreshed every minute, and players not asked about yet are looked up as
/// they appear. Offline players are loaded from LuckPerms' storage, so this stays cached.
struct RankCache {
    at: std::time::Instant,
    available: bool,
    asked: std::collections::HashSet<uuid::Uuid>,
    ranks: HashMap<uuid::Uuid, Rank>,
}

static RANKS: std::sync::LazyLock<parking_lot::Mutex<HashMap<uuid::Uuid, RankCache>>> = std::sync::LazyLock::new(Default::default);
const RANK_TTL: std::time::Duration = std::time::Duration::from_secs(60);
const MAX_RANK_CACHE: usize = 512;

/// Drops expired rank caches and idle per-player/per-list locks.
pub fn reap_caches() {
    RANKS.lock().retain(|_, c| c.at.elapsed() < RANK_TTL);
    INVENTORY_LOCKS.lock().retain(|_, l| std::sync::Arc::strong_count(l) > 1);
    LIST_LOCKS.lock().retain(|_, l| std::sync::Arc::strong_count(l) > 1);
}

async fn ranks(ctx: &Ctx, uuids: &[uuid::Uuid]) -> HashMap<uuid::Uuid, Rank> {
    let wanted: Vec<uuid::Uuid> = {
        let cache = RANKS.lock();
        match cache.get(&ctx.uuid()) {
            Some(c) if c.at.elapsed() < RANK_TTL => {
                if !c.available {
                    return HashMap::new();
                }
                uuids.iter().filter(|u| !c.asked.contains(u)).copied().collect()
            }
            _ => uuids.to_vec(),
        }
    };
    if wanted.is_empty() {
        return RANKS.lock().get(&ctx.uuid()).map(|c| c.ranks.clone()).unwrap_or_default();
    }
    let reply = ctx.bridge("luckperms.lookup", json!({ "uuids": wanted.iter().map(|u| u.to_string()).collect::<Vec<_>>() })).await;
    let mut cache = RANKS.lock();
    if cache.len() >= MAX_RANK_CACHE && !cache.contains_key(&ctx.uuid()) {
        cache.retain(|_, c| c.at.elapsed() < RANK_TTL);
        if cache.len() >= MAX_RANK_CACHE
            && let Some(oldest) = cache.iter().min_by_key(|(_, c)| c.at).map(|(k, _)| *k)
        {
            cache.remove(&oldest);
        }
    }
    let fresh = cache.get(&ctx.uuid()).is_some_and(|c| c.at.elapsed() < RANK_TTL);
    let entry = cache.entry(ctx.uuid()).or_insert_with(|| RankCache {
        at: std::time::Instant::now(),
        available: false,
        asked: Default::default(),
        ranks: HashMap::new(),
    });
    if !fresh {
        *entry = RankCache { at: std::time::Instant::now(), available: false, asked: Default::default(), ranks: HashMap::new() };
    }
    match reply {
        Ok(v) if v["available"].as_bool() == Some(true) => {
            entry.available = true;
            entry.asked.extend(wanted);
            if let Some(users) = v["users"].as_object() {
                for (k, u) in users {
                    if let (Ok(id), Ok(rank)) = (uuid::Uuid::parse_str(k), serde_json::from_value::<Rank>(u.clone())) {
                        entry.ranks.insert(id, rank);
                    }
                }
            }
        }
        // no LuckPerms, or a helper without the lookup: ask again after the TTL
        _ => entry.available = false,
    }
    entry.ranks.clone()
}

#[cfg(test)]
mod login_tests {
    #[test]
    fn login_time_from_usercache_expiry() {
        let ms = super::login_from_expiry("2026-11-12 07:50:09 +0200").unwrap();
        let expected = chrono::DateTime::parse_from_rfc3339("2026-10-12T07:50:09+02:00").unwrap().timestamp_millis();
        assert_eq!(ms, expected);
    }

    #[test]
    fn offline_uuids() {
        // what an offline-mode server gives "Notch"
        assert_eq!(super::offline_uuid("Notch").to_string(), "b50ad385-829d-3141-a216-7e7d7539ba7f");
    }
}
