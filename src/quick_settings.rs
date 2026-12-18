//! Quick settings: the commonly changed `server.properties` keys and game rules. On Pumpkin the
//! same keys are read from and written to `pumpkin.toml` (see [`crate::pumpkin`]).
//!
//! Properties are edited in place (comments and order stay). Game rules live in different places
//! per version: `level.dat` `Data.GameRules` (strings, camelCase names) up to 1.21.10, `level.dat`
//! `Data.game_rules` (typed, `minecraft:snake_case`) in 1.21.11, and `data/minecraft/game_rules.dat`
//! (typed, only non-defaults) since 26.1. While the server runs, changes go through console commands
//! where the game has one; the rest needs a restart.

use crate::{
    ctx::Ctx,
    mc::fs::ServerFs,
    nbt::{self, Compound, CompoundExt, Tag},
};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Clone, Copy, Debug, utoipa::ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Kind {
    Bool,
    Int { min: i64, max: i64 },
    Choice { options: &'static [&'static str] },
    Text { max: usize },
}

const DIFFICULTIES: &[&str] = &["peaceful", "easy", "normal", "hard"];
const GAMEMODES: &[&str] = &["survival", "creative", "adventure", "spectator"];

/// Properties offered when they appear in the server's file (versions add and remove keys).
const PROPERTIES: &[(&str, Kind)] = &[
    ("motd", Kind::Text { max: 512 }),
    ("difficulty", Kind::Choice { options: DIFFICULTIES }),
    ("gamemode", Kind::Choice { options: GAMEMODES }),
    ("force-gamemode", Kind::Bool),
    ("hardcore", Kind::Bool),
    ("pvp", Kind::Bool),
    ("max-players", Kind::Int { min: 1, max: 100_000 }),
    ("view-distance", Kind::Int { min: 2, max: 32 }),
    ("simulation-distance", Kind::Int { min: 2, max: 32 }),
    ("white-list", Kind::Bool),
    ("enforce-whitelist", Kind::Bool),
    ("online-mode", Kind::Bool),
    ("allow-flight", Kind::Bool),
    ("spawn-protection", Kind::Int { min: 0, max: 10_000 }),
    ("allow-nether", Kind::Bool),
    ("spawn-monsters", Kind::Bool),
    ("spawn-animals", Kind::Bool),
    ("spawn-npcs", Kind::Bool),
    ("enable-command-block", Kind::Bool),
    ("player-idle-timeout", Kind::Int { min: 0, max: 1_000_000 }),
];

struct RuleDef {
    /// 1.21.11+ id (without namespace).
    id: Option<&'static str>,
    /// Up to 1.21.10.
    legacy: Option<&'static str>,
    kind: Kind,
    default: i64,
}

const fn rule(id: Option<&'static str>, legacy: Option<&'static str>, kind: Kind, default: i64) -> RuleDef {
    RuleDef { id, legacy, kind, default }
}

const B: Kind = Kind::Bool;

