//! The world manager: every world of the server, grouped like the game keeps them (a main world
//! with its nether and end), with all game rules and the server's datapacks.
//!
//! Game rules live per world folder on Bukkit servers (`world`, `world_nether`, … each with a
//! `level.dat`, and per dimension under `dimensions/<ns>/<id>/data/minecraft/game_rules.dat` since
//! Paper 26.x) and once for the whole server everywhere else. Which file holds them changed over the
//! versions (see `quick_settings`): `level.dat` `GameRules` (camelCase strings) up to 1.21.10,
//! `level.dat` `game_rules` (typed, snake_case) in 1.21.11, `data/minecraft/game_rules.dat` since 26.1.
//! While the server runs, changes go through `/gamerule` (`execute in <dimension>` on Bukkit), and
//! the helper plugin reports the live values.

use crate::{
    ctx::Ctx,
    detect::PluginPlatform,
    mc::{
        fs::{self, ServerFs},
        world::{LayoutKind, WorldLayout},
    },
    nbt::{self, Compound, CompoundExt, Tag},
    quick_settings::{Kind, validate},
};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::json;

const MAX_NBT: u64 = 16 * 1024 * 1024;

pub struct RuleDef {
    /// 1.21.11+ id (without namespace).
    pub id: Option<&'static str>,
    /// Name up to 1.21.10.
    pub legacy: Option<&'static str>,
    pub kind: Kind,
    /// In the rule's own sense (legacy `disable…` rules are the inverse of the new ones).
    pub default: i64,
    pub category: &'static str,
    /// The legacy rule means the opposite (`disableRaids` ↔ `raids`).
    pub inverted: bool,
}

const fn def(id: Option<&'static str>, legacy: Option<&'static str>, kind: Kind, default: i64, category: &'static str, inverted: bool) -> RuleDef {
    RuleDef { id, legacy, kind, default, category, inverted }
}

