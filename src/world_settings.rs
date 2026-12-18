//! World controls on the Quick Settings page: time, weather, world spawn, world border and the
//! server icon.
//!
//! While the server runs, values come from the helper plugin (or the saved files) and changes go
//! through console commands. A stopped server's spawn and border are edited in the files, which
//! moved over the versions:
//!
//! * spawn: `level.dat` `Data.SpawnX/Y/Z` up to 1.21.8, `Data.spawn{pos, yaw, pitch, dimension}` since
//! * border: `level.dat` `Data.Border*` up to 1.21.8, then `world_border.dat` saved data in the
//!   overworld's `data/` folder (`data/minecraft/` and the overworld under `dimensions/` since 26.1)

use crate::{
    ctx::Ctx,
    mc::{
        fs::{self, ServerFs},
        world::{self, WorldLayout},
    },
    nbt::{self, Compound, CompoundExt, Tag},
};
use serde::{Deserialize, Serialize};

const MAX_NBT: u64 = 16 * 1024 * 1024;
const ICON: &str = "server-icon.png";

#[derive(Serialize, Clone, Debug, Default, utoipa::ToSchema)]
pub struct Spawn {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, utoipa::ToSchema)]
pub struct Border {
    pub center_x: f64,
    pub center_z: f64,
    pub size: f64,
    pub damage_per_block: f64,
    pub safe_zone: f64,
    pub warning_blocks: i32,
    pub warning_time: i32,
}

#[derive(Serialize, Clone, Debug, Default, utoipa::ToSchema)]
pub struct WorldState {
    pub running: bool,
    /// `live` (helper plugin) or `files` (last save)
    pub source: &'static str,
    /// Time of day in ticks (0 = sunrise, 6000 = noon, 18000 = midnight).
    pub time: Option<i64>,
    /// Days passed (the moon phase), from the saved world.
    pub day: Option<i64>,
    /// `clear`, `rain` or `thunder`
    pub weather: Option<String>,
    pub spawn: Option<Spawn>,
    pub border: Option<Border>,
    pub icon: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, utoipa::ToSchema)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum WorldAction {
    /// `day`, `noon`, `night`, `midnight` or ticks (0–23999).
    Time { value: String },
    /// `clear`, `rain` or `thunder`.
    Weather { value: String },
    Spawn { x: i32, y: i32, z: i32 },
    Border {
        center_x: Option<f64>,
        center_z: Option<f64>,
        size: Option<f64>,
        /// Grow or shrink over this many seconds.
        seconds: Option<u32>,
        damage_per_block: Option<f64>,
        safe_zone: Option<f64>,
        warning_blocks: Option<i32>,
        warning_time: Option<i32>,
    },
}

impl WorldAction {
    pub fn validate(&self) -> Result<(), String> {
        let finite = |v: Option<f64>, min: f64, max: f64, name: &str| match v {
            Some(v) if !v.is_finite() || v < min || v > max => Err(format!("{name}: must be between {min} and {max}")),
            _ => Ok(()),
        };
        match self {
            WorldAction::Time { value } => match value.as_str() {
                "day" | "noon" | "night" | "midnight" => Ok(()),
                v => match v.parse::<i64>() {
                    Ok(n) if (0..24000).contains(&n) => Ok(()),
                    _ => Err("time: day, noon, night, midnight or 0–23999".into()),
                },
            },
            WorldAction::Weather { value } => match value.as_str() {
                "clear" | "rain" | "thunder" => Ok(()),
                _ => Err("weather: clear, rain or thunder".into()),
            },
            WorldAction::Spawn { x, y, z } => {
                if x.abs() > 30_000_000 || z.abs() > 30_000_000 || !(-2048..=2048).contains(y) {
                    return Err("spawn: outside the world".into());
                }
                Ok(())
            }
            WorldAction::Border {
                center_x,
                center_z,
                size,
                seconds,
                damage_per_block,
                safe_zone,
                warning_blocks,
                warning_time,
            } => {
                finite(*center_x, -29_999_984.0, 29_999_984.0, "center_x")?;
                finite(*center_z, -29_999_984.0, 29_999_984.0, "center_z")?;
                finite(*size, 1.0, 59_999_968.0, "size")?;
                finite(*damage_per_block, 0.0, 1_000_000.0, "damage_per_block")?;
                finite(*safe_zone, 0.0, 59_999_968.0, "safe_zone")?;
                if seconds.is_some_and(|s| s > 31_536_000) {
                    return Err("seconds: at most a year".into());
                }
                if warning_blocks.is_some_and(|w| !(0..=59_999_968).contains(&w)) || warning_time.is_some_and(|w| !(0..=1_000_000).contains(&w)) {
                    return Err("warning: out of range".into());
                }
                Ok(())
            }
        }
    }
}

