//! Item model resolution: turns an item id into a render recipe for the browser (flat sprite layers,
//! a block model to draw isometrically, or a "special" renderer such as shulker boxes and heads).
//!
//! 1.21.4+ resolves through `assets/<ns>/items/<id>.json` (select / condition / range_dispatch /
//! special / composite), evaluated against the stack like the game does in the inventory (custom
//! model data, damage, count, components, block state; hand, use and world state as when nothing is
//! held). Older versions use `models/item/<id>.json` and its `overrides`.

use crate::mc::{
    assets::AssetStack,
    colors,
    model_state::{Holder, ModelState, partial_match, trim_type},
};
use std::cell::Cell;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;

#[derive(Serialize, Clone, Debug, Default, utoipa::ToSchema)]
pub struct TintSource {
    /// `constant`, `dye`, `grass`, `foliage`, `potion`, `firework`, `map_color`, `team`, `custom_model_data`
    pub kind: String,
    /// Default / constant color (0xRRGGBB).
    pub color: i64,
}

#[derive(Serialize, Clone, Debug, Default, utoipa::ToSchema)]
pub struct ResolvedModel {
    /// `flat`, `block`, `special` or `missing`
    pub kind: String,
    /// Sprite layers for flat items (asset paths).
    pub layers: Vec<String>,
    /// Tint per tint index.
    pub tints: Vec<Option<TintSource>>,
    /// Block elements with face textures resolved to asset paths.
    #[schema(value_type = Vec<Object>)]
    pub elements: Vec<Value>,
    /// `display.gui` transform.
    #[schema(value_type = Option<Object>)]
    pub gui: Option<Value>,
    /// `display.thirdperson_righthand` / `thirdperson_lefthand` (the left one falls back to the right,
    /// mirrored, like the game).
    #[schema(value_type = Option<Object>)]
    pub hand: Option<Value>,
    #[schema(value_type = Option<Object>)]
    pub hand_left: Option<Value>,
    /// Special renderer type (`shulker_box`, `chest`, `player_head`, `head`, `shield`, `banner`, ...).
    pub special: Option<String>,
    /// Texture used by the special renderer (asset path).
    pub special_texture: Option<String>,
    pub particle: Option<String>,
    /// The choice depended on who holds the item (compass, clock, dimension, …): ask again with
    /// the holder for items a player holds.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub holder: bool,
}

#[derive(Default)]
pub struct Context {
    pub trim_material: Option<String>,
    /// What the stack carries (custom model data, damage, components, …).
    pub state: ModelState,
    /// The item's id (for vanilla durability defaults).
    pub id: String,
    /// Who holds it, when known.
    pub holder: Option<Holder>,
    /// Where the item is shown (`gui` unless set: `thirdperson_righthand`, `head`, …).
    pub display: Option<String>,
    /// Set when a property that needs the holder was read.
    pub used_holder: Cell<bool>,
}

/// The game's time of day curve (`DimensionType.timeOfDay`): 0 at noon … 0.5 at midnight.
fn time_of_day(day_time: i64) -> f64 {
    let d0 = (day_time as f64 / 24000.0 - 0.25).rem_euclid(1.0);
    let d1 = 0.5 - (d0 * std::f64::consts::PI).cos() / 2.0;
    (d0 * 2.0 + d1) / 3.0
}

/// Something that turns without a target (a compass in the nether): a steady made-up angle.
fn spinning(seed: f64) -> f64 {
    (seed * 0.618_033_988_75).rem_euclid(1.0)
}

/// `minecraft:local_time`: the real time formatted with a `java.text.SimpleDateFormat` pattern
/// (the common letters: years, months, days, weekdays, hours, minutes, seconds, quoted text).
fn local_time(pattern: &str, zone: Option<&str>) -> String {
    use chrono::{Datelike, Timelike};
    let now = chrono::Utc::now();
    let t = match zone.and_then(|z| z.parse::<chrono_tz::Tz>().ok()) {
        Some(tz) => now.with_timezone(&tz).naive_local(),
        None => now.naive_utc(),
    };
    let mut out = String::new();
    let chars: Vec<char> = pattern.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\'' {
            // 'text', '' is a quote
            let mut j = i + 1;
            while j < chars.len() && chars[j] != '\'' {
                out.push(chars[j]);
                j += 1;
            }
            if j == i + 1 {
                out.push('\'');
            }
            i = j + 1;
            continue;
        }
        let mut n = 1;
        while i + n < chars.len() && chars[i + n] == c {
            n += 1;
        }
        let pad = |v: u32| format!("{v:0width$}", width = n);
        match c {
            'y' | 'u' if n == 2 => out.push_str(&format!("{:02}", t.year() % 100)),
            'y' | 'u' => out.push_str(&format!("{:0width$}", t.year(), width = n)),
            'M' if n >= 4 => out.push_str(&t.format("%B").to_string()),
            'M' if n == 3 => out.push_str(&t.format("%b").to_string()),
            'M' => out.push_str(&pad(t.month())),
            'd' => out.push_str(&pad(t.day())),
            'D' => out.push_str(&pad(t.ordinal())),
            'E' if n >= 4 => out.push_str(&t.format("%A").to_string()),
            'E' => out.push_str(&t.format("%a").to_string()),
            'H' => out.push_str(&pad(t.hour())),
            'h' => out.push_str(&pad((t.hour() + 11) % 12 + 1)),
            'm' => out.push_str(&pad(t.minute())),
            's' => out.push_str(&pad(t.second())),
            'a' => out.push_str(if t.hour() < 12 { "AM" } else { "PM" }),
            c if c.is_ascii_alphabetic() => {}
            c => (0..n).for_each(|_| out.push(c)),
        }
        i += n;
    }
    out
}

impl Clone for Context {
    fn clone(&self) -> Self {
        Self {
            trim_material: self.trim_material.clone(),
            state: self.state.clone(),
            id: self.id.clone(),
            holder: self.holder.clone(),
            display: self.display.clone(),
            used_holder: Cell::new(self.used_holder.get()),
        }
    }
}

impl Context {
    /// A property's value in the inventory, for `range_dispatch` (unknown and in-world ones are 0).
    fn range_value(&self, v: &Value, property: &str) -> f64 {
        let index = v.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
        let normalize = v.get("normalize").and_then(Value::as_bool).unwrap_or(true);
        match property {
            "custom_model_data" => self.state.floats.get(index).copied().unwrap_or(0.0),
            "damage" if normalize => self.state.damage_fraction(&self.id),
            "damage" => self.state.damage.unwrap_or(0) as f64,
            "count" if normalize => {
                let max = self.state.max_stack_for(&self.id).max(1);
                (self.state.count.unwrap_or(1) as f64 / max as f64).clamp(0.0, 1.0)
            }
            "count" => self.state.count.unwrap_or(1) as f64,
            "bundle/fullness" => self.state.fullness.unwrap_or(0.0),
            "compass" => self.compass(v),
            "time" => self.time(v),
            // cooldown, use_duration, use_cycle, crossbow/pull: not in use
            _ => 0.0,
        }
    }