/// Every vanilla game rule (from the 26.3 registry and its 1.21.11 rename data fix), plus the
/// rules that only existed before.
pub const RULES: &[RuleDef] = &[
    def(Some("advance_time"), Some("doDaylightCycle"), Kind::Bool, 1, "updates", false),
    def(Some("advance_weather"), Some("doWeatherCycle"), Kind::Bool, 1, "updates", false),
    def(Some("allow_entering_nether_using_portals"), Some("allowEnteringNetherUsingPortals"), Kind::Bool, 1, "misc", false),
    def(Some("block_drops"), Some("doTileDrops"), Kind::Bool, 1, "drops", false),
    def(Some("block_explosion_drop_decay"), Some("blockExplosionDropDecay"), Kind::Bool, 1, "drops", false),
    def(Some("command_blocks_work"), Some("commandBlocksEnabled"), Kind::Bool, 1, "misc", false),
    def(Some("command_block_output"), Some("commandBlockOutput"), Kind::Bool, 1, "chat", false),
    def(Some("drowning_damage"), Some("drowningDamage"), Kind::Bool, 1, "player", false),
    def(Some("elytra_movement_check"), Some("disableElytraMovementCheck"), Kind::Bool, 1, "player", true),
    def(Some("ender_pearls_vanish_on_death"), Some("enderPearlsVanishOnDeath"), Kind::Bool, 1, "player", false),
    def(Some("entity_drops"), Some("doEntityDrops"), Kind::Bool, 1, "drops", false),
    def(Some("fall_damage"), Some("fallDamage"), Kind::Bool, 1, "player", false),
    def(Some("fire_damage"), Some("fireDamage"), Kind::Bool, 1, "player", false),
    def(Some("fire_spread_radius_around_player"), None, Kind::Int { min: -1, max: 2147483647 }, 128, "updates", false),
    def(Some("forgive_dead_players"), Some("forgiveDeadPlayers"), Kind::Bool, 1, "mobs", false),
    def(Some("freeze_damage"), Some("freezeDamage"), Kind::Bool, 1, "player", false),
    def(Some("global_sound_events"), Some("globalSoundEvents"), Kind::Bool, 1, "misc", false),
    def(Some("immediate_respawn"), Some("doImmediateRespawn"), Kind::Bool, 0, "player", false),
    def(Some("keep_inventory"), Some("keepInventory"), Kind::Bool, 0, "player", false),
    def(Some("lava_source_conversion"), Some("lavaSourceConversion"), Kind::Bool, 0, "updates", false),
    def(Some("limited_crafting"), Some("doLimitedCrafting"), Kind::Bool, 0, "player", false),
    def(Some("locator_bar"), Some("locatorBar"), Kind::Bool, 1, "player", false),
    def(Some("log_admin_commands"), Some("logAdminCommands"), Kind::Bool, 1, "chat", false),
    def(Some("max_block_modifications"), Some("commandModificationBlockLimit"), Kind::Int { min: 1, max: 2147483647 }, 32768, "misc", false),
    def(Some("max_command_forks"), Some("maxCommandForkCount"), Kind::Int { min: 0, max: 2147483647 }, 65536, "misc", false),
    def(Some("max_command_sequence_length"), Some("maxCommandChainLength"), Kind::Int { min: 0, max: 2147483647 }, 65536, "misc", false),
    def(Some("max_entity_cramming"), Some("maxEntityCramming"), Kind::Int { min: 0, max: 2147483647 }, 24, "mobs", false),
    def(Some("max_minecart_speed"), Some("minecartMaxSpeed"), Kind::Int { min: 1, max: 1000 }, 8, "misc", false),
    def(Some("max_snow_accumulation_height"), Some("snowAccumulationHeight"), Kind::Int { min: 0, max: 8 }, 1, "updates", false),
    def(Some("mob_drops"), Some("doMobLoot"), Kind::Bool, 1, "drops", false),
    def(Some("mob_explosion_drop_decay"), Some("mobExplosionDropDecay"), Kind::Bool, 1, "drops", false),
    def(Some("mob_griefing"), Some("mobGriefing"), Kind::Bool, 1, "mobs", false),
    def(Some("natural_health_regeneration"), Some("naturalRegeneration"), Kind::Bool, 1, "player", false),
    def(Some("player_movement_check"), Some("disablePlayerMovementCheck"), Kind::Bool, 1, "player", true),
    def(Some("players_nether_portal_creative_delay"), Some("playersNetherPortalCreativeDelay"), Kind::Int { min: 0, max: 2147483647 }, 0, "player", false),
    def(Some("players_nether_portal_default_delay"), Some("playersNetherPortalDefaultDelay"), Kind::Int { min: 0, max: 2147483647 }, 80, "player", false),
    def(Some("players_sleeping_percentage"), Some("playersSleepingPercentage"), Kind::Int { min: 0, max: 2147483647 }, 100, "player", false),
    def(Some("projectiles_can_break_blocks"), Some("projectilesCanBreakBlocks"), Kind::Bool, 1, "drops", false),
    def(Some("pvp"), Some("pvp"), Kind::Bool, 1, "player", false),
    def(Some("raids"), Some("disableRaids"), Kind::Bool, 1, "mobs", true),
    def(Some("random_tick_speed"), Some("randomTickSpeed"), Kind::Int { min: 0, max: 2147483647 }, 3, "updates", false),
    def(Some("reduced_debug_info"), Some("reducedDebugInfo"), Kind::Bool, 0, "misc", false),
    def(Some("respawn_radius"), Some("spawnRadius"), Kind::Int { min: 0, max: 2147483647 }, 10, "player", false),
    def(Some("send_command_feedback"), Some("sendCommandFeedback"), Kind::Bool, 1, "chat", false),
    def(Some("show_advancement_messages"), Some("announceAdvancements"), Kind::Bool, 1, "chat", false),
    def(Some("show_death_messages"), Some("showDeathMessages"), Kind::Bool, 1, "chat", false),
    def(Some("spawner_blocks_work"), Some("spawnerBlocksEnabled"), Kind::Bool, 1, "misc", false),
    def(Some("spawn_mobs"), Some("doMobSpawning"), Kind::Bool, 1, "spawning", false),
    def(Some("spawn_monsters"), Some("spawnMonsters"), Kind::Bool, 1, "spawning", false),
    def(Some("spawn_patrols"), Some("doPatrolSpawning"), Kind::Bool, 1, "spawning", false),
    def(Some("spawn_phantoms"), Some("doInsomnia"), Kind::Bool, 1, "spawning", false),
    def(Some("spawn_wandering_traders"), Some("doTraderSpawning"), Kind::Bool, 1, "spawning", false),
    def(Some("spawn_wardens"), Some("doWardenSpawning"), Kind::Bool, 1, "spawning", false),
    def(Some("spectators_generate_chunks"), Some("spectatorsGenerateChunks"), Kind::Bool, 1, "player", false),
    def(Some("spread_vines"), Some("doVinesSpread"), Kind::Bool, 1, "updates", false),
    def(Some("tnt_explodes"), Some("tntExplodes"), Kind::Bool, 1, "misc", false),
    def(Some("tnt_explosion_drop_decay"), Some("tntExplosionDropDecay"), Kind::Bool, 0, "drops", false),
    def(Some("universal_anger"), Some("universalAnger"), Kind::Bool, 0, "mobs", false),
    def(Some("water_source_conversion"), Some("waterSourceConversion"), Kind::Bool, 1, "updates", false),
    def(None, Some("doFireTick"), Kind::Bool, 1, "updates", false),
    def(None, Some("allowFireTicksAwayFromPlayer"), Kind::Bool, 0, "updates", false),
    def(None, Some("spawnChunkRadius"), Kind::Int { min: 0, max: 32 }, 2, "misc", false),
    def(None, Some("entitiesWithPassengersCanUsePortals"), Kind::Bool, 0, "misc", false),

];

impl RuleDef {
    fn name(&self, store: RuleStore) -> Option<&'static str> {
        match store {
            RuleStore::Legacy => self.legacy,
            _ => self.id,
        }
    }

    /// The default in the given naming (legacy `disable…` rules default to the opposite).
    fn default_value(&self, store: RuleStore) -> String {
        match self.kind {
            Kind::Bool => {
                let on = self.default != 0;
                (if store == RuleStore::Legacy && self.inverted { !on } else { on }).to_string()
            }
            _ => self.default.to_string(),
        }
    }
}

fn find_rule(name: &str) -> Option<&'static RuleDef> {
    let name = name.trim_start_matches("minecraft:");
    RULES.iter().find(|d| d.id == Some(name) || d.legacy == Some(name))
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RuleStore {
    Legacy,
    LevelDat,
    SavedData,
}