const RULES: &[RuleDef] = &[
    rule(Some("keep_inventory"), Some("keepInventory"), B, 0),
    rule(Some("advance_time"), Some("doDaylightCycle"), B, 1),
    rule(Some("advance_weather"), Some("doWeatherCycle"), B, 1),
    rule(Some("spawn_mobs"), Some("doMobSpawning"), B, 1),
    rule(Some("mob_griefing"), Some("mobGriefing"), B, 1),
    rule(None, Some("doFireTick"), B, 1),
    rule(Some("fire_spread_radius_around_player"), None, Kind::Int { min: -1, max: 1024 }, 128),
    rule(Some("pvp"), None, B, 1),
    rule(Some("immediate_respawn"), Some("doImmediateRespawn"), B, 0),
    rule(Some("natural_health_regeneration"), Some("naturalRegeneration"), B, 1),
    rule(Some("fall_damage"), Some("fallDamage"), B, 1),
    rule(Some("spawn_phantoms"), Some("doInsomnia"), B, 1),
    rule(Some("show_death_messages"), Some("showDeathMessages"), B, 1),
    rule(Some("show_advancement_messages"), Some("announceAdvancements"), B, 1),
    rule(Some("locator_bar"), Some("locatorBar"), B, 1),
    rule(Some("players_sleeping_percentage"), Some("playersSleepingPercentage"), Kind::Int { min: 0, max: 100 }, 100),
    rule(Some("random_tick_speed"), Some("randomTickSpeed"), Kind::Int { min: 0, max: 4096 }, 3),
    rule(Some("respawn_radius"), Some("spawnRadius"), Kind::Int { min: 0, max: 128 }, 10),
];

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct Property {
    pub key: String,
    pub kind: Kind,
    pub value: String,
}

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct GameRule {
    /// The name in this world's format (`keep_inventory` or `keepInventory`).
    pub key: String,
    pub kind: Kind,
    /// `true`/`false` or a number.
    pub value: String,
}

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct QuickSettings {
    pub running: bool,
    /// While the server runs: the settings that apply in game at once (the rest after a restart).
    pub live: Option<Vec<String>>,
    pub properties: Vec<Property>,
    pub game_rules: Vec<GameRule>,
    /// Velocity: backend servers and connection order (`properties` are velocity.toml keys then).
    pub proxy: Option<crate::proxy_settings::ProxySettings>,
}

#[derive(Deserialize, Clone, Debug, Default, utoipa::ToSchema)]
pub struct QuickPatch {
    #[serde(default)]
    pub properties: IndexMap<String, String>,
    #[serde(default)]
    pub game_rules: IndexMap<String, String>,
    /// Velocity only.
    #[serde(default, flatten)]
    pub proxy: crate::proxy_settings::ProxyPatch,
}

#[derive(Serialize, Clone, Debug, Default, utoipa::ToSchema)]
pub struct QuickResult {
    /// Applied in game right away.
    pub live: Vec<String>,
    /// Saved; takes effect on the next start.
    pub restart: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum RuleStore {
    /// `Data.GameRules`, string values
    Legacy,
    /// `Data.game_rules`, typed
    LevelDat,
    /// `data/minecraft/game_rules.dat`, typed, defaults omitted
    SavedData,
}

const MAX_NBT: u64 = 16 * 1024 * 1024;

pub(crate) async fn running(ctx: &Ctx) -> bool {
    // Stopping also counts as running so offline file edits aren't overwritten by the final save.
    matches!(ctx.client.get_servers_server(ctx.uuid()).await, Ok(s) if !matches!(s.state, wings_api::ServerState::Offline))
}

fn level_dir(props: &IndexMap<String, String>) -> String {
    props.get("level-name").filter(|s| !s.trim().is_empty()).cloned().unwrap_or_else(|| "world".into())
}

async fn read_nbt(fs: &dyn ServerFs, path: &str) -> anyhow::Result<Option<(Compound, nbt::Compression)>> {
    let Some(bytes) = fs.read(path, MAX_NBT).await? else { return Ok(None) };
    let res = tokio::task::spawn_blocking(move || -> anyhow::Result<(Compound, nbt::Compression)> {
        let compression = nbt::detect_compression(&bytes);
        let (_, root) = nbt::read_root_with_limit(&bytes, MAX_NBT, 64 * 1024 * 1024)?;
        Ok((root, compression))
    })
    .await??;
    Ok(Some(res))
}

/// Where this world keeps its game rules, and their current values by the world's names.
async fn load_rules(fs: &dyn ServerFs, level: &str) -> anyhow::Result<(RuleStore, IndexMap<String, String>)> {
    let level_dat = read_nbt(fs, &format!("{level}/level.dat")).await?;
    let data = level_dat.as_ref().and_then(|(r, _)| r.get_compound("Data"));
    if let Some(rules) = data.and_then(|d| d.get_compound("GameRules")) {
        let values = rules.iter().filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string()))).collect();
        return Ok((RuleStore::Legacy, values));
    }
    let typed = |c: &Compound| -> IndexMap<String, String> {
        c.iter()
            .map(|(k, v)| {
                let key = k.trim_start_matches("minecraft:").to_string();
                let value = match v {
                    Tag::Byte(b) => if *b != 0 { "true".into() } else { "false".into() },
                    other => other.as_i64().map(|n| n.to_string()).unwrap_or_default(),
                };
                (key, value)
            })
            .collect()
    };
    if let Some(rules) = data.and_then(|d| d.get_compound("game_rules")) {
        return Ok((RuleStore::LevelDat, typed(rules)));
    }
    let saved = read_nbt(fs, &format!("{level}/data/minecraft/game_rules.dat")).await?;
    let values = saved.as_ref().and_then(|(r, _)| r.get_compound("data")).map(typed).unwrap_or_default();
    Ok((RuleStore::SavedData, values))
}