    /// `compass`: the angle to the target (spawn, lodestone, last death) from the holder's
    /// position and facing, like the game; spinning without a target in this dimension.
    fn compass(&self, v: &Value) -> f64 {
        self.used_holder.set(true);
        let Some(h) = &self.holder else { return 0.0 };
        let target = match v.get("target").and_then(Value::as_str).unwrap_or("spawn").trim_start_matches("minecraft:") {
            "spawn" => h.spawn.filter(|_| h.dimension == "minecraft:overworld"),
            "lodestone" => self.state.values.get("minecraft:lodestone_tracker").and_then(|t| {
                let target = t.get("target")?;
                let pos = target.get("pos")?.as_array()?;
                let dim = target.get("dimension")?.as_str()?;
                let p = [pos.first()?.as_f64()?, pos.get(1)?.as_f64()?, pos.get(2)?.as_f64()?];
                (ns_id(dim) == h.dimension).then_some(p)
            }),
            "recovery" => h.last_death.as_ref().filter(|(d, _)| ns_id(d) == h.dimension).map(|(_, p)| *p),
            _ => None,
        };
        let Some(t) = target else { return spinning(h.pos[0] + h.pos[2]) };
        let to_target = (t[2] + 0.5 - h.pos[2]).atan2(t[0] + 0.5 - h.pos[0]) / std::f64::consts::TAU;
        let facing = (h.yaw / 360.0).rem_euclid(1.0);
        (0.5 - (facing - 0.25 - to_target)).rem_euclid(1.0)
    }

    /// `time`: the clock's time of day or moon phase in the overworld; spinning elsewhere.
    fn time(&self, v: &Value) -> f64 {
        self.used_holder.set(true);
        let Some(h) = &self.holder else { return 0.0 };
        let natural = h.dimension == "minecraft:overworld";
        match v.get("source").and_then(Value::as_str).unwrap_or("daytime").trim_start_matches("minecraft:") {
            "daytime" if natural => h.day_time.map(time_of_day).unwrap_or(0.0),
            "moon_phase" if natural => (h.day.unwrap_or(0).rem_euclid(8)) as f64 / 8.0,
            _ => spinning(h.day_time.unwrap_or(0) as f64 + h.pos[0]),
        }
    }

    /// A property's value for `select` (`None` when the inventory doesn't know it).
    fn select_value(&self, v: &Value, property: &str) -> Option<Value> {
        let index = v.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
        Some(match property {
            "trim_material" => Value::String(self.trim_material.clone()?),
            "display_context" => Value::String(self.display.clone().unwrap_or_else(|| "gui".into())),
            "main_hand" => Value::String("right".into()),
            "charge_type" => Value::String(self.state.charge_type.clone().unwrap_or_else(|| "none".into())),
            "local_time" => Value::String(local_time(v.get("pattern").and_then(Value::as_str).unwrap_or(""), v.get("time_zone").and_then(Value::as_str))),
            "context_dimension" => {
                self.used_holder.set(true);
                Value::String(self.holder.as_ref()?.dimension.clone())
            }
            "context_entity_type" => {
                self.used_holder.set(true);
                let h = self.holder.as_ref()?;
                Value::String(h.entity_type.clone().unwrap_or_else(|| "minecraft:player".into()))
            }
            "custom_model_data" => Value::String(self.state.strings.get(index)?.clone()),
            "block_state" => Value::String(self.state.block_state.get(v.get("block_state_property")?.as_str()?)?.clone()),
            "component" => self.state.values.get(&ns_id(v.get("component")?.as_str()?))?.clone(),
            // local_time, context_dimension, context_entity_type: not in a panel
            _ => return None,
        })
    }

    /// A `condition` property in the inventory.
    fn condition(&self, v: &Value, property: &str) -> bool {
        let index = v.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
        let max = self.state.max_damage_for(&self.id);
        let damage = self.state.damage.unwrap_or(0);
        match property {
            "has_component" => v.get("component").and_then(Value::as_str).is_some_and(|c| self.state.has(c)),
            "damaged" => max > 0 && damage > 0,
            "broken" => max > 0 && damage >= max - 1,
            "custom_model_data" => self.state.flags.get(index).copied().unwrap_or(false),
            // 1.21.5+: a data component predicate, e.g. `custom_data` with a partial match
            "component" => {
                let Some(name) = v.get("predicate").and_then(Value::as_str) else { return false };
                let wanted = v.get("value").cloned().unwrap_or(Value::Null);
                match ns_id(name).as_str() {
                    "minecraft:damage" => {
                        let actual = serde_json::json!({ "damage": damage, "durability": max - damage });
                        match &wanted {
                            Value::Number(_) => partial_match(&wanted, &actual["damage"]),
                            _ => partial_match(&wanted, &actual),
                        }
                    }
                    other => self.state.values.get(other).is_some_and(|actual| partial_match(&wanted, actual)),
                }
            }
            "selected" => {
                self.used_holder.set(true);
                self.holder.as_ref().is_some_and(|h| h.selected)
            }
            // the panel shows a player's own inventory: they are the one looking
            "view_entity" => {
                self.used_holder.set(true);
                self.holder.is_some()
            }
            // using_item, fishing_rod/cast, carried, extended_view, keybind_down: only while playing
            _ => false,
        }
    }

    /// The value of a pre-1.21.4 override predicate (unknown and in-world ones are 0, like idle).
    fn predicate(&self, key: &str) -> f64 {
        match key.trim_start_matches("minecraft:") {
            "custom_model_data" => self.state.legacy_cmd.map(|c| c as f64).or_else(|| self.state.floats.first().copied()).unwrap_or(0.0),
            "damage" => self.state.damage_fraction(&self.id),
            "damaged" => f64::from(u8::from(self.state.damage.unwrap_or(0) > 0 && self.state.max_damage_for(&self.id) > 0)),
            "broken" => {
                let max = self.state.max_damage_for(&self.id);
                f64::from(u8::from(max > 0 && self.state.damage.unwrap_or(0) >= max - 1))
            }
            "trim_type" => self.trim_material.as_deref().map(trim_type).unwrap_or(0.0),
            // compasses and clocks before 1.21.4
            "angle" => {
                let target = if self.id.ends_with("recovery_compass") {
                    "recovery"
                } else if self.state.has("lodestone_tracker") {
                    "lodestone"
                } else {
                    "spawn"
                };
                self.compass(&serde_json::json!({ "target": target }))
            }
            "time" => self.time(&serde_json::json!({ "source": "daytime" })),
            "charged" => f64::from(u8::from(self.state.charge_type.is_some())),
            "firework" => f64::from(u8::from(self.state.charge_type.as_deref() == Some("rocket"))),
            "filled" => self.state.fullness.unwrap_or(0.0),
            _ => 0.0,
        }
    }
}

/// Whether a `select` case's `when` (a value or a list of them) holds the stack's value.
fn when_matches(when: &Value, wanted: &Value) -> bool {
    let one = |w: &Value| match (w, wanted) {
        (Value::String(a), Value::String(b)) => a == b || ns_id(a) == ns_id(b),
        (w, v) => partial_match(w, v) && partial_match(v, w),
    };
    match when {
        Value::Array(list) if !wanted.is_array() => list.iter().any(one),
        w => one(w),
    }
}

fn texture_path(reference: &str) -> String {
    let (ns, path) = reference.split_once(':').unwrap_or(("minecraft", reference));
    format!("assets/{ns}/textures/{path}.png")
}

fn ns_id(reference: &str) -> String {
    if reference.contains(':') { reference.to_string() } else { format!("minecraft:{reference}") }
}

