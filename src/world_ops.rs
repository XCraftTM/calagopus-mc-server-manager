//! Creating, deleting and recreating worlds, and their seeds.
//!
//! While a Bukkit server runs, the helper plugin does it in place: everybody in the world is kicked,
//! the world is unloaded, its folder deleted and the world created again. Bukkit can't unload the
//! main world's overworld (the server's spawn, player data and scoreboards hang off it), and other
//! servers have no way to swap worlds at runtime at all, so those are recreated with a restart: the
//! panel kicks everybody, stops the server, deletes the world's files (player data can stay), puts
//! the new seed and generator into `server.properties` and starts the server again.

use crate::{
    ctx::Ctx,
    mc::{
        fs::{self, ServerFs},
        world::LayoutKind,
    },
    nbt::{self, Tag},
    worlds::{self, WorldEntry},
};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::HashMap, sync::LazyLock, time::Duration};

const MANAGED: &str = "plugins/CalagopusMcManager/worlds.json";

// ---------------------------------------------------------------- generation

/// How a world is generated.
#[derive(Deserialize, Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct Generation {
    /// `normal`, `flat`, `large_biomes` or `amplified`
    #[serde(default = "normal")]
    pub kind: String,
    /// Flat worlds: one of the game's presets (`classic_flat`, `the_void`, `redstone_ready`, …).
    pub preset: Option<String>,
    #[serde(default = "yes")]
    pub structures: bool,
}

fn normal() -> String {
    "normal".into()
}
fn yes() -> bool {
    true
}