#[derive(Serialize, Clone, Debug, Default, utoipa::ToSchema)]
pub struct WorldResult {
    /// Applied in game right away (otherwise written to the stopped server's files).
    pub live: bool,
}

async fn read_nbt(fs: &dyn ServerFs, path: &str) -> Option<(Compound, nbt::Compression)> {
    let bytes = fs.read(path, MAX_NBT).await.ok()??;
    tokio::task::spawn_blocking(move || {
        let compression = nbt::detect_compression(&bytes);
        let (_, root) = nbt::read_root_with_limit(&bytes, 16 * 1024 * 1024, 64 * 1024 * 1024).ok()?;
        Some((root, compression))
    })
    .await
    .ok()
    .flatten()
}

async fn encode_nbt(root: Compound, compression: nbt::Compression) -> anyhow::Result<Vec<u8>> {
    tokio::task::spawn_blocking(move || nbt::write_root("", &root, compression)).await?
}

/// Where the overworld's saved data (`world_border.dat`, ...) may live, most specific first.
fn data_files(layout: &WorldLayout, name: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(d) = layout.dimension("minecraft:overworld") {
        out.push(fs::join(&[&d.path, "data", "minecraft", name]));
        out.push(fs::join(&[&d.path, "data", name]));
    }
    out.push(fs::join(&[&layout.level_name, "data", "minecraft", name]));
    out.push(fs::join(&[&layout.level_name, "data", name]));
    out.dedup();
    out
}

fn border_from_saved(data: &Compound) -> Border {
    let f = |k: &str, d: f64| data.get_f64(k).unwrap_or(d);
    Border {
        center_x: f("center_x", 0.0),
        center_z: f("center_z", 0.0),
        size: f("size", 59_999_968.0),
        damage_per_block: f("damage_per_block", 0.2),
        safe_zone: f("safe_zone", 5.0),
        warning_blocks: data.get_i64("warning_blocks").unwrap_or(5) as i32,
        warning_time: data.get_i64("warning_time").unwrap_or(15) as i32,
    }
}

fn border_from_level(data: &Compound) -> Option<Border> {
    Some(Border {
        center_x: data.get_f64("BorderCenterX").unwrap_or(0.0),
        center_z: data.get_f64("BorderCenterZ").unwrap_or(0.0),
        size: data.get_f64("BorderSize")?,
        damage_per_block: data.get_f64("BorderDamagePerBlock").unwrap_or(0.2),
        safe_zone: data.get_f64("BorderSafeZone").unwrap_or(5.0),
        warning_blocks: data.get_f64("BorderWarningBlocks").unwrap_or(5.0) as i32,
        warning_time: data.get_f64("BorderWarningTime").unwrap_or(15.0) as i32,
    })
}

pub(crate) fn spawn_from_level(data: &Compound) -> Option<Spawn> {
    if let Some(Tag::IntArray(pos)) = data.get_compound("spawn").and_then(|s| s.get("pos"))
        && pos.len() == 3
    {
        return Some(Spawn { x: pos[0], y: pos[1], z: pos[2] });
    }
    Some(Spawn {
        x: data.get_i64("SpawnX")? as i32,
        y: data.get_i64("SpawnY")? as i32,
        z: data.get_i64("SpawnZ")? as i32,
    })
}