fn tint_from(v: &Value, ctx: &Context) -> Option<TintSource> {
    let kind = v.get("type").and_then(Value::as_str)?.trim_start_matches("minecraft:").to_string();
    let color = match kind.as_str() {
        "constant" => v.get("value").and_then(Value::as_i64).unwrap_or(-1),
        // the stack's colour from its custom model data
        "custom_model_data" => {
            let index = v.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
            let color = ctx.state.colors.get(index).copied().or_else(|| v.get("default").and_then(Value::as_i64)).unwrap_or(-1);
            return Some(TintSource { kind: "constant".into(), color: color & 0xffffff });
        }
        "grass" => {
            let t = v.get("temperature").and_then(Value::as_f64).unwrap_or(0.5);
            let d = v.get("downfall").and_then(Value::as_f64).unwrap_or(1.0);
            // close to the colormap at the usual inventory parameters
            if t >= 0.5 && d >= 1.0 { 0x7cbd6b } else { 0x91bd59 }
        }
        _ => v.get("default").and_then(Value::as_i64).unwrap_or(-1),
    };
    Some(TintSource { kind, color: color & 0xffffff })
}

#[derive(Default)]
struct Picked {
    model: Option<String>,
    tints: Vec<Option<TintSource>>,
    special: Option<(String, Option<String>)>,
    base: Option<String>,
    /// `composite` models: every part with its translation (in blocks)
    parts: Vec<(Picked, Placement)>,
}

fn pick(v: &Value, ctx: &Context, depth: usize) -> Option<Picked> {
    if depth > 24 {
        return None;
    }
    let ty = v.get("type").and_then(Value::as_str).unwrap_or("").trim_start_matches("minecraft:");
    match ty {
        "model" => Some(Picked {
            model: v.get("model").and_then(Value::as_str).map(str::to_string),
            tints: v
                .get("tints")
                .and_then(Value::as_array)
                .map(|a| a.iter().map(|t| tint_from(t, ctx)).collect())
                .unwrap_or_default(),
            ..Default::default()
        }),
        "special" => {
            let m = v.get("model")?;
            let kind = m.get("type").and_then(Value::as_str).unwrap_or("").trim_start_matches("minecraft:").to_string();
            let texture = m.get("texture").and_then(Value::as_str).map(str::to_string).or_else(|| {
                // heads: `kind` names the skull type
                m.get("kind").and_then(Value::as_str).map(str::to_string)
            });
            Some(Picked {
                special: Some((kind, texture)),
                base: v.get("base").and_then(Value::as_str).map(str::to_string),
                ..Default::default()
            })
        }
        "select" => {
            let property = v.get("property").and_then(Value::as_str).unwrap_or("").trim_start_matches("minecraft:");
            let cases = v.get("cases").and_then(Value::as_array);
            match ctx.select_value(v, property) {
                Some(wanted) => {
                    if let Some(case) = cases.into_iter().flatten().find(|c| c.get("when").is_some_and(|w| when_matches(w, &wanted))) {
                        return pick(case.get("model")?, ctx, depth + 1);
                    }
                    // no case: the fallback, else the game shows the missing model
                    pick(v.get("fallback")?, ctx, depth + 1)
                }
                // a property only a world knows: the fallback, else the first case as a guess
                None => v
                    .get("fallback")
                    .and_then(|f| pick(f, ctx, depth + 1))
                    .or_else(|| cases.and_then(|c| c.first()).and_then(|c| c.get("model")).and_then(|m| pick(m, ctx, depth + 1))),
            }
        }
        "condition" => {
            let property = v.get("property").and_then(Value::as_str).unwrap_or("").trim_start_matches("minecraft:");
            let branch = if ctx.condition(v, property) { "on_true" } else { "on_false" };
            pick(v.get(branch)?, ctx, depth + 1)
        }
        "range_dispatch" => {
            let property = v.get("property").and_then(Value::as_str).unwrap_or("").trim_start_matches("minecraft:");
            let scale = v.get("scale").and_then(Value::as_f64).unwrap_or(1.0);
            let value = ctx.range_value(v, property) * scale;
            // the entry with the highest threshold at or below the value, else the fallback
            let mut entries: Vec<(f64, &Value)> = v
                .get("entries")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|e| Some((e.get("threshold")?.as_f64()?, e.get("model")?)))
                .collect();
            entries.sort_by(|a, b| a.0.total_cmp(&b.0));
            let chosen = if value.is_nan() { None } else { entries.iter().rev().find(|(t, _)| *t <= value).map(|(_, m)| *m) };
            chosen.or_else(|| v.get("fallback")).and_then(|m| pick(m, ctx, depth + 1))
        }
        "composite" => {
            let mut parts: Vec<(Picked, Placement)> = v
                .get("models")
                .and_then(Value::as_array)?
                .iter()
                .filter_map(|m| Some((pick(m, ctx, depth + 1)?, Placement::of(m.get("transformation")))))
                .collect();
            match parts.len() {
                0 => None,
                1 if parts[0].1 == Placement::default() => Some(parts.remove(0).0),
                _ => Some(Picked { parts, ..Default::default() }),
            }
        }
        "bundle/selected_item" | "empty" => None,
        // modded model types (`<modid>:…`): their nested or plain base model
        _ => match v.get("model").or_else(|| v.get("base")) {
            Some(m) if m.is_object() => pick(m, ctx, depth + 1),
            // their tint sources mean something only to the mod
            Some(Value::String(model)) => Some(Picked { model: Some(model.clone()), ..Default::default() }),
            _ => None,
        },
    }
}

/// Parent chain of a model (child first).
fn chain(assets: &AssetStack, model: &str) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    let mut current = Some(ns_id(model));
    while let Some(m) = current.take() {
        if out.len() > 16 {
            break;
        }
        let Some(json) = assets.read_json(&colors::model_path(&m)) else {
            out.push((m, Value::Null));
            break;
        };
        current = json.get("parent").and_then(Value::as_str).map(ns_id);
        out.push((m, json));
    }
    out
}