/// Where a world's rules are kept.
#[derive(Clone, Debug)]
pub(crate) struct RuleSource {
    /// Folder with the `level.dat`.
    pub(crate) level: String,
    /// Per-dimension saved data (Paper 26.x); the level's own file otherwise.
    pub(crate) saved: Option<String>,
}

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct WorldEntry {
    /// Dimension id (`minecraft:overworld`, `bukkit:<folder>`, datapack dimensions).
    pub id: String,
    /// `overworld`, `nether`, `end` or `custom`
    pub environment: &'static str,
    /// The folder holding its region files.
    pub folder: String,
    /// The folder with its `level.dat` (its own on older Bukkit servers, the main level otherwise).
    pub world_folder: String,
    /// The main world's overworld (Bukkit can't unload it; recreating it restarts the server).
    pub main_world: bool,
    /// As a string: seeds use all 64 bits, more than JavaScript numbers hold.
    pub seed: Option<String>,
    /// Live (helper plugin, running Bukkit server).
    pub players: Option<i64>,
    /// The Bukkit world name (live).
    pub name: Option<String>,
    /// Made in the panel (loaded by the helper on every start).
    pub managed: bool,
    #[serde(skip)]
    pub(crate) source: RuleSource,
}

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct WorldGroup {
    /// The main world's folder.
    pub id: String,
    pub main: bool,
    /// One set of game rules for every world of the group (vanilla, Fabric, Forge, …).
    pub shared_rules: bool,
    pub worlds: Vec<WorldEntry>,
}

#[cfg(test)]
impl WorldEntry {
    pub(crate) fn test(folder: &str, world_folder: &str) -> Self {
        WorldEntry {
            id: format!("test:{folder}"),
            environment: "overworld",
            folder: folder.into(),
            world_folder: world_folder.into(),
            main_world: false,
            seed: None,
            players: None,
            name: None,
            managed: false,
            source: RuleSource { level: world_folder.into(), saved: None },
        }
    }
}

#[cfg(test)]
impl WorldGroup {
    pub(crate) fn test(id: &str, main: bool, worlds: Vec<WorldEntry>) -> Self {
        WorldGroup { id: id.into(), main, shared_rules: false, worlds }
    }
}

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct Worlds {
    pub running: bool,
    pub layout: LayoutKind,
    pub level: String,
    pub groups: Vec<WorldGroup>,
}

const VANILLA_DIMENSIONS: [&str; 3] = ["minecraft:overworld", "minecraft:the_nether", "minecraft:the_end"];

/// The world's own name for extra Bukkit worlds: `bukkit:<folder>` (own folder) or a dimension of
/// the main level (Paper 26.x keeps them in `dimensions/<ns>/<name>`).
fn extra_world(id: &str, per_world: bool) -> Option<&str> {
    match id.strip_prefix("bukkit:") {
        Some(folder) => Some(folder),
        None if per_world && !VANILLA_DIMENSIONS.contains(&id) => id.split_once(':').map(|(_, n)| n),
        None => None,
    }
}

fn environment(id: &str, per_world: bool) -> &'static str {
    match id {
        "minecraft:overworld" => "overworld",
        "minecraft:the_nether" => "nether",
        "minecraft:the_end" => "end",
        _ => match extra_world(id, per_world) {
            Some(name) if name.ends_with("_nether") => "nether",
            Some(name) if name.ends_with("_the_end") => "end",
            Some(_) => "overworld",
            None => "custom",
        },
    }
}

fn group_worlds(layout: &WorldLayout, per_world: bool) -> Vec<WorldGroup> {
    let level = layout.level_name.clone();
    let mut groups: Vec<WorldGroup> = Vec::new();
    for d in &layout.dimensions {
        // extra Bukkit worlds (with their own _nether / _the_end) form their own groups; datapack
        // dimensions of vanilla servers belong to the main world
        let (key, main) = match extra_world(&d.id, per_world) {
            Some(name) => (name.trim_end_matches("_nether").trim_end_matches("_the_end").to_string(), false),
            None => (level.clone(), true),
        };
        let source = if !per_world {
            RuleSource { level: level.clone(), saved: None }
        } else if layout.kind == LayoutKind::Modern && !d.id.starts_with("bukkit:") {
            RuleSource { level: level.clone(), saved: Some(fs::join(&[&d.path, "data/minecraft/game_rules.dat"])) }
        } else {
            RuleSource { level: d.world_folder.clone(), saved: None }
        };
        let entry = WorldEntry {
            id: d.id.clone(),
            // extra worlds of old Bukkit keep a nether's or end's chunks in DIM-1/DIM1
            environment: match d.path.rsplit('/').next() {
                Some("DIM-1") if d.id.starts_with("bukkit:") => "nether",
                Some("DIM1") if d.id.starts_with("bukkit:") => "end",
                _ => environment(&d.id, per_world),
            },
            folder: d.path.clone(),
            world_folder: d.world_folder.clone(),
            main_world: main && d.id == "minecraft:overworld",
            seed: None,
            players: None,
            name: None,
            managed: false,
            source,
        };
        match groups.iter_mut().find(|g| g.id == key) {
            Some(g) => g.worlds.push(entry),
            None => groups.push(WorldGroup { id: key, main, shared_rules: !per_world, worlds: vec![entry] }),
        }
    }
    let order = |e: &str| match e {
        "overworld" => 0,
        "nether" => 1,
        "end" => 2,
        _ => 3,
    };
    for g in groups.iter_mut() {
        g.worlds.sort_by_key(|w| order(w.environment));
    }
    groups.sort_by_key(|g| !g.main);
    groups
}

/// The seed in the files: `level.dat` `WorldGenSettings.seed` (1.16 – 1.21.x) or `RandomSeed`
/// (older), `data/minecraft/world_gen_settings.dat` since 26.1 (per dimension on Paper).
pub(crate) fn seed_files(layout: &WorldLayout, w: &WorldEntry) -> Vec<String> {
    match layout.kind {
        LayoutKind::Legacy => vec![fs::join(&[&w.world_folder, "level.dat"])],
        LayoutKind::Modern => vec![
            fs::join(&[&w.folder, "data/minecraft/world_gen_settings.dat"]),
            fs::join(&[&layout.level_name, "data/minecraft/world_gen_settings.dat"]),
        ],
    }
}