/// The world as saved on disk.
async fn from_files(fs: &dyn ServerFs, layout: &WorldLayout) -> WorldState {
    let level = read_nbt(fs, &fs::join(&[&layout.level_name, "level.dat"])).await;
    let data = level.as_ref().and_then(|(r, _)| r.get_compound("Data"));
    let mut state = WorldState { source: "files", ..Default::default() };
    if let Some(d) = data {
        state.spawn = spawn_from_level(d);
        state.border = border_from_level(d);
        state.time = d.get_i64("DayTime").map(|t| t.rem_euclid(24000));
        state.day = d.get_i64("DayTime").map(|t| t.div_euclid(24000));
        if let Some(raining) = d.get_bool("raining") {
            state.weather = Some(weather_name(raining, d.get_bool("thundering").unwrap_or(false)).into());
        }
    }
    if state.border.is_none() {
        for path in data_files(layout, "world_border.dat") {
            if let Some((root, _)) = read_nbt(fs, &path).await {
                state.border = root.get_compound("data").map(border_from_saved);
                break;
            }
        }
    }
    if state.weather.is_none() {
        for path in data_files(layout, "weather.dat") {
            if let Some((root, _)) = read_nbt(fs, &path).await
                && let Some(w) = root.get_compound("data")
            {
                state.weather = Some(weather_name(w.get_bool("raining").unwrap_or(false), w.get_bool("thundering").unwrap_or(false)).into());
                break;
            }
        }
    }
    if state.time.is_none() {
        for path in data_files(layout, "world_clocks.dat") {
            if let Some((root, _)) = read_nbt(fs, &path).await
                && let Some(ticks) = root.get_compound("data").and_then(|d| d.get_compound("minecraft:overworld")).and_then(|c| c.get_i64("total_ticks"))
            {
                state.time = Some(ticks.rem_euclid(24000));
                state.day = Some(ticks.div_euclid(24000));
                break;
            }
        }
    }
    state
}

fn weather_name(raining: bool, thundering: bool) -> &'static str {
    match (raining, thundering) {
        (_, true) => "thunder",
        (true, false) => "rain",
        _ => "clear",
    }
}

pub async fn running(ctx: &Ctx) -> bool {
    crate::quick_settings::running(ctx).await
}

pub async fn read(ctx: &Ctx) -> anyhow::Result<WorldState> {
    let fs: &dyn ServerFs = &ctx.fs;
    let icon = fs.list("").await?.unwrap_or_default().iter().any(|e| !e.directory && e.name == ICON);
    let is_running = running(ctx).await;
    let layout = ctx.layout().await.ok();
    let mut state = match &layout {
        Some(l) => from_files(fs, l).await,
        None => WorldState { source: "files", ..Default::default() },
    };
    state.icon = icon;
    state.running = is_running;
    if is_running
        && let Ok(info) = ctx.bridge("info", serde_json::json!({})).await
        && let Some(w) = info["worlds"].as_array().and_then(|w| w.first())
    {
        state.source = "live";
        state.time = w["time"].as_i64().map(|t| t.rem_euclid(24000)).or(state.time);
        if let Some(storm) = w["storm"].as_bool() {
            state.weather = Some(weather_name(storm, w["thunder"].as_bool().unwrap_or(false)).into());
        }
        if let Some(pos) = w["spawn"].as_array().filter(|p| p.len() == 3) {
            let c = |i: usize| pos[i].as_f64().unwrap_or(0.0).floor() as i32;
            state.spawn = Some(Spawn { x: c(0), y: c(1), z: c(2) });
        }
        // plugin 0.3+
        if let Ok(border) = serde_json::from_value::<Border>(w["border"].clone()) {
            state.border = Some(border);
        }
    }
    Ok(state)
}

fn num(v: f64) -> String {
    if v.fract() == 0.0 { format!("{}", v as i64) } else { format!("{v}") }
}

/// A coordinate with a decimal point: the game moves whole numbers to the block's center.
fn coord(v: f64) -> String {
    format!("{v:?}")
}