fn resolve_model(assets: &AssetStack, model: &str) -> ResolvedModel {
    let chain = chain(assets, model);
    let textures: HashMap<String, String> = colors::model_textures(assets, model);
    let generated = chain
        .iter()
        .any(|(name, _)| name == "minecraft:builtin/generated" || name == "minecraft:item/generated");
    let builtin_entity = chain.iter().any(|(name, _)| name == "minecraft:builtin/entity");
    let gui = chain.iter().find_map(|(_, j)| j.pointer("/display/gui").cloned());
    // every display context is inherited on its own: the nearest model in the chain that has it
    let hand = chain.iter().find_map(|(_, j)| j.pointer("/display/thirdperson_righthand").cloned());
    let hand_left = chain.iter().find_map(|(_, j)| j.pointer("/display/thirdperson_lefthand").cloned());
    // loader-specific models (`fabric:type`, `loader`) can keep the particle outside `textures`
    let particle = textures
        .get("particle")
        .cloned()
        .or_else(|| chain.iter().find_map(|(_, j)| j.get("particle").and_then(Value::as_str).map(str::to_string)))
        .filter(|t| !t.starts_with('#'))
        .map(|t| texture_path(&t));

    if generated {
        let mut layers = Vec::new();
        for i in 0..8 {
            match textures.get(&format!("layer{i}")) {
                Some(t) if !t.starts_with('#') => layers.push(texture_path(t)),
                _ => break,
            }
        }
        return ResolvedModel { kind: "flat".into(), layers, gui, hand: hand.clone(), hand_left: hand_left.clone(), particle, ..Default::default() };
    }

    if let Some(elements) = chain.iter().find_map(|(_, j)| j.get("elements").and_then(Value::as_array)) {
        let resolved: Vec<Value> = elements
            .iter()
            .map(|e| {
                let mut e = e.clone();
                if let Some(faces) = e.get_mut("faces").and_then(Value::as_object_mut) {
                    for face in faces.values_mut() {
                        if let Some(t) = face.get("texture").and_then(Value::as_str) {
                            let key = t.trim_start_matches('#');
                            let path = textures.get(key).filter(|v| !v.starts_with('#')).map(|v| texture_path(v));
                            face["texture"] = path.map(Value::String).unwrap_or(Value::Null);
                        }
                    }
                }
                e
            })
            .collect();
        return ResolvedModel { kind: "block".into(), elements: resolved, gui, hand: hand.clone(), hand_left: hand_left.clone(), particle, ..Default::default() };
    }

    if builtin_entity {
        return ResolvedModel { kind: "special".into(), gui, hand: hand.clone(), hand_left: hand_left.clone(), particle, ..Default::default() };
    }

    ResolvedModel { kind: if particle.is_some() { "flat".into() } else { "missing".into() }, layers: particle.iter().cloned().collect(), gui, hand: hand.clone(), hand_left: hand_left.clone(), particle, ..Default::default() }
}

/// Spawn eggs before 1.21.5 were one template tinted twice (shell, spots); the colours as the
/// 1.21.4 client lists them (and 1.13–1.15's zombie pigman egg).
const SPAWN_EGGS: &[(&str, i64, i64)] = &[
    ("allay_spawn_egg", 0x00daff, 0x00adff),
    ("armadillo_spawn_egg", 0xad716d, 0x824848),
    ("axolotl_spawn_egg", 0xfbc1e3, 0xa62d74),
    ("bat_spawn_egg", 0x4c3e30, 0x0f0f0f),
    ("bee_spawn_egg", 0xedc343, 0x43241b),
    ("blaze_spawn_egg", 0xf6b201, 0xfff87e),
    ("bogged_spawn_egg", 0x8a9c72, 0x314d1b),
    ("breeze_spawn_egg", 0xaf94df, 0x9166df),
    ("camel_spawn_egg", 0xfcc369, 0xcb9337),
    ("cat_spawn_egg", 0xefc88e, 0x957256),
    ("cave_spider_spawn_egg", 0x0c424e, 0xa80e0e),
    ("chicken_spawn_egg", 0xa1a1a1, 0xff0000),
    ("cod_spawn_egg", 0xc1a76a, 0xe5c48b),
    ("cow_spawn_egg", 0x443626, 0xa1a1a1),
    ("creaking_spawn_egg", 0x5f5f5f, 0xfc7812),
    ("creeper_spawn_egg", 0x0da70b, 0x000000),
    ("dolphin_spawn_egg", 0x223b4d, 0xf9f9f9),
    ("donkey_spawn_egg", 0x534539, 0x867566),
    ("drowned_spawn_egg", 0x8ff1d7, 0x799c65),
    ("elder_guardian_spawn_egg", 0xceccba, 0x747693),
    ("ender_dragon_spawn_egg", 0x1c1c1c, 0xe079fa),
    ("enderman_spawn_egg", 0x161616, 0x000000),
    ("endermite_spawn_egg", 0x161616, 0x6e6e6e),
    ("evoker_spawn_egg", 0x959b9b, 0x1e1c1a),
    ("fox_spawn_egg", 0xd5b69f, 0xcc6920),
    ("frog_spawn_egg", 0xd07444, 0xffc77c),
    ("ghast_spawn_egg", 0xf9f9f9, 0xbcbcbc),
    ("glow_squid_spawn_egg", 0x095656, 0x85f1bc),
    ("goat_spawn_egg", 0xa5947c, 0x55493e),
    ("guardian_spawn_egg", 0x5a8272, 0xf17d30),
    ("hoglin_spawn_egg", 0xc66e55, 0x5f6464),
    ("horse_spawn_egg", 0xc09e7d, 0xeee500),
    ("husk_spawn_egg", 0x797061, 0xe6cc94),
    ("iron_golem_spawn_egg", 0xdbcdc2, 0x74a332),
    ("llama_spawn_egg", 0xc09e7d, 0x995f40),
    ("magma_cube_spawn_egg", 0x340000, 0xfcfc00),
    ("mooshroom_spawn_egg", 0xa00f10, 0xb7b7b7),
    ("mule_spawn_egg", 0x1b0200, 0x51331d),
    ("ocelot_spawn_egg", 0xefde7d, 0x564434),
    ("panda_spawn_egg", 0xe7e7e7, 0x1b1b22),
    ("parrot_spawn_egg", 0x0da70b, 0xff0000),
    ("phantom_spawn_egg", 0x43518a, 0x88ff00),
    ("pig_spawn_egg", 0xf0a5a2, 0xdb635f),
    ("piglin_brute_spawn_egg", 0x592a10, 0xf9f3a4),
    ("piglin_spawn_egg", 0x995f40, 0xf9f3a4),
    ("pillager_spawn_egg", 0x532f36, 0x959b9b),
    ("polar_bear_spawn_egg", 0xeeeede, 0xd5d6cd),
    ("pufferfish_spawn_egg", 0xf6b201, 0x37c3f2),
    ("rabbit_spawn_egg", 0x995f40, 0x734831),
    ("ravager_spawn_egg", 0x757470, 0x5b5049),
    ("salmon_spawn_egg", 0xa00f10, 0x0e8474),
    ("sheep_spawn_egg", 0xe7e7e7, 0xffb5b5),
    ("shulker_spawn_egg", 0x946794, 0x4d3852),
    ("silverfish_spawn_egg", 0x6e6e6e, 0x303030),
    ("skeleton_horse_spawn_egg", 0x68684f, 0xe5e5d8),
    ("skeleton_spawn_egg", 0xc1c1c1, 0x494949),
    ("slime_spawn_egg", 0x51a03e, 0x7ebf6e),
    ("sniffer_spawn_egg", 0x871e09, 0x25ab70),
    ("snow_golem_spawn_egg", 0xd9f2f2, 0x81a4a4),
    ("spider_spawn_egg", 0x342d27, 0xa80e0e),
    ("squid_spawn_egg", 0x223b4d, 0x708899),
    ("stray_spawn_egg", 0x617677, 0xddeaea),
    ("strider_spawn_egg", 0x9c3436, 0x4d494d),
    ("tadpole_spawn_egg", 0x6d533d, 0x160a00),
    ("trader_llama_spawn_egg", 0xeaa430, 0x456296),
    ("tropical_fish_spawn_egg", 0xef6915, 0xfff9ef),
    ("turtle_spawn_egg", 0xe7e7e7, 0x00afaf),
    ("vex_spawn_egg", 0x7a90a4, 0xe8edf1),
    ("villager_spawn_egg", 0x563c33, 0xbd8b72),
    ("vindicator_spawn_egg", 0x959b9b, 0x275e61),
    ("wandering_trader_spawn_egg", 0x456296, 0xeaa430),
    ("warden_spawn_egg", 0x0f4649, 0x39d6e0),
    ("witch_spawn_egg", 0x340000, 0x51a03e),
    ("wither_skeleton_spawn_egg", 0x141414, 0x474d4d),
    ("wither_spawn_egg", 0x141414, 0x4d72a0),
    ("wolf_spawn_egg", 0xd7d3d3, 0xceaf96),
    ("zoglin_spawn_egg", 0xc66e55, 0xe6e6e6),
    ("zombie_horse_spawn_egg", 0x315234, 0x97c284),
    ("zombie_spawn_egg", 0x00afaf, 0x799c65),
    ("zombie_villager_spawn_egg", 0x563c33, 0x799c65),
    ("zombified_piglin_spawn_egg", 0xea9393, 0x4c7129),
    ("zombie_pigman_spawn_egg", 0xea9393, 0x4c7129),
];