fn rule_name(def: &RuleDef, store: RuleStore) -> Option<&'static str> {
    match store {
        RuleStore::Legacy => def.legacy,
        _ => def.id,
    }
}

fn default_value(def: &RuleDef) -> String {
    match def.kind {
        Kind::Bool => (def.default != 0).to_string(),
        _ => def.default.to_string(),
    }
}

async fn is_velocity(ctx: &Ctx) -> bool {
    ctx.info(false).await.is_ok_and(|i| i.is_proxy && i.software.as_deref().is_some_and(|s| s.starts_with("VELOCITY")))
}

async fn is_bungee(ctx: &Ctx) -> bool {
    ctx.info(false).await.is_ok_and(|i| i.is_proxy && i.plugin_platform == crate::detect::PluginPlatform::Bungee)
}

/// Before 1.14 `server.properties` keeps difficulty and game mode as numbers.
fn numbered(key: &str) -> Option<&'static [&'static str]> {
    match key {
        "difficulty" => Some(DIFFICULTIES),
        "gamemode" => Some(GAMEMODES),
        _ => None,
    }
}

/// "1" → "easy" for the numbered keys.
fn by_name(key: &str, value: &str) -> String {
    match (numbered(key), value.trim().parse::<usize>()) {
        (Some(names), Ok(n)) if n < names.len() => names[n].to_string(),
        _ => value.to_string(),
    }
}

/// The value as the file writes it: a number where the file already uses numbers.
fn as_file_value(key: &str, value: &str, current: Option<&String>) -> String {
    match numbered(key) {
        Some(names) if current.is_some_and(|c| c.trim().parse::<usize>().is_ok()) => {
            names.iter().position(|n| *n == value).map(|i| i.to_string()).unwrap_or_else(|| value.to_string())
        }
        _ => value.to_string(),
    }
}

pub async fn read(ctx: &Ctx) -> anyhow::Result<QuickSettings> {
    if is_velocity(ctx).await {
        let (properties, proxy) = crate::proxy_settings::read(ctx).await?;
        return Ok(QuickSettings { running: running(ctx).await, live: None, properties, game_rules: Vec::new(), proxy: Some(proxy) });
    }
    if is_bungee(ctx).await {
        let (properties, proxy) = crate::bungee_settings::read(ctx).await?;
        return Ok(QuickSettings { running: running(ctx).await, live: None, properties, game_rules: Vec::new(), proxy: Some(proxy) });
    }
    let fs: &dyn ServerFs = &ctx.fs;
    let settings = crate::pumpkin::Settings::load(fs).await?;
    let props = settings.map();
    let properties = PROPERTIES
        .iter()
        .filter_map(|(key, kind)| props.get(*key).map(|v| Property { key: key.to_string(), kind: *kind, value: by_name(key, v) }))
        .collect();

    let (store, values) = load_rules(fs, &level_dir(&props)).await.unwrap_or((RuleStore::SavedData, IndexMap::new()));
    let game_rules = RULES
        .iter()
        .filter_map(|def| {
            let name = rule_name(def, store)?;
            // legacy worlds list every rule they know; typed level.dat too; 26.x stores only changes
            let value = match values.get(name) {
                Some(v) => v.clone(),
                None if store == RuleStore::SavedData => default_value(def),
                None => return None,
            };
            Some(GameRule { key: name.to_string(), kind: def.kind, value })
        })
        .collect();
    let is_running = running(ctx).await;
    let live = if is_running { Some(live_keys(ctx).await.iter().map(|k| k.to_string()).collect()) } else { None };
    Ok(QuickSettings { running: is_running, live, properties, game_rules, proxy: None })
}