pub async fn apply(ctx: &Ctx, action: &WorldAction) -> anyhow::Result<WorldResult> {
    if running(ctx).await {
        // the helper changes the main world through the API
        if ctx.bridge_optional("world.settings", serde_json::json!({ "action": action })).await?.is_some() {
            return Ok(WorldResult { live: true });
        }
        // 1.21.11+ (maybe a bit earlier) reads durations as ticks unless they carry a unit
        let time_unit = ctx.info(false).await.ok().and_then(|i| i.data_version).is_some_and(|dv| dv >= 4671);
        let mut commands = Vec::new();
        match action {
            WorldAction::Time { value } => commands.push(format!("time set {value}")),
            WorldAction::Weather { value } => commands.push(format!("weather {value}")),
            WorldAction::Spawn { x, y, z } => commands.push(format!("setworldspawn {x} {y} {z}")),
            WorldAction::Border { center_x, center_z, size, seconds, damage_per_block, safe_zone, warning_blocks, warning_time } => {
                if center_x.is_some() || center_z.is_some() {
                    let current = read(ctx).await.ok().and_then(|s| s.border).unwrap_or_default();
                    commands.push(format!(
                        "worldborder center {} {}",
                        coord(center_x.unwrap_or(current.center_x)),
                        coord(center_z.unwrap_or(current.center_z))
                    ));
                }
                if let Some(size) = size {
                    match seconds {
                        Some(s) if *s > 0 => commands.push(format!("worldborder set {} {s}{}", num(*size), if time_unit { "s" } else { "" })),
                        _ => commands.push(format!("worldborder set {}", num(*size))),
                    }
                }
                if let Some(d) = damage_per_block {
                    commands.push(format!("worldborder damage amount {}", num(*d)));
                }
                if let Some(b) = safe_zone {
                    commands.push(format!("worldborder damage buffer {}", num(*b)));
                }
                if let Some(w) = warning_blocks {
                    commands.push(format!("worldborder warning distance {w}"));
                }
                if let Some(w) = warning_time {
                    commands.push(format!("worldborder warning time {w}"));
                }
            }
        }
        ctx.console(commands).await?;
        return Ok(WorldResult { live: true });
    }

    let fs: &dyn ServerFs = &ctx.fs;
    let layout = ctx.layout().await?;
    let level_path = fs::join(&[&layout.level_name, "level.dat"]);
    match action {
        WorldAction::Time { .. } | WorldAction::Weather { .. } => {
            anyhow::bail!("start the server to change the time or weather")
        }
        WorldAction::Spawn { x, y, z } => {
            let (mut root, compression) = read_nbt(fs, &level_path).await.ok_or_else(|| anyhow::anyhow!("level.dat not found"))?;
            let Some(Tag::Compound(data)) = root.get_mut("Data") else { anyhow::bail!("level.dat has no Data") };
            if let Some(Tag::Compound(spawn)) = data.get_mut("spawn") {
                spawn.insert("pos".into(), Tag::IntArray(vec![*x, *y, *z]));
            } else {
                data.insert("SpawnX".into(), Tag::Int(*x));
                data.insert("SpawnY".into(), Tag::Int(*y));
                data.insert("SpawnZ".into(), Tag::Int(*z));
            }
            fs.write(&level_path, encode_nbt(root, compression).await?).await?;
        }
        WorldAction::Border { center_x, center_z, size, damage_per_block, safe_zone, warning_blocks, warning_time, .. } => {
            let (mut root, compression) = read_nbt(fs, &level_path).await.ok_or_else(|| anyhow::anyhow!("level.dat not found"))?;
            let in_level = root.get_compound("Data").is_some_and(|d| d.get("BorderSize").is_some());
            if in_level {
                let Some(Tag::Compound(data)) = root.get_mut("Data") else { unreachable!() };
                let mut set = |k: &str, v: Option<f64>| {
                    if let Some(v) = v {
                        data.insert(k.into(), Tag::Double(v));
                    }
                };
                set("BorderCenterX", *center_x);
                set("BorderCenterZ", *center_z);
                set("BorderSize", *size);
                set("BorderSizeLerpTarget", *size);
                set("BorderDamagePerBlock", *damage_per_block);
                set("BorderSafeZone", *safe_zone);
                set("BorderWarningBlocks", warning_blocks.map(f64::from));
                set("BorderWarningTime", warning_time.map(f64::from));
                if size.is_some() {
                    data.insert("BorderSizeLerpTime".into(), Tag::Long(0));
                }
                fs.write(&level_path, encode_nbt(root, compression).await?).await?;
            } else {
                let candidates = data_files(&layout, "world_border.dat");
                let mut found = None;
                for path in &candidates {
                    if let Some(r) = read_nbt(fs, path).await {
                        found = Some((path.clone(), r));
                        break;
                    }
                }
                let (path, (mut border_root, compression)) = match found {
                    Some(f) => f,
                    None => {
                        // a world that never saved one: create it where this layout keeps saved data
                        let dv = root.get_compound("Data").and_then(|d| d.get_i64("DataVersion")).unwrap_or(4671);
                        let path = if layout.kind == world::LayoutKind::Modern { candidates[0].clone() } else { candidates[1].clone() };
                        if let Some((dir, _)) = path.rsplit_once('/') {
                            fs.create_dir(dir).await.ok();
                        }
                        let mut r = Compound::new();
                        r.insert("DataVersion".into(), Tag::Int(dv as i32));
                        r.insert("data".into(), Tag::Compound(Compound::new()));
                        (path, (r, nbt::Compression::Gzip))
                    }
                };
                if !matches!(border_root.get("data"), Some(Tag::Compound(_))) {
                    border_root.insert("data".into(), Tag::Compound(Compound::new()));
                }
                let Some(Tag::Compound(data)) = border_root.get_mut("data") else { unreachable!() };
                let current = border_from_saved(data);
                let size_v = size.unwrap_or(current.size);
                data.insert("center_x".into(), Tag::Double(center_x.unwrap_or(current.center_x)));
                data.insert("center_z".into(), Tag::Double(center_z.unwrap_or(current.center_z)));
                data.insert("size".into(), Tag::Double(size_v));
                data.insert("lerp_target".into(), Tag::Double(size_v));
                data.insert("lerp_time".into(), Tag::Long(0));
                data.insert("damage_per_block".into(), Tag::Double(damage_per_block.unwrap_or(current.damage_per_block)));
                data.insert("safe_zone".into(), Tag::Double(safe_zone.unwrap_or(current.safe_zone)));
                data.insert("warning_blocks".into(), Tag::Int(warning_blocks.unwrap_or(current.warning_blocks)));
                data.insert("warning_time".into(), Tag::Int(warning_time.unwrap_or(current.warning_time)));
                fs.write(&path, encode_nbt(border_root, compression).await?).await?;
            }
        }
    }
    Ok(WorldResult { live: false })
}