pub(crate) fn seed_of(root: &Compound) -> Option<i64> {
    if let Some(data) = root.get_compound("Data") {
        return data.get_compound("WorldGenSettings").and_then(|g| g.get_i64("seed")).or_else(|| data.get_i64("RandomSeed"));
    }
    root.get_compound("data").and_then(|d| d.get_i64("seed"))
}

async fn file_seed(fs: &dyn ServerFs, layout: &WorldLayout, w: &WorldEntry) -> Option<i64> {
    for path in seed_files(layout, w) {
        if let Ok(Some((root, _))) = read_nbt(fs, &path).await
            && let Some(seed) = seed_of(&root)
        {
            return Some(seed);
        }
    }
    None
}

pub(crate) async fn discover(ctx: &Ctx) -> anyhow::Result<(Worlds, bool)> {
    let (worlds, bukkit, _) = discover_with_layout(ctx).await?;
    Ok((worlds, bukkit))
}

async fn discover_world(ctx: &Ctx, world_id: &str) -> anyhow::Result<(Worlds, bool)> {
    let (worlds, bukkit, _) = discover_for(ctx, world_id).await?;
    Ok((worlds, bukkit))
}

pub(crate) async fn discover_with_layout(ctx: &Ctx) -> anyhow::Result<(Worlds, bool, WorldLayout)> {
    discover_impl(ctx, false).await
}

/// The world, detecting the folders again when the cached layout doesn't know it yet.
pub(crate) async fn discover_for(ctx: &Ctx, world_id: &str) -> anyhow::Result<(Worlds, bool, WorldLayout)> {
    let found = discover_impl(ctx, false).await?;
    if find_world(&found.0, world_id).is_ok() {
        return Ok(found);
    }
    discover_impl(ctx, true).await
}

async fn discover_impl(ctx: &Ctx, refresh: bool) -> anyhow::Result<(Worlds, bool, WorldLayout)> {
    let mut info = ctx.info(refresh).await?;
    // a main world without dimensions was cached while it was being made
    if !refresh && info.layout.as_ref().is_some_and(|l| l.dimensions.is_empty() || !l.dimensions.iter().any(|d| d.id == "minecraft:overworld")) {
        info = ctx.info(true).await?;
    }
    if info.is_proxy {
        anyhow::bail!("a proxy has no worlds");
    }
    let layout = info.layout.clone().ok_or_else(|| anyhow::anyhow!("no world found"))?;
    let bukkit = info.plugin_platform == PluginPlatform::Bukkit;
    let mut worlds = Worlds {
        running: crate::quick_settings::running(ctx).await,
        layout: layout.kind.clone(),
        level: layout.level_name.clone(),
        groups: group_worlds(&layout, bukkit),
    };
    let fs: &dyn ServerFs = &ctx.fs;
    for w in worlds.groups.iter_mut().flat_map(|g| g.worlds.iter_mut()) {
        w.seed = file_seed(fs, &layout, w).await.map(|s| s.to_string());
    }
    // the running server knows better (and has the worlds' names)
    if worlds.running
        && bukkit
        && let Ok(v) = ctx.bridge("world.list", json!({})).await
    {
        for live in v["worlds"].as_array().cloned().unwrap_or_default() {
            let (Some(dim), Some(name)) = (live["dimension"].as_str(), live["name"].as_str()) else { continue };
            let bukkit_id = format!("bukkit:{name}");
            let Some(w) = worlds.groups.iter_mut().flat_map(|g| g.worlds.iter_mut()).find(|w| w.id == dim || w.id == bukkit_id) else {
                // a world the cached layout doesn't know yet (made or loaded since): look again once
                if !refresh {
                    return Box::pin(discover_impl(ctx, true)).await;
                }
                continue;
            };
            w.seed = live["seed"].as_i64().map(|s| s.to_string()).or(w.seed.take());
            w.players = live["players"].as_i64();
            w.name = Some(name.to_string());
            w.managed = live["managed"].as_bool().unwrap_or(false);
            match live["environment"].as_str() {
                Some("nether") => w.environment = "nether",
                Some("the_end") => w.environment = "end",
                Some("normal") if w.id.starts_with("bukkit:") => w.environment = "overworld",
                _ => {}
            }
        }
    }
    Ok((worlds, bukkit, layout))
}

pub async fn list(ctx: &Ctx) -> anyhow::Result<Worlds> {
    Ok(discover(ctx).await?.0)
}

pub(crate) fn find_world<'a>(worlds: &'a Worlds, id: &str) -> anyhow::Result<(&'a WorldGroup, &'a WorldEntry)> {
    for g in &worlds.groups {
        if let Some(w) = g.worlds.iter().find(|w| w.id == id) {
            return Ok((g, w));
        }
    }
    anyhow::bail!("unknown world {id}")
}

pub(crate) async fn read_nbt(fs: &dyn ServerFs, path: &str) -> anyhow::Result<Option<(Compound, nbt::Compression)>> {
    let Some(bytes) = fs.read(path, MAX_NBT).await? else { return Ok(None) };
    tokio::task::spawn_blocking(move || {
        let compression = nbt::detect_compression(&bytes);
        let (_, root) = nbt::read_root_with_limit(&bytes, 16 * 1024 * 1024, 64 * 1024 * 1024)?;
        Ok(Some((root, compression)))
    })
    .await?
}

fn typed_values(c: &Compound) -> IndexMap<String, String> {
    c.iter()
        .map(|(k, v)| {
            let value = match v {
                Tag::Byte(b) => (*b != 0).to_string(),
                other => other.as_i64().map(|n| n.to_string()).unwrap_or_default(),
            };
            (k.trim_start_matches("minecraft:").to_string(), value)
        })
        .collect()
}