/// What the helper plugin applies through the Bukkit API (some only on Paper, then the save says so).
const LIVE_BUKKIT: &[&str] = &[
    "difficulty", "gamemode", "white-list", "enforce-whitelist", "pvp", "spawn-protection", "spawn-monsters", "spawn-animals",
    "player-idle-timeout", "max-players", "motd", "hardcore", "view-distance", "simulation-distance",
];
/// What the helper mod applies through the game.
const LIVE_MOD: &[&str] = &["difficulty", "gamemode", "white-list", "enforce-whitelist", "motd", "view-distance", "simulation-distance", "player-idle-timeout", "pvp"];
/// What console commands apply without a helper ([`live_command`]).
const LIVE_CONSOLE: &[&str] = &["difficulty", "gamemode", "white-list"];

/// The settings a running server takes over at once, with the helper it has (or the console).
async fn live_keys(ctx: &Ctx) -> &'static [&'static str] {
    use crate::detect::PluginPlatform;
    match ctx.info(false).await {
        Ok(info) if info.plugin.is_some() => match info.plugin_platform {
            PluginPlatform::Bukkit => LIVE_BUKKIT,
            PluginPlatform::Fabric | PluginPlatform::Forge | PluginPlatform::NeoForge => LIVE_MOD,
            _ => LIVE_CONSOLE,
        },
        _ => LIVE_CONSOLE,
    }
}

pub fn validate(kind: Kind, value: &str) -> anyhow::Result<String> {
    Ok(match kind {
        Kind::Bool => match value {
            "true" | "false" => value.to_string(),
            _ => anyhow::bail!("expected true or false"),
        },
        Kind::Int { min, max } => {
            let n: i64 = value.trim().parse().map_err(|_| anyhow::anyhow!("expected a number"))?;
            if n < min || n > max {
                anyhow::bail!("must be between {min} and {max}");
            }
            n.to_string()
        }
        Kind::Choice { options } => {
            if !options.contains(&value) {
                anyhow::bail!("must be one of {}", options.join(", "));
            }
            value.to_string()
        }
        Kind::Text { max } => {
            // the MOTD may have a second line
            if value.chars().count() > max || value.contains(['\r', '\0']) || value.matches('\n').count() > 1 {
                anyhow::bail!("at most {max} characters on up to two lines");
            }
            value.to_string()
        }
    })
}

/// Escapes a value the way Java's `Properties.store` does (non-ASCII as `\uXXXX`).
fn escape_property(v: &str) -> String {
    let mut out = String::new();
    for (i, c) in v.chars().enumerate() {
        match c {
            '\\' => out.push_str("\\\\"),
            ' ' if i == 0 => out.push_str("\\ "),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '#' | '!' | '=' | ':' => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || (c as u32) > 0x7e => {
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{unit:04X}"));
                }
            }
            c => out.push(c),
        }
    }
    out
}