fn legacy_tints(id: &str) -> Vec<Option<TintSource>> {
    let name = id.trim_start_matches("minecraft:");
    let t = |kind: &str, color: i64| Some(TintSource { kind: kind.into(), color });
    if name.starts_with("leather_") || name == "wolf_armor" {
        vec![t("dye", 0xa06540)]
    } else if matches!(name, "potion" | "splash_potion" | "lingering_potion" | "tipped_arrow") {
        vec![t("potion", 0x385dc6)]
    } else if matches!(name, "grass_block" | "short_grass" | "grass" | "tall_grass" | "fern" | "large_fern") {
        vec![t("grass", 0x7cbd6b)]
    } else if name.ends_with("_leaves") || name == "vine" {
        vec![t("foliage", 0x48b518)]
    } else if let Some((_, shell, spots)) = SPAWN_EGGS.iter().find(|(n, _, _)| *n == name) {
        vec![t("constant", *shell), t("constant", *spots)]
    } else {
        Vec::new()
    }
}

fn special_texture(assets: &AssetStack, kind: &str, texture: Option<&str>, id: &str) -> Option<String> {
    if kind == "shield" {
        // moved into entity/shield/ in 26.x
        return [
            "assets/minecraft/textures/entity/shield/shield_base_nopattern.png",
            "assets/minecraft/textures/entity/shield_base_nopattern.png",
        ]
        .into_iter()
        .find(|p| assets.read(p).is_some())
        .map(str::to_string);
    }
    if kind == "trident" {
        // moved into entity/trident/ in 26.x
        return ["assets/minecraft/textures/entity/trident/trident.png", "assets/minecraft/textures/entity/trident.png"]
            .into_iter()
            .find(|p| assets.read(p).is_some())
            .map(str::to_string);
    }
    if kind == "banner" {
        // the pole, bar and plain cloth; moved into entity/banner/ in 26.x
        return ["assets/minecraft/textures/entity/banner/banner_base.png", "assets/minecraft/textures/entity/banner_base.png"]
            .into_iter()
            .find(|p| assets.read(p).is_some())
            .map(str::to_string);
    }
    let path = special_texture_path(kind, texture, id)?;
    // the default skin moved in 1.19.3
    if path.ends_with("/player/wide/steve.png") && assets.read(&path).is_none() {
        return Some("assets/minecraft/textures/entity/steve.png".into());
    }
    Some(path)
}

fn special_texture_path(kind: &str, texture: Option<&str>, id: &str) -> Option<String> {
    let name = id.trim_start_matches("minecraft:");
    Some(match kind {
        "shulker_box" => {
            let t = texture.unwrap_or("minecraft:shulker");
            let (ns, p) = t.split_once(':').unwrap_or(("minecraft", t));
            format!("assets/{ns}/textures/entity/shulker/{p}.png")
        }
        "bed" => {
            // pre-26.3 beds: texture "minecraft:white" → entity/bed/white.png; derive the colour from the id otherwise
            let colour = texture
                .map(|t| t.split_once(':').map(|(_, p)| p).unwrap_or(t).to_string())
                .unwrap_or_else(|| name.trim_end_matches("_bed").to_string());
            format!("assets/minecraft/textures/entity/bed/{colour}.png")
        }
        "chest" => {
            let t = texture.unwrap_or("minecraft:normal");
            let (ns, p) = t.split_once(':').unwrap_or(("minecraft", t));
            format!("assets/{ns}/textures/entity/chest/{p}.png")
        }
        // patterns come from the item's pot_decorations (resolved by the frontend)
        "decorated_pot" => "assets/minecraft/textures/entity/decorated_pot/decorated_pot_base.png".into(),
        // `minecraft:textures/entity/copper_golem/copper_golem_weathered.png` (a full path), or from the id
        "copper_golem_statue" => match texture.filter(|t| t.ends_with(".png")) {
            Some(t) => {
                let (ns, p) = t.split_once(':').unwrap_or(("minecraft", t));
                format!("assets/{ns}/{p}")
            }
            None => {
                let stage = name.trim_start_matches("waxed_").trim_end_matches("copper_golem_statue").trim_end_matches('_');
                let file = if stage.is_empty() { "copper_golem".to_string() } else { format!("copper_golem_{stage}") };
                format!("assets/minecraft/textures/entity/copper_golem/{file}.png")
            }
        },
        "head" | "player_head" => match name {
            "skeleton_skull" => "assets/minecraft/textures/entity/skeleton/skeleton.png".into(),
            "wither_skeleton_skull" => "assets/minecraft/textures/entity/skeleton/wither_skeleton.png".into(),
            "zombie_head" => "assets/minecraft/textures/entity/zombie/zombie.png".into(),
            "creeper_head" => "assets/minecraft/textures/entity/creeper/creeper.png".into(),
            "piglin_head" => "assets/minecraft/textures/entity/piglin/piglin.png".into(),
            "dragon_head" => "assets/minecraft/textures/entity/enderdragon/dragon.png".into(),
            _ => "assets/minecraft/textures/entity/player/wide/steve.png".into(),
        },
        _ => return None,
    })
}

/// Where a part of a `composite` model goes: turned about the vertical axis (quarter turns, from
/// the transformation's `left_rotation`), then moved (in blocks). That is all items use it for
/// (26.3 beds); other rotations and scales are ignored.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Placement {
    by: [f64; 3],
    quarters: u8,
}

impl Placement {
    fn of(t: Option<&Value>) -> Self {
        let Some(t) = t else { return Self::default() };
        let get = |key: &str, i: usize, d: f64| t.get(key).and_then(Value::as_array).and_then(|a| a.get(i)).and_then(Value::as_f64).unwrap_or(d);
        let by = [get("translation", 0, 0.0), get("translation", 1, 0.0), get("translation", 2, 0.0)];
        // quaternion [x, y, z, w]; only the turn about y
        let (y, w) = (get("left_rotation", 1, 0.0), get("left_rotation", 3, 1.0));
        let angle = 2.0 * y.atan2(w).to_degrees();
        let quarters = ((angle / 90.0).round() as i64).rem_euclid(4) as u8;
        Self { by, quarters }
    }

    /// A point in model units (16 per block).
    fn apply(&self, p: [f64; 3]) -> [f64; 3] {
        let (mut x, mut z) = (p[0], p[2]);
        for _ in 0..self.quarters {
            // 90° about +y (right-handed): x' = z, z' = -x
            (x, z) = (z, -x);
        }
        [x + self.by[0] * 16.0, p[1] + self.by[1] * 16.0, z + self.by[2] * 16.0]
    }