/// The game's flat world presets ("Customize" → "Presets" in singleplayer): layers bottom-up,
/// biome, and whether features (trees, lakes, …) generate.
type Preset = (&'static str, &'static [(&'static str, u32)], &'static str, bool);
const PRESETS: &[Preset] = &[
    ("classic_flat", &[("bedrock", 1), ("dirt", 2), ("grass_block", 1)], "plains", false),
    ("tunnelers_dream", &[("bedrock", 1), ("stone", 230), ("dirt", 5), ("grass_block", 1)], "windswept_hills", false),
    ("water_world", &[("bedrock", 1), ("deepslate", 64), ("stone", 5), ("dirt", 5), ("gravel", 5), ("water", 90)], "deep_ocean", false),
    ("overworld", &[("bedrock", 1), ("stone", 59), ("dirt", 3), ("grass_block", 1)], "plains", true),
    ("snowy_kingdom", &[("bedrock", 1), ("stone", 59), ("dirt", 3), ("grass_block", 1), ("snow", 1)], "snowy_plains", false),
    ("bottomless_pit", &[("cobblestone", 2), ("dirt", 3), ("grass_block", 1)], "plains", false),
    ("desert", &[("bedrock", 1), ("stone", 3), ("sandstone", 52), ("sand", 8)], "desert", true),
    ("redstone_ready", &[("bedrock", 1), ("stone", 3), ("sandstone", 116)], "desert", false),
    ("the_void", &[("air", 1)], "the_void", true),
];

impl Generation {
    fn validate(&self) -> anyhow::Result<()> {
        if !["normal", "flat", "large_biomes", "amplified"].contains(&self.kind.as_str()) {
            anyhow::bail!("unknown world type {}", self.kind);
        }
        if self.kind == "flat" && !PRESETS.iter().any(|p| Some(p.0) == self.preset.as_deref()) {
            anyhow::bail!("unknown flat preset");
        }
        Ok(())
    }

    /// The flat generator settings (`server.properties` `generator-settings`, Bukkit's
    /// `WorldCreator.generatorSettings`) for a server of data version `dv`.
    fn flat_settings(&self, dv: i32) -> Option<String> {
        if self.kind != "flat" {
            return None;
        }
        if dv < crate::mc::legacy::DV_FLATTENING {
            return self.legacy_flat_settings(dv);
        }
        let (_, layers, biome, features) = PRESETS.iter().find(|p| Some(p.0) == self.preset.as_deref())?;
        let layers: Vec<Value> = layers.iter().map(|(b, h)| json!({ "block": format!("minecraft:{b}"), "height": h })).collect();
        Some(json!({ "layers": layers, "biome": format!("minecraft:{biome}"), "features": features, "lakes": false }).to_string())
    }

    /// 1.8–1.12: the preset string ("version;layers;biome id;features"), with the presets as those
    /// versions defined them (their block names and heights, numeric biomes).
    fn legacy_flat_settings(&self, dv: i32) -> Option<String> {
        let (layers, biome, features) = match self.preset.as_deref()? {
            "classic_flat" => ("minecraft:bedrock,2*minecraft:dirt,minecraft:grass", 1, "village"),
            "tunnelers_dream" => ("minecraft:bedrock,230*minecraft:stone,5*minecraft:dirt,minecraft:grass", 3, "biome_1,dungeon,decoration,stronghold,mineshaft"),
            "water_world" => ("minecraft:bedrock,5*minecraft:stone,5*minecraft:dirt,5*minecraft:sand,90*minecraft:water", 24, "biome_1,oceanmonument"),
            "overworld" => (
                "minecraft:bedrock,59*minecraft:stone,3*minecraft:dirt,minecraft:grass",
                1,
                "village,biome_1,decoration,stronghold,mineshaft,dungeon,lake,lava_lake",
            ),
            "snowy_kingdom" => ("minecraft:bedrock,59*minecraft:stone,3*minecraft:dirt,minecraft:grass,minecraft:snow_layer", 12, "village,biome_1"),
            "bottomless_pit" => ("2*minecraft:cobblestone,3*minecraft:dirt,minecraft:grass", 1, "village,biome_1"),
            "desert" => ("minecraft:bedrock,3*minecraft:stone,52*minecraft:sandstone,8*minecraft:sand", 2, "village,biome_1,decoration,stronghold,mineshaft,dungeon"),
            "redstone_ready" => ("minecraft:bedrock,3*minecraft:stone,52*minecraft:sandstone", 2, ""),
            // the void biome came with 1.9
            "the_void" => ("minecraft:air", if dv >= 169 { 127 } else { 1 }, "decoration"),
            _ => return None,
        };
        let structures = ["village", "biome_1", "stronghold", "mineshaft", "oceanmonument", "dungeon"];
        let features: Vec<&str> = features.split(',').filter(|f| !f.is_empty() && (self.structures || !structures.contains(f))).collect();
        Some(format!("3;{layers};{biome};{}", features.join(",")))
    }

    /// `server.properties` `level-type`: preset ids since 1.19, the old world type names before.
    fn level_type(&self, dv: i32) -> String {
        if dv >= 3105 {
            return format!("minecraft:{}", self.kind);
        }
        match self.kind.as_str() {
            "flat" => "flat",
            "large_biomes" => "largeBiomes",
            "amplified" => "amplified",
            _ => "default",
        }
        .into()
    }
}

/// A seed as the game reads one: a number, or any text (hashed like Java's `String.hashCode`).
pub fn parse_seed(text: &str) -> Option<i64> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    Some(t.parse::<i64>().unwrap_or_else(|_| {
        let mut h: i32 = 0;
        for c in t.encode_utf16() {
            h = h.wrapping_mul(31).wrapping_add(c as i32);
        }
        h as i64
    }))
}

/// `keep`, `random` or a seed.
#[derive(Deserialize, Clone, Debug, utoipa::ToSchema)]
#[serde(untagged)]
pub enum SeedChoice {
    Text(String),
}

impl SeedChoice {
    /// `None` = random.
    fn resolve(&self, current: Option<i64>) -> anyhow::Result<Option<i64>> {
        let SeedChoice::Text(t) = self;
        Ok(match t.trim() {
            "keep" => Some(current.ok_or_else(|| anyhow::anyhow!("the current seed is unknown"))?),
            "random" | "" => None,
            other => parse_seed(other),
        })
    }
}

// ---------------------------------------------------------------- jobs (restarts)

#[derive(Serialize, Clone, Debug, Default, utoipa::ToSchema)]
pub struct Job {
    /// `recreate` or `import`
    pub kind: String,
    /// `kicking`, `stopping`, `deleting`, `settings`, `extracting`, `inspecting`, `backup`,
    /// `placing`, `loading`, `starting`, `done` or `failed`
    pub step: String,
    pub world: String,
    pub error: Option<String>,
    /// Unix ms.
    pub started: i64,
    pub finished: Option<i64>,
    /// What an import found (name, version, resource pack, …).
    pub detail: Option<Value>,
}

static JOBS: LazyLock<Mutex<HashMap<uuid::Uuid, Job>>> = LazyLock::new(Default::default);

pub fn job(server: uuid::Uuid) -> Option<Job> {
    JOBS.lock().get(&server).cloned()
}

pub(crate) fn set_step(server: uuid::Uuid, step: &str) {
    if let Some(j) = JOBS.lock().get_mut(&server) {
        j.step = step.into();
    }
}

pub(crate) fn set_detail(server: uuid::Uuid, detail: Value) {
    if let Some(j) = JOBS.lock().get_mut(&server) {
        j.detail = Some(detail);
    }
}

/// Registers a job and acquires the cross-job server lock (returned as a [`crate::jobs::JobGuard`]).
pub(crate) fn begin_job(server: uuid::Uuid, kind: &str, world: &str) -> anyhow::Result<crate::jobs::JobGuard> {
    let guard = crate::jobs::acquire(server, "world")?.on_abort(move |msg| {
        finish_job(server, Err(anyhow::anyhow!("{msg}")));
    });
    JOBS.lock().insert(
        server,
        Job { kind: kind.into(), step: "queued".into(), world: world.into(), started: chrono::Utc::now().timestamp_millis(), ..Default::default() },
    );
    Ok(guard)
}

pub(crate) fn finish_job(server: uuid::Uuid, result: anyhow::Result<()>) {
    let mut jobs = JOBS.lock();
    if let Some(j) = jobs.get_mut(&server) {
        j.finished = Some(chrono::Utc::now().timestamp_millis());
        match result {
            Ok(()) => j.step = "done".into(),
            Err(e) => {
                j.step = "failed".into();
                j.error = Some(format!("{e:#}"));
            }
        }
    }
}

/// Kicks everyone and stops the server; `true` when it was running.
pub(crate) async fn stop_server(ctx: &Ctx, message: &str) -> anyhow::Result<bool> {
    let server = ctx.uuid();
    if !crate::quick_settings::running(ctx).await {
        return Ok(false);
    }
    set_step(server, "kicking");
    if !matches!(ctx.bridge_optional("server.kick_all", serde_json::json!({ "message": message })).await, Ok(Some(_))) {
        let _ = ctx.console(vec![format!("kick @a {message}")]).await;
    }
    tokio::time::sleep(Duration::from_secs(1)).await;
    set_step(server, "stopping");
    power(ctx, wings_api::ServerPowerAction::Stop).await?;
    if !wait_offline(ctx, 180).await {
        power(ctx, wings_api::ServerPowerAction::Kill).await?;
        if !wait_offline(ctx, 30).await {
            anyhow::bail!("the server didn't stop");
        }
    }
    // the last saves land just before the process ends
    tokio::time::sleep(Duration::from_secs(3)).await;
    Ok(true)
}

pub(crate) async fn start_server(ctx: &Ctx) -> anyhow::Result<()> {
    set_step(ctx.uuid(), "starting");
    power(ctx, wings_api::ServerPowerAction::Start).await
}

fn busy(server: uuid::Uuid) -> bool {
    crate::jobs::is_busy(server) || JOBS.lock().get(&server).is_some_and(|j| j.finished.is_none())
}

async fn power(ctx: &Ctx, action: wings_api::ServerPowerAction) -> anyhow::Result<()> {
    ctx.client
        .post_servers_server_power(ctx.uuid(), &wings_api::servers_server_power::post::RequestBody { action, wait_seconds: None })
        .await
        .map_err(|e| anyhow::anyhow!("power action: {e:?}"))?;
    Ok(())
}

async fn wait_offline(ctx: &Ctx, seconds: u64) -> bool {
    for _ in 0..seconds {
        if let Ok(s) = ctx.client.get_servers_server(ctx.uuid()).await
            && matches!(s.state, wings_api::ServerState::Offline)
        {
            return true;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    false
}

/// What a restart-based recreation does to the files.
#[derive(Clone, Debug)]
struct Plan {
    world: String,
    /// `(folder, names)` to delete in each folder.
    delete: Vec<(String, Vec<String>)>,
    /// `(folder, keep)`: everything else in the folder goes. Listed once the server has stopped,
    /// since it writes files (`level.dat_old`) while shutting down.
    clear: Vec<(String, Vec<String>)>,
    /// `server.properties` changes.
    properties: indexmap::IndexMap<String, String>,
    /// Managed (panel-made) worlds: their new spec for `worlds.json`.
    managed: Option<(String, Value)>,
}

async fn run(ctx: Ctx, plan: Plan, message: String) {
    let server = ctx.uuid();
    let result: anyhow::Result<()> = async {
        let was_running = stop_server(&ctx, &message).await?;
        set_step(server, "deleting");
        let fs: &dyn ServerFs = &ctx.fs;
        for attempt in 0..3 {
            let mut targets = plan.delete.clone();
            for (dir, keep) in &plan.clear {
                let entries = fs.list(dir).await?.unwrap_or_default();
                targets.push((dir.clone(), entries.into_iter().map(|e| e.name).filter(|n| !keep.contains(n)).collect()));
            }
            for (dir, names) in &targets {
                if !names.is_empty() {
                    fs.delete(dir, names).await?;
                }
            }
            // everything gone? (a server still writing would bring files back)
            let mut left = false;
            for (dir, names) in &plan.delete {
                let entries = fs.list(dir).await?.unwrap_or_default();
                left |= entries.iter().any(|e| names.contains(&e.name));
            }
            for (dir, keep) in &plan.clear {
                let entries = fs.list(dir).await?.unwrap_or_default();
                left |= entries.iter().any(|e| !keep.contains(&e.name));
            }
            if !left {
                break;
            }
            if attempt == 2 {
                anyhow::bail!("the world files came back after deleting them; is the server really stopped?");
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
        set_step(server, "settings");
        if !plan.properties.is_empty() {
            crate::pumpkin::Settings::load(fs).await?.save(fs, &plan.properties).await?;
        }
        if let Some((name, spec)) = &plan.managed {
            set_managed(fs, name, Some(spec.clone())).await?;
        }
        if was_running {
            start_server(&ctx).await?;
        }
        Ok(())
    }
    .await;
    // the world folders changed: detect them again
    ctx.info(true).await.ok();
    finish_job(server, result);
}

fn start_job(ctx: &Ctx, plan: Plan, message: String) -> anyhow::Result<()> {
    let server_uuid = ctx.uuid();
    let guard = begin_job(server_uuid, "recreate", &plan.world)?;
    let state = ctx.state.clone();
    let server = ctx.server.clone();
    tokio::spawn(async move {
        let outcome = tokio::time::timeout(crate::jobs::JOB_TIMEOUT, async {
            let ctx = Ctx::new(&state, server).await?;
            run(ctx, plan, message).await;
            anyhow::Ok(())
        })
        .await;
        match outcome {
            Ok(Ok(())) => {}
            Ok(Err(e)) => finish_job(server_uuid, Err(e)),
            Err(_) => finish_job(server_uuid, Err(anyhow::anyhow!("world job timed out"))),
        }
        guard.complete();
    });
    Ok(())
}

// ---------------------------------------------------------------- managed worlds

async fn managed_strict(fs: &dyn ServerFs) -> anyhow::Result<serde_json::Map<String, Value>> {
    Ok(fs::read_json_strict::<serde_json::Map<String, Value>>(fs, MANAGED).await?.unwrap_or_default())
}

async fn managed(fs: &dyn ServerFs) -> serde_json::Map<String, Value> {
    managed_strict(fs).await.unwrap_or_default()
}

async fn set_managed(fs: &dyn ServerFs, name: &str, spec: Option<Value>) -> anyhow::Result<()> {
    let mut all = managed_strict(fs).await?;
    match spec {
        Some(s) => {
            all.insert(name.to_string(), s);
        }
        None => {
            all.remove(name);
        }
    }
    fs.create_dir("plugins/CalagopusMcManager").await.ok();
    fs.write(MANAGED, serde_json::to_string_pretty(&all)?.into_bytes()).await
}

fn plugin_spec(generation: &Generation, seed: Option<i64>, environment: Option<&str>, dv: i32) -> Value {
    let mut spec = json!({ "type": generation.kind, "structures": generation.structures });
    if let Some(s) = seed {
        spec["seed"] = json!(s);
    }
    if let Some(g) = generation.flat_settings(dv) {
        spec["generator_settings"] = json!(g);
    }
    if let Some(e) = environment {
        spec["environment"] = json!(e);
    }
    spec
}

fn can_live(ctx_running: bool, bukkit: bool, w: &WorldEntry) -> bool {
    ctx_running && bukkit && !w.main_world && w.name.is_some()
}

// ---------------------------------------------------------------- operations

#[derive(Deserialize, Clone, Debug, utoipa::ToSchema)]
pub struct CreateRequest {
    pub name: String,
    /// `normal`, `nether` or `the_end`
    #[serde(default = "normal")]
    pub environment: String,
    pub generation: Generation,
    pub seed: Option<String>,
}

/// The server's data version (the newest format when unknown).
async fn server_dv(ctx: &Ctx) -> i32 {
    ctx.info(false).await.ok().and_then(|i| i.data_version).unwrap_or(i32::MAX)
}

/// Server directories that must never be used as a world name (creating or deleting them could
/// wipe plugins, configs or server libraries).
const RESERVED_WORLD_NAMES: &[&str] = &[
    "plugins", "mods", "config", "logs", "libraries", "versions", "cache", "crash-reports", "backups",
    "datapacks", "bundler", "defaultconfigs", "kubejs", "scripts", "web", "debug", "timings", "spark",
    "server", "remappedsrc", "assets", "mods-backup",
];

pub(crate) fn valid_world_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        && !RESERVED_WORLD_NAMES.contains(&name.to_ascii_lowercase().as_str())
}

pub async fn create(ctx: &Ctx, req: &CreateRequest) -> anyhow::Result<Value> {
    req.generation.validate()?;
    let name = req.name.trim().to_lowercase();
    if !valid_world_name(&name) {
        anyhow::bail!("world names: a-z, 0-9, _ and -, up to 32 characters (reserved server folders are not allowed)");
    }
    if !["normal", "nether", "the_end"].contains(&req.environment.as_str()) {
        anyhow::bail!("unknown environment");
    }
    let (worlds, bukkit) = worlds::discover(ctx).await?;
    // refuse to create a world inside an existing folder that isn't a world (e.g. a leftover folder)
    if let Some(entries) = ctx.fs.list(&name).await?
        && !entries.iter().any(|e| !e.directory && e.name == "level.dat")
    {
        anyhow::bail!("a folder named {name} already exists and is not a Minecraft world");
    }
    // no seed (or "random"): the server picks one
    let seed = req.seed.as_deref().filter(|s| !s.trim().eq_ignore_ascii_case("random")).and_then(parse_seed);
    if !worlds.groups.iter().any(|g| g.main) {
        return create_main(ctx, &name, req, seed, worlds.running).await;
    }
    if !bukkit || !worlds.running {
        anyhow::bail!("new worlds need a running Spigot or Paper server with the helper plugin");
    }
    let dv = server_dv(ctx).await;
    let spec = plugin_spec(&req.generation, seed, Some(&req.environment), dv);
    let r = ctx
        .bridge("world.create", json!({ "name": name, "spec": spec }))
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    ctx.info(true).await.ok();
    Ok(r)
}

/// A server without a world gets its main world: name, seed and generator go into
/// `server.properties`, and the server starts and generates it (any server software).
async fn create_main(ctx: &Ctx, name: &str, req: &CreateRequest, seed: Option<i64>, running: bool) -> anyhow::Result<Value> {
    if req.environment != "normal" {
        anyhow::bail!("the main world is an overworld; its nether and end come with it");
    }
    if running {
        anyhow::bail!("stop the server first: a running server without a world is still starting or stuck");
    }
    if busy(ctx.uuid()) {
        anyhow::bail!("another world job is running");
    }
    let dv = server_dv(ctx).await;
    // before 1.13 the setting is a preset string (empty for other world types)
    let empty = if dv < crate::mc::legacy::DV_FLATTENING { "" } else { "{}" };
    let mut properties = indexmap::IndexMap::new();
    properties.insert("level-name".to_string(), name.to_string());
    properties.insert("level-seed".to_string(), seed.map(|s| s.to_string()).unwrap_or_default());
    properties.insert("level-type".to_string(), req.generation.level_type(dv));
    properties.insert("generator-settings".to_string(), req.generation.flat_settings(dv).unwrap_or_else(|| empty.into()));
    properties.insert("generate-structures".to_string(), req.generation.structures.to_string());
    let fs: &dyn ServerFs = &ctx.fs;
    crate::pumpkin::Settings::load(fs).await?.save(fs, &properties).await?;
    power(ctx, wings_api::ServerPowerAction::Start).await?;
    ctx.info(true).await.ok();
    Ok(json!({ "mode": "main", "started": true }))
}

pub async fn delete(ctx: &Ctx, world_id: &str) -> anyhow::Result<()> {
    if busy(ctx.uuid()) {
        anyhow::bail!("another world job is running");
    }
    let (worlds, bukkit, layout) = worlds::discover_for(ctx, world_id).await?;
    let (group, w) = worlds::find_world(&worlds, world_id)?;
    if w.main_world || (group.main && !bukkit) {
        anyhow::bail!("the main world can't be deleted; recreate it instead");
    }
    if group.main && matches!(w.environment, "nether" | "end") {
        anyhow::bail!("the main world's nether and end come back on every start; recreate them instead");
    }
    if can_live(worlds.running, bukkit, w) {
        ctx.bridge("world.delete", json!({ "dimension": worlds::live_key(w), "message": "This world is being deleted." }))
            .await
            .map_err(|e| anyhow::anyhow!("{e}"))?;
    } else if worlds.running {
        anyhow::bail!("deleting a world while the server runs needs the helper plugin");
    } else {
        let fs: &dyn ServerFs = &ctx.fs;
        let folder = own_folder(&layout, w);
        let (dir, name) = folder.rsplit_once('/').map(|(d, n)| (d.to_string(), n.to_string())).unwrap_or((String::new(), folder.clone()));
        safe_target(&layout, &folder)?;
        // verify the target actually holds world data before deleting it
        let entries = fs.list(&folder).await?.unwrap_or_default();
        let looks_like_world = entries.iter().any(|e| {
            matches!(e.name.as_str(), "level.dat" | "uid.dat" | "region" | "DIM-1" | "DIM1" | "dimensions")
        });
        if !looks_like_world {
            anyhow::bail!("refusing to delete {folder}: does not look like a Minecraft world");
        }
        fs.delete(&dir, std::slice::from_ref(&name)).await?;
        set_managed(fs, &name, None).await?;
    }
    ctx.info(true).await.ok();
    Ok(())
}

/// The folder that holds only this world (never the main level itself).
fn own_folder(layout: &crate::mc::world::WorldLayout, w: &WorldEntry) -> String {
    match layout.kind {
        // Paper 26.x: dimensions of the main level
        LayoutKind::Modern if !w.id.starts_with("bukkit:") => w.folder.clone(),
        // own world folders (world_nether, Multiverse worlds); vanilla DIM-1 / DIM1 inside the level
        _ if w.world_folder != layout.level_name => w.world_folder.clone(),
        _ => w.folder.clone(),
    }
}

fn safe_target(layout: &crate::mc::world::WorldLayout, folder: &str) -> anyhow::Result<()> {
    let f = folder.trim_matches('/');
    let top = f.split('/').next().unwrap_or_default().to_ascii_lowercase();
    if f.is_empty() || f == layout.level_name || f.contains("..") || RESERVED_WORLD_NAMES.contains(&top.as_str()) {
        anyhow::bail!("refusing to delete {folder}");
    }
    Ok(())
}

#[derive(Deserialize, Clone, Debug, utoipa::ToSchema)]
pub struct RecreateRequest {
    pub world: String,
    pub generation: Generation,
    /// `keep`, `random` or a seed
    pub seed: SeedChoice,
    /// Main world: keep player data (inventories, stats, advancements).
    #[serde(default = "yes")]
    pub keep_players: bool,
}

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct RecreateResult {
    /// `live` (done in place) or `restart` (a job runs; see `GET /worlds/job`)
    pub mode: &'static str,
}

pub async fn recreate(ctx: &Ctx, req: &RecreateRequest) -> anyhow::Result<RecreateResult> {
    req.generation.validate()?;
    if busy(ctx.uuid()) {
        anyhow::bail!("another world job is running");
    }
    let (worlds, bukkit, layout) = worlds::discover_for(ctx, &req.world).await?;
    let (group, w) = worlds::find_world(&worlds, &req.world)?;
    let current = w.seed.as_deref().and_then(|s| s.parse::<i64>().ok());
    let seed = req.seed.resolve(current)?;

    if can_live(worlds.running, bukkit, w) {
        let spec = plugin_spec(&req.generation, seed, None, server_dv(ctx).await);
        ctx.bridge("world.recreate", json!({ "dimension": worlds::live_key(w), "spec": spec, "message": "This world is being recreated." }))
            .await
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        ctx.info(true).await.ok();
        return Ok(RecreateResult { mode: "live" });
    }

    let fs: &dyn ServerFs = &ctx.fs;
    let mut plan = Plan { world: w.id.clone(), delete: Vec::new(), clear: Vec::new(), properties: Default::default(), managed: None };
    let main_level = w.main_world || (group.main && !bukkit && w.environment == "overworld");
    if main_level {
        // the whole main level, keeping player data and datapacks
        let mut keep: Vec<&str> = vec!["datapacks"];
        if req.keep_players {
            keep.extend(["players", "playerdata", "stats", "advancements"]);
        }
        let level = layout.level_name.clone();
        let mut keep: Vec<String> = keep.into_iter().map(str::to_string).collect();
        if bukkit && layout.kind == LayoutKind::Modern {
            // Paper 26.x keeps extra worlds in dimensions/: only the main level's own go
            keep.push("dimensions".into());
            plan.delete.push((
                fs::join(&[&level, "dimensions/minecraft"]),
                ["overworld", "the_nether", "the_end"].iter().map(|s| s.to_string()).collect(),
            ));
        }
        plan.clear.push((level.clone(), keep));
        if bukkit && layout.kind == LayoutKind::Legacy {
            // the nether and end worlds of Bukkit are separate folders
            let root = fs.list("").await?.unwrap_or_default();
            let extra: Vec<String> = [format!("{level}_nether"), format!("{level}_the_end")]
                .into_iter()
                .filter(|n| root.iter().any(|e| e.directory && &e.name == n))
                .collect();
            plan.delete.push((String::new(), extra));
        }
        plan.properties.insert("level-seed".into(), seed.map(|s| s.to_string()).unwrap_or_default());
        let dv = server_dv(ctx).await;
        plan.properties.insert("level-type".into(), req.generation.level_type(dv));
        // before 1.13 the setting is a preset string (empty for other world types)
        let empty = if dv < crate::mc::legacy::DV_FLATTENING { "" } else { "{}" };
        plan.properties.insert("generator-settings".into(), req.generation.flat_settings(dv).unwrap_or_else(|| empty.into()));
        plan.properties.insert("generate-structures".into(), req.generation.structures.to_string());
    } else {
        // one dimension or extra world: its folder goes; the game makes it again on the next start
        let folder = own_folder(&layout, w);
        safe_target(&layout, &folder)?;
        let (dir, name) = folder.rsplit_once('/').map(|(d, n)| (d.to_string(), n.to_string())).unwrap_or((String::new(), folder.clone()));
        let managed_worlds = managed(fs).await;
        let world_name = w.name.clone().unwrap_or_else(|| name.clone());
        if managed_worlds.contains_key(&world_name) {
            let env = managed_worlds[&world_name]["environment"].as_str().map(str::to_string);
            plan.managed = Some((world_name, plugin_spec(&req.generation, seed, env.as_deref(), server_dv(ctx).await)));
        } else if req.generation.kind != "normal" || req.seed_is_custom() {
            anyhow::bail!("this world comes back with the main world's settings; start the server (with the helper plugin) to recreate it with others");
        }
        plan.delete.push((dir, vec![name]));
    }
    start_job(ctx, plan, "The world is being recreated. Please come back in a minute.".into())?;
    Ok(RecreateResult { mode: "restart" })
}

impl RecreateRequest {
    fn seed_is_custom(&self) -> bool {
        let SeedChoice::Text(t) = &self.seed;
        !matches!(t.trim(), "keep" | "random" | "")
    }
}

/// Sets a stopped world's seed in its files (new chunks generate with it; existing ones stay).
pub async fn set_seed(ctx: &Ctx, world_id: &str, seed_text: &str) -> anyhow::Result<i64> {
    let seed = parse_seed(seed_text).ok_or_else(|| anyhow::anyhow!("enter a seed"))?;
    let (worlds, _, layout) = worlds::discover_for(ctx, world_id).await?;
    if worlds.running {
        anyhow::bail!("stop the server first: the running game would write its seed back");
    }
    let (_, w) = worlds::find_world(&worlds, world_id)?;
    let fs: &dyn ServerFs = &ctx.fs;
    for path in worlds::seed_files(&layout, w) {
        let Some((mut root, compression)) = worlds::read_nbt(fs, &path).await? else { continue };
        let target = if let Some(Tag::Compound(data)) = root.get_mut("Data") {
            match data.get_mut("WorldGenSettings") {
                Some(Tag::Compound(g)) => Some(g),
                _ => None,
            }
        } else if let Some(Tag::Compound(data)) = root.get_mut("data") {
            Some(data)
        } else {
            None
        };
        if let Some(t) = target {
            t.insert("seed".into(), Tag::Long(seed));
            fs.write(&path, nbt::write_root("", &root, compression)?).await?;
            ctx.info(true).await.ok();
            return Ok(seed);
        }
        // pre-1.16: Data.RandomSeed
        if let Some(Tag::Compound(data)) = root.get_mut("Data")
            && data.contains_key("RandomSeed")
        {
            data.insert("RandomSeed".into(), Tag::Long(seed));
            fs.write(&path, nbt::write_root("", &root, compression)?).await?;
            return Ok(seed);
        }
    }
    anyhow::bail!("this world's seed wasn't found in its files")
}

#[cfg(test)]
mod tests {
    #[test]
    fn seeds() {
        assert_eq!(super::parse_seed("12345"), Some(12345));
        assert_eq!(super::parse_seed("-4"), Some(-4));
        // Java: "hello".hashCode() == 99162322
        assert_eq!(super::parse_seed("hello"), Some(99162322));
        assert_eq!(super::parse_seed("  "), None);
    }

    #[test]
    fn legacy_flat_presets() {
        let g = super::Generation { kind: "flat".into(), preset: Some("classic_flat".into()), structures: true };
        assert_eq!(g.flat_settings(99).unwrap(), "3;minecraft:bedrock,2*minecraft:dirt,minecraft:grass;1;village");
        assert_eq!(g.level_type(1343), "flat");
        assert_eq!(g.level_type(4000), "minecraft:flat");
        let void = super::Generation { kind: "flat".into(), preset: Some("the_void".into()), structures: false };
        assert_eq!(void.flat_settings(1343).unwrap(), "3;minecraft:air;127;decoration");
        assert_eq!(void.flat_settings(99).unwrap(), "3;minecraft:air;1;decoration");
    }

    #[test]
    fn flat_presets() {
        let g = super::Generation { kind: "flat".into(), preset: Some("the_void".into()), structures: false };
        let s: serde_json::Value = serde_json::from_str(&g.flat_settings(i32::MAX).unwrap()).unwrap();
        assert_eq!(s["biome"], "minecraft:the_void");
        assert_eq!(s["layers"][0]["block"], "minecraft:air");
        assert!(g.validate().is_ok());
        assert!(super::Generation { kind: "flat".into(), preset: Some("nope".into()), structures: true }.validate().is_err());
    }

    #[test]
    fn rejects_reserved_world_names() {
        for bad in ["plugins", "mods", "config", "libraries", "versions", "logs", "backups", "Plugins"] {
            assert!(!super::valid_world_name(bad), "{bad}");
        }
        assert!(super::valid_world_name("lobby_2"));
        assert!(super::valid_world_name("skyblock-1"));
    }
}