/// The store a world uses and the values saved there (by the world's own names).
async fn load(fs: &dyn ServerFs, source: &RuleSource) -> anyhow::Result<(RuleStore, IndexMap<String, String>)> {
    let level_dat = read_nbt(fs, &fs::join(&[&source.level, "level.dat"])).await?;
    let data = level_dat.as_ref().and_then(|(r, _)| r.get_compound("Data"));
    if let Some(rules) = data.and_then(|d| d.get_compound("GameRules")) {
        let values = rules.iter().filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string()))).collect();
        return Ok((RuleStore::Legacy, values));
    }
    if let Some(rules) = data.and_then(|d| d.get_compound("game_rules")) {
        return Ok((RuleStore::LevelDat, typed_values(rules)));
    }
    let level_wide = fs::join(&[&source.level, "data/minecraft/game_rules.dat"]);
    let mut values = IndexMap::new();
    // the level's file first; a dimension's own file (Paper) on top
    for path in std::iter::once(&level_wide).chain(source.saved.as_ref()) {
        if let Some((root, _)) = read_nbt(fs, path).await?
            && let Some(data) = root.get_compound("data")
        {
            values.extend(typed_values(data));
        }
    }
    Ok((RuleStore::SavedData, values))
}

/// The dimension `/execute in` and the helper plugin know a world by.
pub(crate) fn live_key(world: &WorldEntry) -> String {
    match world.id.strip_prefix("bukkit:") {
        Some(folder) => format!("minecraft:{folder}"),
        None => world.id.clone(),
    }
}

async fn live_values(ctx: &Ctx, world: &WorldEntry) -> Option<IndexMap<String, String>> {
    let v = ctx.bridge("world.gamerules", json!({ "dimension": live_key(world) })).await.ok()?;
    let rules = v["rules"].as_object()?;
    Some(rules.iter().filter_map(|(k, v)| v.as_str().map(|s| (k.trim_start_matches("minecraft:").to_string(), s.to_string()))).collect())
}

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct RuleView {
    /// The name in this world's format (`keep_inventory` or `keepInventory`).
    pub key: String,
    /// `player`, `mobs`, `spawning`, `drops`, `updates`, `chat`, `misc` or `other`
    pub category: &'static str,
    pub kind: Kind,
    pub default: Option<String>,
    pub value: String,
    /// Language keys for the name, best first (`<key>.description` for the description).
    pub lang: Vec<String>,
}

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct WorldRules {
    pub world: String,
    pub store: RuleStore,
    /// `live` (helper plugin) or `files` (last save)
    pub source: &'static str,
    pub running: bool,
    pub rules: Vec<RuleView>,
}

fn lang_keys(def: Option<&RuleDef>, key: &str, store: RuleStore) -> Vec<String> {
    let mut out = Vec::new();
    match def {
        Some(d) => {
            if store != RuleStore::Legacy
                && let Some(id) = d.id
            {
                out.push(format!("gamerule.minecraft.{id}"));
            }
            if let Some(l) = d.legacy {
                out.push(format!("gamerule.{l}"));
            }
        }
        None => out.push(format!("gamerule.{key}")),
    }
    out
}

pub async fn rules(ctx: &Ctx, world_id: &str) -> anyhow::Result<WorldRules> {
    let (worlds, bukkit) = discover_world(ctx, world_id).await?;
    let (_, world) = find_world(&worlds, world_id)?;
    let fs: &dyn ServerFs = &ctx.fs;
    let (store, saved) = load(fs, &world.source).await?;
    let live = if worlds.running && bukkit { live_values(ctx, world).await } else { None };
    let current = |name: &str| live.as_ref().and_then(|l| l.get(name)).or_else(|| saved.get(name)).cloned();

    let mut out = Vec::new();
    for d in RULES {
        let Some(name) = d.name(store) else { continue };
        // a typed or legacy level.dat lists every rule its version has; skip the others
        let known = store == RuleStore::SavedData || saved.contains_key(name) || live.as_ref().is_some_and(|l| l.contains_key(name));
        if !known {
            continue;
        }
        let value = current(name).unwrap_or_else(|| d.default_value(store));
        out.push(RuleView { key: name.to_string(), category: d.category, kind: d.kind, default: Some(d.default_value(store)), value, lang: lang_keys(Some(d), name, store) });
    }
    // rules of mods and plugins
    let extra: Vec<(String, String)> = live
        .iter()
        .flat_map(|l| l.iter())
        .chain(saved.iter())
        .filter(|(k, _)| find_rule(k).is_none() && !out.iter().any(|r| &r.key == *k))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    for (k, v) in extra {
        if out.iter().any(|r| r.key == k) {
            continue;
        }
        let kind = if v == "true" || v == "false" { Kind::Bool } else { Kind::Int { min: i32::MIN as i64, max: i32::MAX as i64 } };
        let value = current(&k).unwrap_or(v);
        out.push(RuleView { lang: lang_keys(None, &k, store), key: k, category: "other", kind, default: None, value });
    }
    Ok(WorldRules {
        world: world.id.clone(),
        store,
        source: if live.is_some() { "live" } else { "files" },
        running: worlds.running,
        rules: out,
    })
}

#[derive(Deserialize, Clone, Debug, utoipa::ToSchema)]
pub struct RulesPatch {
    /// By the names `rules` returned.
    pub rules: IndexMap<String, String>,
    /// Also apply to the other worlds of the group.
    #[serde(default)]
    pub sync: bool,
}