    fn face(&self, name: &str) -> String {
        let mut dir = match name {
            "north" => (0, -1),
            "south" => (0, 1),
            "east" => (1, 0),
            "west" => (-1, 0),
            other => return other.to_string(),
        };
        for _ in 0..self.quarters {
            dir = (dir.1, -dir.0);
        }
        match dir {
            (0, -1) => "north",
            (0, 1) => "south",
            (1, 0) => "east",
            _ => "west",
        }
        .to_string()
    }
}

fn shift(e: &mut Value, at: Placement) {
    let point = |v: Option<&Value>| -> [f64; 3] {
        let a = v.and_then(Value::as_array);
        let c = |i: usize| a.and_then(|a| a.get(i)).and_then(Value::as_f64).unwrap_or(0.0);
        [c(0), c(1), c(2)]
    };
    let (a, b) = (at.apply(point(e.get("from"))), at.apply(point(e.get("to"))));
    e["from"] = serde_json::json!([a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2])]);
    e["to"] = serde_json::json!([a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])]);
    if e.pointer("/rotation/origin").is_some() {
        let o = at.apply(point(e.pointer("/rotation/origin")));
        e["rotation"]["origin"] = serde_json::json!(o);
        if at.quarters % 2 == 1
            && let Some(axis) = e.pointer("/rotation/axis").and_then(Value::as_str).map(str::to_string)
        {
            e["rotation"]["axis"] = Value::from(match axis.as_str() {
                "x" => "z",
                "z" => "x",
                other => other,
            });
        }
    }
    if at.quarters != 0
        && let Some(faces) = e.get_mut("faces").and_then(Value::as_object_mut)
    {
        let turned: serde_json::Map<String, Value> = std::mem::take(faces)
            .into_iter()
            .map(|(name, mut face)| {
                // top and bottom textures turn with the part
                if name == "up" || name == "down" {
                    let r = face.get("rotation").and_then(Value::as_i64).unwrap_or(0);
                    let by = i64::from(at.quarters) * 90;
                    face["rotation"] = Value::from((r + if name == "up" { by } else { 360 - by }).rem_euclid(360));
                }
                (at.face(&name), face)
            })
            .collect();
        *faces = turned;
    }
}

fn from_picked(assets: &AssetStack, p: Picked, id: &str) -> ResolvedModel {
    if !p.parts.is_empty() {
        // composite (e.g. 26.3 beds: head + foot one block further): merge block parts
        let mut merged: Option<ResolvedModel> = None;
        for (part, by) in p.parts {
            let mut r = from_picked(assets, part, id);
            if r.kind == "flat" {
                // flat parts stack their layers (overlays of packs), tints kept per layer
                match merged.as_mut() {
                    Some(m) if m.kind == "flat" => {
                        let offset = m.layers.len();
                        m.tints.resize(offset, None);
                        m.layers.extend(r.layers);
                        m.tints.extend(r.tints.into_iter().chain(std::iter::repeat(None)).take(m.layers.len() - offset));
                    }
                    Some(_) => {}
                    None => merged = Some(r),
                }
                continue;
            }
            if r.kind != "block" {
                if merged.is_none() {
                    merged = Some(r);
                }
                continue;
            }
            for e in r.elements.iter_mut() {
                shift(e, by);
            }
            match merged.as_mut() {
                Some(m) if m.kind == "block" => {
                    m.elements.extend(r.elements);
                    if m.tints.is_empty() {
                        m.tints = r.tints;
                    }
                }
                Some(_) => {}
                None => merged = Some(r),
            }
        }
        return merged.unwrap_or(ResolvedModel { kind: "missing".into(), ..Default::default() });
    }
    match p {
        Picked { special: Some((kind, texture)), base, .. } => {
            let mut r = base.map(|b| resolve_model(assets, &b)).unwrap_or_default();
            r.special_texture = special_texture(assets, &kind, texture.as_deref(), id);
            r.special = Some(kind);
            r.kind = "special".into();
            r
        }
        Picked { model: Some(model), tints, .. } => {
            let mut r = resolve_model(assets, &model);
            r.tints = tints;
            r
        }
        _ => ResolvedModel { kind: "missing".into(), ..Default::default() },
    }
}

/// Whether the game version reads `assets/<ns>/items/` (1.21.4 and later; unknown versions do).
fn uses_item_definitions(version: &str) -> bool {
    match crate::mc::legacy::parse_version(version) {
        Some((1, minor, patch)) => (minor, patch) >= (21, 4),
        _ => true,
    }
}

/// The model an item model's `overrides` pick for the stack (before 1.21.4): the last override
/// whose predicates all hold (the stack's value at least the predicate's), like the game.
fn legacy_override(assets: &AssetStack, model: &str, ctx: &Context) -> Option<String> {
    let json = assets.read_json(&colors::model_path(model))?;
    json.get("overrides")?.as_array()?.iter().rev().find_map(|o| {
        let predicate = o.get("predicate")?.as_object()?;
        let holds = predicate.iter().all(|(k, v)| v.as_f64().is_some_and(|want| ctx.predicate(k) >= want));
        if holds { o.get("model").and_then(Value::as_str).map(ns_id) } else { None }
    })
}

/// Blocks without an item of their own (statistics list them as mined): the item they come from.
fn block_item(path: &str) -> Option<String> {
    let direct = match path {
        "carrots" => "carrot",
        "potatoes" => "potato",
        "beetroots" => "beetroot",
        "cocoa" => "cocoa_beans",
        "sweet_berry_bush" => "sweet_berries",
        "melon_stem" | "attached_melon_stem" => "melon_seeds",
        "pumpkin_stem" | "attached_pumpkin_stem" => "pumpkin_seeds",
        "torchflower_crop" => "torchflower_seeds",
        "pitcher_crop" => "pitcher_pod",
        "redstone_wire" => "redstone",
        "tripwire" => "string",
        "cave_vines" | "cave_vines_plant" => "glow_berries",
        "bamboo_sapling" => "bamboo",
        "kelp_plant" => "kelp",
        "big_dripleaf_stem" => "big_dripleaf",
        "twisting_vines_plant" => "twisting_vines",
        "weeping_vines_plant" => "weeping_vines",
        "frosted_ice" => "ice",
        "water" | "bubble_column" => "water_bucket",
        "lava" => "lava_bucket",
        "powder_snow" => "powder_snow_bucket",
        "fire" | "soul_fire" => "flint_and_steel",
        "piston_head" | "moving_piston" => "piston",
        "water_cauldron" | "lava_cauldron" | "powder_snow_cauldron" => "cauldron",
        "wall_torch" => "torch",
        "soul_wall_torch" => "soul_torch",
        "copper_wall_torch" => "copper_torch",
        "redstone_wall_torch" => "redstone_torch",
        "tall_seagrass" => "seagrass",
        "end_portal" | "end_gateway" => "ender_eye",
        "nether_portal" => "obsidian",
        _ => "",
    };
    if !direct.is_empty() {
        return Some(direct.into());
    }
    if let Some(plant) = path.strip_prefix("potted_") {
        return Some(if plant.is_empty() { "flower_pot".into() } else { plant.into() });
    }
    // oak_wall_sign → oak_sign, creeper_wall_head → creeper_head, brain_coral_wall_fan → brain_coral_fan, …
    path.contains("_wall_").then(|| path.replacen("_wall_", "_", 1))
}