pub async fn icon(ctx: &Ctx) -> anyhow::Result<Option<Vec<u8>>> {
    ctx.fs.read(ICON, 1024 * 1024).await
}

/// Saves a server icon: any PNG/JPEG/GIF/WebP the browser sends is scaled to the 64×64 PNG the game
/// expects. Returns whether a restart is needed for players to see it.
pub async fn set_icon(ctx: &Ctx, bytes: Vec<u8>) -> anyhow::Result<bool> {
    let png = tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<u8>> {
        let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
            .map_err(|_| anyhow::anyhow!("the icon must be a PNG image"))?;
        let img = if img.width() != 64 || img.height() != 64 {
            img.resize_exact(64, 64, image::imageops::FilterType::Triangle)
        } else {
            img
        };
        let mut out = std::io::Cursor::new(Vec::new());
        img.to_rgba8().write_to(&mut out, image::ImageFormat::Png)?;
        Ok(out.into_inner())
    })
    .await??;
    ctx.fs.write(ICON, png).await?;
    Ok(running(ctx).await)
}

pub async fn delete_icon(ctx: &Ctx) -> anyhow::Result<bool> {
    let fs: &dyn ServerFs = &ctx.fs;
    if fs.list("").await?.unwrap_or_default().iter().any(|e| !e.directory && e.name == ICON) {
        fs.delete("", &[ICON.to_string()]).await?;
    }
    Ok(running(ctx).await)
}