#[derive(Serialize, Clone, Debug, Default, utoipa::ToSchema)]
pub struct RulesResult {
    /// The worlds that were changed.
    pub worlds: Vec<String>,
    /// Applied in game at once (otherwise saved for the next start).
    pub live: bool,
}

fn rule_kind(name: &str, value: &str) -> Kind {
    match find_rule(name) {
        Some(d) => d.kind,
        None if value == "true" || value == "false" => Kind::Bool,
        None => Kind::Int { min: i32::MIN as i64, max: i32::MAX as i64 },
    }
}

pub async fn set_rules(ctx: &Ctx, world_id: &str, patch: &RulesPatch) -> anyhow::Result<RulesResult> {
    if patch.rules.is_empty() || patch.rules.len() > 200 {
        anyhow::bail!("between 1 and 200 rules");
    }
    let (worlds, bukkit) = discover_world(ctx, world_id).await?;
    let (group, world) = find_world(&worlds, world_id)?;
    let targets: Vec<&WorldEntry> = if patch.sync && !group.shared_rules { group.worlds.iter().collect() } else { vec![world] };
    let fs: &dyn ServerFs = &ctx.fs;
    let mut commands = Vec::new();
    let mut result = RulesResult { worlds: Vec::new(), live: worlds.running };
    for target in targets {
        let (store, saved) = load(fs, &target.source).await?;
        let mut changes: Vec<(String, Kind, String)> = Vec::new();
        for (key, value) in &patch.rules {
            if key.is_empty() || key.len() > 128 || !key.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-' | ':')) {
                anyhow::bail!("invalid game rule {key}");
            }
            // the same rule in the target's naming (all worlds of a server share one)
            let name = match find_rule(key) {
                Some(d) => match d.name(store) {
                    Some(n) => n.to_string(),
                    None => continue,
                },
                None => key.trim_start_matches("minecraft:").to_string(),
            };
            let kind = rule_kind(&name, value);
            let value = validate(kind, value).map_err(|e| anyhow::anyhow!("{key}: {e}"))?;
            changes.push((name, kind, value));
        }
        if changes.is_empty() {
            continue;
        }
        if worlds.running {
            // the helper sets them through the API (each Bukkit world has its own); else /gamerule
            let rules: serde_json::Map<String, serde_json::Value> = changes.iter().map(|(n, _, v)| (n.clone(), serde_json::Value::String(v.clone()))).collect();
            let via_helper = bukkit && ctx.bridge_optional("world.gamerules.set", json!({ "dimension": live_key(target), "rules": rules })).await?.is_some();
            if !via_helper {
                for (name, _, value) in &changes {
                    // vanilla keeps one set for the whole server
                    commands.push(if bukkit { format!("execute in {} run gamerule {name} {value}", live_key(target)) } else { format!("gamerule {name} {value}") });
                }
            }
        } else {
            write(fs, &target.source, store, &saved, &changes).await?;
        }
        result.worlds.push(target.id.clone());
    }
    commands.dedup();
    if !commands.is_empty() {
        ctx.console(commands).await?;
    }
    Ok(result)
}