pub fn resolve(assets: &AssetStack, id: &str, ctx: &Context) -> ResolvedModel {
    let id = ns_id(id);
    let ctx = &Context { id: if ctx.id.is_empty() { id.clone() } else { ctx.id.clone() }, used_holder: Cell::new(false), ..ctx.clone() };
    let (ns, path) = id.split_once(':').unwrap_or(("minecraft", &id));
    // item definitions exist since 1.21.4; packs for several versions ship both kinds
    let item_def = if uses_item_definitions(&assets.version) { assets.read_json(&format!("assets/{ns}/items/{path}.json")) } else { None };
    if item_def.is_none()
        && ns == "minecraft"
        && assets.read(&colors::model_path(&format!("minecraft:item/{path}"))).is_none()
        && let Some(item) = block_item(path)
        && assets.read(&format!("assets/minecraft/items/{item}.json")).is_some()
    {
        return resolve(assets, &format!("minecraft:{item}"), ctx);
    }

    let mut resolved = if let Some(def) = item_def {
        match def.get("model").and_then(|m| pick(m, ctx, 0)) {
            Some(p) => from_picked(assets, p, &id),
            None => ResolvedModel { kind: "missing".into(), ..Default::default() },
        }
    } else {
        // before 1.21.4 the game swapped these models in code when they are held
        let held = ctx.display.as_deref().is_some_and(|d| d.contains("person"));
        let base = match path {
            "trident" | "spyglass" if held && assets.read(&colors::model_path(&format!("{ns}:item/{path}_in_hand"))).is_some() => format!("{ns}:item/{path}_in_hand"),
            _ => format!("{ns}:item/{path}"),
        };
        // custom model data, damage, trims (1.19.4–1.21.3 armor), … through the model's overrides
        let model = legacy_override(assets, &base, ctx).unwrap_or(base);
        let mut r = resolve_model(assets, &model);
        r.tints = legacy_tints(&id);
        if r.kind == "special" || r.kind == "missing" {
            let kind = if path.ends_with("_bed") {
                Some("bed")
            } else if path == "shield" {
                Some("shield")
            } else if path == "trident" {
                Some("trident")
            } else if path.ends_with("shulker_box") {
                Some("shulker_box")
            } else if matches!(path, "chest" | "trapped_chest" | "ender_chest") {
                Some("chest")
            } else if path == "decorated_pot" {
                Some("decorated_pot")
            } else if path.ends_with("_banner") {
                Some("banner")
            } else if path == "player_head" {
                // the frontend draws it from the item's profile
                Some("player_head")
            } else if path.ends_with("_head") || path.ends_with("_skull") {
                Some("head")
            } else {
                None
            };
            if let Some(kind) = kind {
                let texture = match path {
                    p if p.ends_with("shulker_box") && p != "shulker_box" => Some(format!("minecraft:shulker_{}", p.trim_end_matches("_shulker_box"))),
                    "trapped_chest" => Some("minecraft:trapped".into()),
                    "ender_chest" => Some("minecraft:ender".into()),
                    _ => None,
                };
                r.special_texture = special_texture(assets, kind, texture.as_deref(), &id);
                r.special = Some(kind.into());
                r.kind = "special".into();
            }
        }
        r
    };
    if resolved.kind == "special" && resolved.special.is_none() {
        resolved.special = Some("unknown".into());
    }
    resolved.holder = ctx.used_holder.get();
    resolved
}

/// The texture files a resolved model draws with (layers, faces, the special renderer's texture).
pub fn textures_of(m: &ResolvedModel) -> Vec<String> {
    let mut out: Vec<String> = m.layers.clone();
    for e in &m.elements {
        if let Some(faces) = e.get("faces").and_then(Value::as_object) {
            out.extend(faces.values().filter_map(|f| f.get("texture").and_then(Value::as_str).map(str::to_string)));
        }
    }
    out.extend(m.special_texture.clone());
    out.sort();
    out.dedup();
    out
}

/// All item ids known to the asset stack (for the item builder's picker).
pub fn item_ids(assets: &AssetStack) -> Vec<String> {
    let mut ids: Vec<String> = assets
        .list("assets/minecraft/items/")
        .into_iter()
        .filter_map(|f| f.strip_suffix(".json").map(|n| format!("minecraft:{n}")))
        .collect();
    if ids.is_empty() {
        ids = assets
            .list("assets/minecraft/models/item/")
            .into_iter()
            .filter(|f| !f.contains('/'))
            .filter_map(|f| f.strip_suffix(".json").map(|n| format!("minecraft:{n}")))
            .collect();
    }
    // mods' items (item definitions since 1.21.4, item models before)
    for ns in assets.namespaces().into_iter().filter(|n| n != "minecraft") {
        let mut found: Vec<String> = assets
            .list(&format!("assets/{ns}/items/"))
            .into_iter()
            .filter(|f| !f.contains('/'))
            .filter_map(|f| f.strip_suffix(".json").map(|n| format!("{ns}:{n}")))
            .collect();
        if found.is_empty() {
            found = assets
                .list(&format!("assets/{ns}/models/item/"))
                .into_iter()
                .filter(|f| !f.contains('/'))
                .filter_map(|f| f.strip_suffix(".json").map(|n| format!("{ns}:{n}")))
                .collect();
        }
        ids.extend(found);
    }
    ids
}

#[cfg(test)]
mod tests {
    #[test]
    fn turned_parts() {
        // the 26.3 straw bed: head turned 180° about y and moved one block in x and z
        let at = super::Placement::of(Some(&serde_json::json!({ "left_rotation": [0.0, 1.0, 0.0, -0.0], "translation": [1.0, 0.0, 1.0] })));
        assert_eq!(at.quarters, 2);
        let mut e = serde_json::json!({ "from": [0, 0, 0], "to": [16, 4, 8], "faces": { "north": {}, "up": {} } });
        super::shift(&mut e, at);
        assert_eq!(e["from"], serde_json::json!([0.0, 0.0, 8.0]));
        assert_eq!(e["to"], serde_json::json!([16.0, 4.0, 16.0]));
        assert!(e["faces"].get("south").is_some());
        assert_eq!(e["faces"]["up"]["rotation"], 180);
        assert_eq!(super::Placement::of(Some(&serde_json::json!({ "translation": [0.0, 0.0, 1.0] }))).quarters, 0);
    }

    /// A pack in a temporary zip, as one asset stack.
    fn pack(files: &[(&str, serde_json::Value)]) -> crate::mc::assets::AssetStack {
        use std::io::Write;
        let path = std::env::temp_dir().join(format!("mcm-models-{}-{}.zip", std::process::id(), rand_suffix()));
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        for (name, json) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(json.to_string().as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        let source = std::sync::Arc::new(crate::mc::assets::ZipSource::open(&path).unwrap());
        std::fs::remove_file(&path).ok();
        crate::mc::assets::AssetStack { version: "26.1.2".into(), sources: vec![source], prefixes: vec![String::new()] }
    }

    fn rand_suffix() -> u128 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
    }

    fn layer(model: &str) -> serde_json::Value {
        serde_json::json!({ "parent": "minecraft:item/generated", "textures": { "layer0": model } })
    }