/// Replaces `key=value` lines in place (appending missing keys), keeping everything else.
pub(crate) fn set_properties(text: &str, changes: &IndexMap<String, String>) -> String {
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<String> = text
        .lines()
        .map(|line| {
            let trimmed = line.trim_start();
            if trimmed.starts_with('#') || trimmed.starts_with('!') {
                return line.to_string();
            }
            let key = trimmed.split(['=', ':']).next().unwrap_or("").trim();
            match changes.get(key) {
                Some(v) => {
                    seen.insert(key.to_string());
                    format!("{key}={}", escape_property(v))
                }
                None => line.to_string(),
            }
        })
        .collect();
    for (k, v) in changes {
        if !seen.contains(k) {
            out.push(format!("{k}={}", escape_property(v)));
        }
    }
    let mut s = out.join("\n");
    s.push('\n');
    s
}

/// Console command that applies a property change in a running game, if there is one.
fn live_command(key: &str, value: &str) -> Option<String> {
    match key {
        "difficulty" => Some(format!("difficulty {value}")),
        "gamemode" => Some(format!("defaultgamemode {value}")),
        "white-list" => Some(format!("whitelist {}", if value == "true" { "on" } else { "off" })),
        _ => None,
    }
}

pub async fn write(ctx: &Ctx, patch: &QuickPatch) -> anyhow::Result<QuickResult> {
    let fs: &dyn ServerFs = &ctx.fs;
    let is_running = running(ctx).await;
    if is_velocity(ctx).await {
        return crate::proxy_settings::write(ctx, &patch.properties, &patch.proxy, is_running).await;
    }
    if is_bungee(ctx).await {
        return crate::bungee_settings::write(ctx, &patch.properties, &patch.proxy, is_running).await;
    }
    let mut result = QuickResult::default();
    let mut commands = Vec::new();

    let settings = crate::pumpkin::Settings::load(fs).await?;
    let props = settings.map();

    if !patch.properties.is_empty() {
        let mut changes = IndexMap::new();
        for (key, value) in &patch.properties {
            let (_, kind) = PROPERTIES.iter().find(|(k, _)| k == key).ok_or_else(|| anyhow::anyhow!("{key}: not a quick setting"))?;
            let value = validate(*kind, value).map_err(|e| anyhow::anyhow!("{key}: {e}"))?;
            if props.get(key).map(|v| by_name(key, v)).as_ref() == Some(&value) {
                continue;
            }
            changes.insert(key.clone(), value);
        }
        if is_running && !changes.is_empty() {
            // the helper applies what the Bukkit API can change live; else the few vanilla commands
            let live: Option<Vec<String>> = ctx
                .bridge_optional("server.settings", serde_json::json!({ "properties": changes }))
                .await?
                .map(|r| r["live"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default());
            for (key, value) in &changes {
                match &live {
                    Some(live) if live.contains(key) => result.live.push(key.clone()),
                    Some(_) => result.restart.push(key.clone()),
                    None => match live_command(key, value) {
                        Some(cmd) => {
                            commands.push(cmd);
                            result.live.push(key.clone());
                        }
                        None => result.restart.push(key.clone()),
                    },
                }
            }
        }
        if !changes.is_empty() {
            let file: IndexMap<String, String> = changes.iter().map(|(k, v)| (k.clone(), as_file_value(k, v, props.get(k)))).collect();
            settings.save(fs, &file).await?;
            ctx.invalidate();
        }
    }

    if !patch.game_rules.is_empty() {
        let level = level_dir(&props);
        let (store, _) = load_rules(fs, &level).await?;
        let mut typed: Vec<(&'static str, &'static RuleDef, String)> = Vec::new();
        for (key, value) in &patch.game_rules {
            let def = RULES
                .iter()
                .find(|d| rule_name(d, store) == Some(key.as_str()))
                .ok_or_else(|| anyhow::anyhow!("{key}: not a quick game rule"))?;
            let value = validate(def.kind, value).map_err(|e| anyhow::anyhow!("{key}: {e}"))?;
            typed.push((rule_name(def, store).unwrap(), def, value));
        }
        if is_running {
            // the running game would overwrite the files: the helper sets them through the API,
            // else `/gamerule` applies at once
            let rules: serde_json::Map<String, serde_json::Value> = typed.iter().map(|(n, _, v)| (n.to_string(), serde_json::Value::String(v.clone()))).collect();
            if ctx.bridge_optional("world.gamerules.set", serde_json::json!({ "rules": rules })).await?.is_none() {
                for (name, _, value) in &typed {
                    commands.push(format!("gamerule {name} {value}"));
                }
            }
            result.live.extend(typed.iter().map(|(n, _, _)| n.to_string()));
        } else {
            write_rules(fs, &level, store, &typed).await?;
        }
    }

    if !commands.is_empty() {
        ctx.console(commands).await?;
    }
    Ok(result)
}

async fn write_rules(fs: &dyn ServerFs, level: &str, store: RuleStore, rules: &[(&'static str, &RuleDef, String)]) -> anyhow::Result<()> {
    let typed_tag = |def: &RuleDef, value: &str| match def.kind {
        Kind::Bool => Tag::Byte(i8::from(value == "true")),
        _ => Tag::Int(value.parse().unwrap_or(def.default as i32)),
    };
    let level_path = format!("{level}/level.dat");
    match store {
        RuleStore::Legacy | RuleStore::LevelDat => {
            let (mut root, compression) = read_nbt(fs, &level_path).await?.ok_or_else(|| anyhow::anyhow!("level.dat not found"))?;
            let Some(Tag::Compound(data)) = root.get_mut("Data") else { anyhow::bail!("level.dat has no Data") };
            let key = if store == RuleStore::Legacy { "GameRules" } else { "game_rules" };
            let Some(Tag::Compound(target)) = data.get_mut(key) else { anyhow::bail!("level.dat has no game rules") };
            for (name, def, value) in rules {
                if store == RuleStore::Legacy {
                    target.insert(name.to_string(), Tag::String(value.clone()));
                } else {
                    target.insert(format!("minecraft:{name}"), typed_tag(def, value));
                }
            }
            fs.write(&level_path, nbt::write_root("", &root, compression)?).await?;
        }
        RuleStore::SavedData => {
            let path = format!("{level}/data/minecraft/game_rules.dat");
            let (mut root, compression) = match read_nbt(fs, &path).await? {
                Some(r) => r,
                None => {
                    // new file: same shape as the other saved data files, versioned like level.dat
                    let dv = read_nbt(fs, &level_path)
                        .await?
                        .and_then(|(r, _)| r.get_compound("Data").and_then(|d| d.get_i64("DataVersion")))
                        .unwrap_or(4790);
                    let mut root = Compound::new();
                    root.insert("DataVersion".into(), Tag::Int(dv as i32));
                    root.insert("data".into(), Tag::Compound(Compound::new()));
                    fs.create_dir(&format!("{level}/data/minecraft")).await.ok();
                    (root, nbt::Compression::Gzip)
                }
            };
            if !matches!(root.get("data"), Some(Tag::Compound(_))) {
                root.insert("data".into(), Tag::Compound(Compound::new()));
            }
            let Some(Tag::Compound(data)) = root.get_mut("data") else { unreachable!() };
            for (name, def, value) in rules {
                data.insert(format!("minecraft:{name}"), typed_tag(def, value));
            }
            fs.write(&path, nbt::write_root("", &root, compression)?).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn properties_edit_in_place() {
        let text = "#Minecraft server properties\nmotd=A Minecraft Server\ndifficulty=easy\npvp=true\n";
        let mut ch = IndexMap::new();
        ch.insert("difficulty".to_string(), "hard".to_string());
        ch.insert("motd".to_string(), "§aHällo: world".to_string());
        ch.insert("max-players".to_string(), "50".to_string());
        let out = set_properties(text, &ch);
        assert_eq!(
            out,
            "#Minecraft server properties\nmotd=\\u00A7aH\\u00E4llo\\: world\ndifficulty=hard\npvp=true\nmax-players=50\n"
        );
        let parsed = crate::mc::world::parse_properties(&out);
        assert_eq!(parsed["motd"], "§aHällo: world");
    }
}