async fn write(fs: &dyn ServerFs, source: &RuleSource, store: RuleStore, _saved: &IndexMap<String, String>, changes: &[(String, Kind, String)]) -> anyhow::Result<()> {
    let typed = |kind: Kind, value: &str| match kind {
        Kind::Bool => Tag::Byte(i8::from(value == "true")),
        _ => Tag::Int(value.parse().unwrap_or(0)),
    };
    let level_path = fs::join(&[&source.level, "level.dat"]);
    match store {
        RuleStore::Legacy | RuleStore::LevelDat => {
            let (mut root, compression) = read_nbt(fs, &level_path).await?.ok_or_else(|| anyhow::anyhow!("level.dat not found"))?;
            let Some(Tag::Compound(data)) = root.get_mut("Data") else { anyhow::bail!("level.dat has no Data") };
            let key = if store == RuleStore::Legacy { "GameRules" } else { "game_rules" };
            let Some(Tag::Compound(target)) = data.get_mut(key) else { anyhow::bail!("level.dat has no game rules") };
            for (name, kind, value) in changes {
                if store == RuleStore::Legacy {
                    target.insert(name.clone(), Tag::String(value.clone()));
                } else {
                    target.insert(format!("minecraft:{name}"), typed(*kind, value));
                }
            }
            let encoded = tokio::task::spawn_blocking(move || nbt::write_root("", &root, compression)).await??;
            fs.write(&level_path, encoded).await?;
        }
        RuleStore::SavedData => {
            let path = source.saved.clone().unwrap_or_else(|| fs::join(&[&source.level, "data/minecraft/game_rules.dat"]));
            let (mut root, compression) = match read_nbt(fs, &path).await? {
                Some(r) => r,
                None => {
                    let dv = read_nbt(fs, &level_path)
                        .await?
                        .and_then(|(r, _)| r.get_compound("Data").and_then(|d| d.get_i64("DataVersion")))
                        .unwrap_or(4790);
                    let mut root = Compound::new();
                    root.insert("DataVersion".into(), Tag::Int(dv as i32));
                    root.insert("data".into(), Tag::Compound(Compound::new()));
                    if let Some((dir, _)) = path.rsplit_once('/') {
                        fs.create_dir(dir).await.ok();
                    }
                    (root, nbt::Compression::Gzip)
                }
            };
            if !matches!(root.get("data"), Some(Tag::Compound(_))) {
                root.insert("data".into(), Tag::Compound(Compound::new()));
            }
            let Some(Tag::Compound(data)) = root.get_mut("data") else { unreachable!() };
            for (name, kind, value) in changes {
                data.insert(format!("minecraft:{name}"), typed(*kind, value));
            }
            let encoded = tokio::task::spawn_blocking(move || nbt::write_root("", &root, compression)).await??;
            fs.write(&path, encoded).await?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- datapacks

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct Datapack {
    /// The id the game uses (`vanilla`, `file/<name>`, `fabric`, …).
    pub id: String,
    pub enabled: bool,
    /// `builtin`, `file` or `feature`
    pub kind: &'static str,
    /// File or folder in `<level>/datapacks` (file packs).
    pub file: Option<String>,
    pub size: Option<u64>,
    /// On disk, but the game has not seen it yet (it is enabled on the next start).
    pub pending: bool,
}

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct Datapacks {
    pub running: bool,
    pub folder: String,
    pub packs: Vec<Datapack>,
    /// Another world's folder: the server doesn't load these (only the main world's).
    pub inactive: bool,
}

/// Datapacks turned on or off while the server runs: `level.dat` only shows it after the next save.
type Overrides = std::collections::HashMap<uuid::Uuid, Vec<(String, bool, std::time::Instant)>>;
static PACK_OVERRIDES: std::sync::LazyLock<parking_lot::Mutex<Overrides>> = std::sync::LazyLock::new(Default::default);
const OVERRIDE_TTL: std::time::Duration = std::time::Duration::from_secs(15 * 60);

fn pack_kind(id: &str) -> &'static str {
    if id.starts_with("file/") {
        "file"
    } else if id == "vanilla" {
        "builtin"
    } else {
        "feature"
    }
}

fn string_list(c: Option<&Compound>, key: &str) -> Vec<String> {
    c.and_then(|c| c.get_list(key)).map(|l| l.iter().filter_map(|t| t.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

pub async fn datapacks(ctx: &Ctx) -> anyhow::Result<Datapacks> {
    let (worlds, _) = discover(ctx).await?;
    let fs: &dyn ServerFs = &ctx.fs;
    let level = worlds.level.clone();
    let folder = fs::join(&[&level, "datapacks"]);
    let root = read_nbt(fs, &fs::join(&[&level, "level.dat"])).await?;
    let packs_tag = root.as_ref().and_then(|(r, _)| r.get_compound("Data")).and_then(|d| d.get_compound("DataPacks"));
    let enabled = string_list(packs_tag, "Enabled");
    let disabled = string_list(packs_tag, "Disabled");
    let files = fs.list(&folder).await?.unwrap_or_default();
    let mut packs: Vec<Datapack> = Vec::new();
    for (id, on) in enabled.iter().map(|i| (i, true)).chain(disabled.iter().map(|i| (i, false))) {
        let file = id.strip_prefix("file/").map(str::to_string);
        let on_disk = file.as_ref().and_then(|f| files.iter().find(|e| &e.name == f));
        // removed from the folder; the game forgets it at the next start
        if file.is_some() && on_disk.is_none() {
            continue;
        }
        let size = on_disk.filter(|e| !e.directory).map(|e| e.size);
        packs.push(Datapack { id: id.clone(), enabled: on, kind: pack_kind(id), file, size, pending: false });
    }
    for e in &files {
        let id = format!("file/{}", e.name);
        let is_pack = e.directory || e.name.to_lowercase().ends_with(".zip");
        if is_pack && !packs.iter().any(|p| p.id == id) {
            packs.push(Datapack { id, enabled: true, kind: "file", file: Some(e.name.clone()), size: (!e.directory).then_some(e.size), pending: true });
        }
    }
    {
        let mut overrides = PACK_OVERRIDES.lock();
        if worlds.running {
            if let Some(list) = overrides.get_mut(&ctx.uuid()) {
                list.retain(|(_, _, at)| at.elapsed() < OVERRIDE_TTL);
                for (id, on, _) in list.iter() {
                    if let Some(p) = packs.iter_mut().find(|p| &p.id == id) {
                        p.enabled = *on;
                    }
                }
            }
        } else {
            // stopped: level.dat is up to date
            overrides.remove(&ctx.uuid());
        }
    }
    Ok(Datapacks { running: worlds.running, folder, packs, inactive: false })
}

/// The datapacks folder of another world group (extra Bukkit worlds keep their own level folder;
/// imported maps often bring packs there). `None` for the main group or a group without a level
/// folder of its own.
async fn group_pack_folder(ctx: &Ctx, group: &str) -> anyhow::Result<Option<(Worlds, Option<String>)>> {
    let (worlds, _) = discover(ctx).await?;
    let g = worlds.groups.iter().find(|g| g.id == group).ok_or_else(|| anyhow::anyhow!("unknown world {group}"))?;
    if g.main {
        return Ok(None);
    }
    let level = g.worlds.iter().map(|w| w.world_folder.clone()).find(|f| *f != worlds.level && !f.starts_with(&format!("{}/", worlds.level)));
    Ok(Some((worlds.clone(), level.map(|l| fs::join(&[&l, "datapacks"])))))
}

/// Datapacks of `group`: the main world's (loaded) or another world's folder (not loaded).
pub async fn group_datapacks(ctx: &Ctx, group: Option<&str>) -> anyhow::Result<Datapacks> {
    let Some(group) = group else { return datapacks(ctx).await };
    let Some((worlds, folder)) = group_pack_folder(ctx, group).await? else { return datapacks(ctx).await };
    // a dimension of the main level (26.x): it has the main world's datapacks
    let Some(folder) = folder else { return Ok(Datapacks { running: worlds.running, folder: String::new(), packs: Vec::new(), inactive: true }) };
    let fs: &dyn ServerFs = &ctx.fs;
    let packs = fs
        .list(&folder)
        .await?
        .unwrap_or_default()
        .into_iter()
        .filter(|e| e.directory || e.name.to_lowercase().ends_with(".zip"))
        .map(|e| Datapack {
            id: format!("file/{}", e.name),
            enabled: false,
            kind: "file",
            size: (!e.directory).then_some(e.size),
            file: Some(e.name),
            pending: false,
        })
        .collect();
    Ok(Datapacks { running: worlds.running, folder, packs, inactive: true })
}

/// Another world's datapack: moved into the main world's folder (loaded at the next start) or removed.
pub async fn group_datapack_action(ctx: &Ctx, group: &str, id: &str, action: &str) -> anyhow::Result<()> {
    let (worlds, folder) = group_pack_folder(ctx, group)
        .await?
        .and_then(|(w, f)| f.map(|f| (w, f)))
        .ok_or_else(|| anyhow::anyhow!("this world uses the main world's datapacks"))?;
    let name = id.strip_prefix("file/").filter(|n| !n.is_empty() && !n.contains(['/', '\\']) && *n != "..").ok_or_else(|| anyhow::anyhow!("invalid datapack"))?;
    let fs: &dyn ServerFs = &ctx.fs;
    match action {
        "move_to_main" => {
            let main = fs::join(&[&worlds.level, "datapacks"]);
            fs.create_dir(&main).await.ok();
            fs.rename("", &fs::join(&[&folder, name]), &fs::join(&[&main, name]))
                .await
                .map_err(|_| anyhow::anyhow!("the main world has a datapack named {name} already"))
        }
        "remove" => fs.delete(&folder, &[name.to_string()]).await,
        _ => anyhow::bail!("unknown action"),
    }
}

#[derive(Deserialize, Clone, Debug, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PackAction {
    Enable,
    Disable,
    Remove,
}

pub async fn datapack_action(ctx: &Ctx, id: &str, action: PackAction) -> anyhow::Result<()> {
    if id.is_empty() || id.len() > 255 || id.contains(['"', '\n', '\r', '\\']) || id.contains("..") {
        anyhow::bail!("invalid datapack");
    }
    if id == "vanilla" && !matches!(action, PackAction::Enable) {
        anyhow::bail!("the vanilla datapack can't be turned off");
    }
    let state = datapacks(ctx).await?;
    let pack = state.packs.iter().find(|p| p.id == id).ok_or_else(|| anyhow::anyhow!("unknown datapack"))?;
    let fs: &dyn ServerFs = &ctx.fs;
    let level = state.folder.trim_end_matches("/datapacks").to_string();
    let enable = matches!(action, PackAction::Enable);
    if state.running {
        if !pack.pending && pack.enabled != enable {
            if ctx.bridge_optional("world.datapack", json!({ "id": id, "enable": enable })).await?.is_none() {
                ctx.console(vec![format!("datapack {} \"{id}\"", if enable { "enable" } else { "disable" })]).await?;
            }
            let mut overrides = PACK_OVERRIDES.lock();
            let list = overrides.entry(ctx.uuid()).or_default();
            list.retain(|(p, _, _)| p != id);
            list.push((id.to_string(), enable, std::time::Instant::now()));
        }
    } else if !pack.pending {
        let path = fs::join(&[&level, "level.dat"]);
        let (mut root, compression) = read_nbt(fs, &path).await?.ok_or_else(|| anyhow::anyhow!("level.dat not found"))?;
        let Some(Tag::Compound(data)) = root.get_mut("Data") else { anyhow::bail!("level.dat has no Data") };
        if !matches!(data.get("DataPacks"), Some(Tag::Compound(_))) {
            data.insert("DataPacks".into(), Tag::Compound(Compound::new()));
        }
        let Some(Tag::Compound(packs)) = data.get_mut("DataPacks") else { unreachable!() };
        for key in ["Enabled", "Disabled"] {
            if let Some(Tag::List(list)) = packs.get_mut(key) {
                list.retain(|t| t.as_str() != Some(id));
            }
        }
        if !matches!(action, PackAction::Remove) {
            let key = if enable { "Enabled" } else { "Disabled" };
            match packs.get_mut(key) {
                Some(Tag::List(list)) => list.push(Tag::String(id.to_string())),
                _ => {
                    packs.insert(key.into(), Tag::List(vec![Tag::String(id.to_string())]));
                }
            }
        }
        fs.write(&path, nbt::write_root("", &root, compression)?).await?;
    }
    if matches!(action, PackAction::Remove) {
        let file = pack.file.as_ref().ok_or_else(|| anyhow::anyhow!("only datapacks from the datapacks folder can be removed"))?;
        fs.delete(&state.folder, std::slice::from_ref(file)).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extra_worlds() {
        assert_eq!(extra_world("minecraft:challengeworld", true), Some("challengeworld"));
        assert_eq!(extra_world("minecraft:challengeworld", false), None);
        assert_eq!(extra_world("minecraft:the_nether", true), None);
        assert_eq!(extra_world("bukkit:creative_nether", false), Some("creative_nether"));
        assert_eq!(environment("minecraft:creative_the_end", true), "end");
        assert_eq!(environment("mypack:mining", false), "custom");
    }

    #[test]
    fn rules_by_either_name() {
        assert_eq!(find_rule("doDaylightCycle").and_then(|d| d.id), Some("advance_time"));
        assert_eq!(find_rule("minecraft:keep_inventory").and_then(|d| d.legacy), Some("keepInventory"));
        let raids = find_rule("raids").unwrap();
        assert!(raids.inverted);
        assert_eq!(raids.default_value(RuleStore::Legacy), "false");
        assert_eq!(raids.default_value(RuleStore::SavedData), "true");
    }
}