    fn picked(stack: &crate::mc::assets::AssetStack, id: &str, state: &str, trim: Option<&str>) -> Vec<String> {
        let state = if state.is_empty() {
            super::ModelState::default()
        } else {
            super::ModelState::from_components(&crate::nbt::snbt::parse_compound(state).unwrap(), 1)
        };
        let ctx = super::Context { trim_material: trim.map(str::to_string), state, ..Default::default() };
        super::resolve(stack, id, &ctx).layers
    }

    #[test]
    fn item_definitions_follow_the_stack() {
        use serde_json::json;
        let stack = pack(&[
            ("assets/minecraft/models/item/generated.json", json!({})),
            ("assets/pack/models/item/plain.json", layer("pack:item/plain")),
            ("assets/pack/models/item/one.json", layer("pack:item/one")),
            ("assets/pack/models/item/two.json", layer("pack:item/two")),
            ("assets/pack/models/item/ruby.json", layer("pack:item/ruby")),
            ("assets/pack/models/item/fire.json", layer("pack:item/fire")),
            ("assets/pack/models/item/worn.json", layer("pack:item/worn")),
            // custom model data floats (what 1.21.4+ plugin packs use for paper/sticks)
            ("assets/minecraft/items/paper.json", json!({ "model": {
                "type": "range_dispatch", "property": "custom_model_data",
                "entries": [{ "threshold": 1, "model": { "type": "model", "model": "pack:item/one" } },
                            { "threshold": 2, "model": { "type": "model", "model": "pack:item/two" } }],
                "fallback": { "type": "model", "model": "pack:item/plain" } } })),
            // strings, a custom_data predicate and damage
            ("assets/pack/items/wand.json", json!({ "model": {
                "type": "select", "property": "custom_model_data",
                "cases": [{ "when": "ruby", "model": { "type": "model", "model": "pack:item/ruby" } }],
                "fallback": { "type": "condition", "property": "component", "predicate": "custom_data", "value": { "element": "fire" },
                    "on_true": { "type": "model", "model": "pack:item/fire" },
                    "on_false": { "type": "range_dispatch", "property": "damage",
                        "entries": [{ "threshold": 0.5, "model": { "type": "model", "model": "pack:item/worn" } }],
                        "fallback": { "type": "model", "model": "pack:item/plain" } } } } })),
            // pre-1.21.4 overrides: custom model data and trims
            ("assets/minecraft/models/item/stick.json", json!({ "parent": "minecraft:item/generated", "textures": { "layer0": "minecraft:item/stick" },
                "overrides": [{ "predicate": { "custom_model_data": 1001 }, "model": "pack:item/one" },
                              { "predicate": { "custom_model_data": 1002 }, "model": "pack:item/two" }] })),
            ("assets/minecraft/models/item/iron_helmet.json", json!({ "parent": "minecraft:item/generated", "textures": { "layer0": "minecraft:item/iron_helmet" },
                "overrides": [{ "predicate": { "trim_type": 0.1 }, "model": "pack:item/one" },
                              { "predicate": { "trim_type": 0.8 }, "model": "pack:item/two" }] })),
        ]);
        let tex = |t: &str| vec![format!("assets/pack/textures/item/{t}.png")];
        assert_eq!(picked(&stack, "minecraft:paper", "", None), tex("plain"));
        assert_eq!(picked(&stack, "minecraft:paper", r#"{"minecraft:custom_model_data":{floats:[1.0f]}}"#, None), tex("one"));
        assert_eq!(picked(&stack, "minecraft:paper", r#"{"minecraft:custom_model_data":{floats:[7.0f]}}"#, None), tex("two"));
        assert_eq!(picked(&stack, "pack:wand", r#"{"minecraft:custom_model_data":{strings:["ruby"]}}"#, None), tex("ruby"));
        assert_eq!(picked(&stack, "pack:wand", r#"{"minecraft:custom_data":{element:"fire",level:3}}"#, None), tex("fire"));
        assert_eq!(picked(&stack, "pack:wand", r#"{"minecraft:damage":40,"minecraft:max_damage":50}"#, None), tex("worn"));
        assert_eq!(picked(&stack, "pack:wand", r#"{"minecraft:damage":10,"minecraft:max_damage":50}"#, None), tex("plain"));
        assert_eq!(picked(&stack, "minecraft:stick", r#"{"minecraft:custom_model_data":1002}"#, None), tex("two"));
        assert_eq!(picked(&stack, "minecraft:stick", r#"{"minecraft:custom_model_data":1001}"#, None), tex("one"));
        assert_eq!(picked(&stack, "minecraft:stick", "", None), vec!["assets/minecraft/textures/item/stick.png".to_string()]);
        assert_eq!(picked(&stack, "minecraft:iron_helmet", "", Some("minecraft:diamond")), tex("two"));
        assert_eq!(picked(&stack, "minecraft:iron_helmet", "", Some("minecraft:quartz")), tex("one"));
        // 1.21.3 doesn't read item definitions: paper's model has no overrides there
        let old = crate::mc::assets::AssetStack { version: "1.21.3".into(), ..stack.clone() };
        assert!(picked(&old, "minecraft:paper", r#"{"minecraft:custom_model_data":{floats:[1.0f]}}"#, None).is_empty());
        assert!(super::uses_item_definitions("1.21.4") && super::uses_item_definitions("26.1.2") && !super::uses_item_definitions("1.20.1"));
    }

    #[test]
    fn holder_properties() {
        use super::{Context, Holder};
        let holder = Holder {
            dimension: "minecraft:overworld".into(),
            pos: [0.0, 64.0, 0.0],
            yaw: 0.0,
            spawn: Some([0.0, 64.0, 100.0]),
            day_time: Some(6000),
            selected: true,
            ..Default::default()
        };
        let ctx = Context { holder: Some(holder.clone()), ..Default::default() };
        // spawn straight ahead (facing south): the needle points up (0, or just below 1)
        let a = ctx.compass(&serde_json::json!({ "target": "spawn" }));
        assert!(!(0.01..=0.99).contains(&a), "{a}");
        assert!(ctx.used_holder.get());
        // turned around: the needle points down
        let back = Context { holder: Some(Holder { yaw: 180.0, ..holder.clone() }), ..Default::default() };
        assert!((back.compass(&serde_json::json!({ "target": "spawn" })) - 0.5).abs() < 0.01);
        // noon 0, midnight 0.5
        assert!(ctx.time(&serde_json::json!({ "source": "daytime" })).abs() < 1e-9);
        let night = Context { holder: Some(Holder { day_time: Some(18000), ..holder.clone() }), ..Default::default() };
        assert!((night.time(&serde_json::json!({ "source": "daytime" })) - 0.5).abs() < 1e-9);
        assert!(ctx.condition(&serde_json::json!({}), "selected"));
        assert_eq!(super::local_time("yyyy", Some("UTC")).len(), 4);
        assert_eq!(super::local_time("'Day' dd", None).len(), 6);
    }

    #[test]
    fn block_items() {
        assert_eq!(super::block_item("carrots").as_deref(), Some("carrot"));
        assert_eq!(super::block_item("oak_wall_sign").as_deref(), Some("oak_sign"));
        assert_eq!(super::block_item("creeper_wall_head").as_deref(), Some("creeper_head"));
        assert_eq!(super::block_item("potted_dandelion").as_deref(), Some("dandelion"));
        assert_eq!(super::block_item("stone"), None);
    }
}
