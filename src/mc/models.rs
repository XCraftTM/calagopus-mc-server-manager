//! Item model resolution: turns an item id into a render recipe for the browser (flat sprite layers,
//! a block model to draw isometrically, or a "special" renderer such as shulker boxes and heads).
//!
//! 1.21.4+ resolves through `assets/<ns>/items/<id>.json` (select / condition / range_dispatch /
//! special / composite). Older versions use `models/item/<id>.json` directly.

use crate::mc::{assets::AssetStack, colors};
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
    /// Special renderer type (`shulker_box`, `chest`, `player_head`, `head`, `shield`, `banner`, ...).
    pub special: Option<String>,
    /// Texture used by the special renderer (asset path).
    pub special_texture: Option<String>,
    pub particle: Option<String>,
}

#[derive(Default, Clone)]
pub struct Context {
    pub trim_material: Option<String>,
    pub components: Vec<String>,
}

fn texture_path(reference: &str) -> String {
    let (ns, path) = reference.split_once(':').unwrap_or(("minecraft", reference));
    format!("assets/{ns}/textures/{path}.png")
}

fn ns_id(reference: &str) -> String {
    if reference.contains(':') { reference.to_string() } else { format!("minecraft:{reference}") }
}

fn tint_from(v: &Value) -> Option<TintSource> {
    let kind = v.get("type").and_then(Value::as_str)?.trim_start_matches("minecraft:").to_string();
    let color = match kind.as_str() {
        "constant" => v.get("value").and_then(Value::as_i64).unwrap_or(-1),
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
    parts: Vec<(Picked, [f64; 3])>,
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
                .map(|a| a.iter().map(tint_from).collect())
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
            let wanted: Option<String> = match property {
                "trim_material" => ctx.trim_material.clone(),
                "display_context" => Some("gui".into()),
                _ => None,
            };
            if let (Some(wanted), Some(cases)) = (wanted, v.get("cases").and_then(Value::as_array)) {
                for case in cases {
                    let matches = match case.get("when") {
                        Some(Value::String(s)) => ns_id(s) == ns_id(&wanted) || s == &wanted,
                        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).any(|s| ns_id(s) == ns_id(&wanted) || s == wanted),
                        _ => false,
                    };
                    if matches {
                        return pick(case.get("model")?, ctx, depth + 1);
                    }
                }
            }
            v.get("fallback")
                .and_then(|f| pick(f, ctx, depth + 1))
                .or_else(|| {
                    v.get("cases")
                        .and_then(Value::as_array)
                        .and_then(|c| c.first())
                        .and_then(|c| c.get("model"))
                        .and_then(|m| pick(m, ctx, depth + 1))
                })
        }
        "condition" => {
            let property = v.get("property").and_then(Value::as_str).unwrap_or("").trim_start_matches("minecraft:");
            let result = match property {
                "has_component" => v
                    .get("component")
                    .and_then(Value::as_str)
                    .is_some_and(|c| ctx.components.iter().any(|x| ns_id(x) == ns_id(c))),
                "component" => false,
                _ => false,
            };
            let branch = if result { "on_true" } else { "on_false" };
            pick(v.get(branch)?, ctx, depth + 1)
        }
        "range_dispatch" => {
            let first = v.get("entries").and_then(Value::as_array).and_then(|e| e.first()).and_then(|e| e.get("model"));
            first.or_else(|| v.get("fallback")).and_then(|m| pick(m, ctx, depth + 1))
        }
        "composite" => {
            let mut parts: Vec<(Picked, [f64; 3])> = v
                .get("models")
                .and_then(Value::as_array)?
                .iter()
                .filter_map(|m| {
                    let t = m.pointer("/transformation/translation").and_then(Value::as_array);
                    let at = |i: usize| t.and_then(|t| t.get(i)).and_then(Value::as_f64).unwrap_or(0.0);
                    Some((pick(m, ctx, depth + 1)?, [at(0), at(1), at(2)]))
                })
                .collect();
            match parts.len() {
                0 => None,
                1 if parts[0].1 == [0.0; 3] => Some(parts.remove(0).0),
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
        return ResolvedModel { kind: "flat".into(), layers, gui, particle, ..Default::default() };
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
        return ResolvedModel { kind: "block".into(), elements: resolved, gui, particle, ..Default::default() };
    }

    if builtin_entity {
        return ResolvedModel { kind: "special".into(), gui, particle, ..Default::default() };
    }

    ResolvedModel { kind: if particle.is_some() { "flat".into() } else { "missing".into() }, layers: particle.iter().cloned().collect(), gui, particle, ..Default::default() }
}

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
    special_texture_path(kind, texture, id)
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

fn shift(e: &mut Value, by: [f64; 3]) {
    for key in ["from", "to"] {
        if let Some(a) = e.get_mut(key).and_then(Value::as_array_mut) {
            for (i, v) in a.iter_mut().enumerate().take(3) {
                *v = Value::from(v.as_f64().unwrap_or(0.0) + by[i] * 16.0);
            }
        }
    }
    if let Some(a) = e.pointer_mut("/rotation/origin").and_then(Value::as_array_mut) {
        for (i, v) in a.iter_mut().enumerate().take(3) {
            *v = Value::from(v.as_f64().unwrap_or(0.0) + by[i] * 16.0);
        }
    }
}

fn from_picked(assets: &AssetStack, p: Picked, id: &str) -> ResolvedModel {
    if !p.parts.is_empty() {
        // composite (e.g. 26.3 beds: head + foot one block further): merge block parts
        let mut merged: Option<ResolvedModel> = None;
        for (part, by) in p.parts {
            let mut r = from_picked(assets, part, id);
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
    let (ns, path) = id.split_once(':').unwrap_or(("minecraft", &id));
    let item_def = assets.read_json(&format!("assets/{ns}/items/{path}.json"));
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
        let mut model = format!("{ns}:item/{path}");
        // trims on legacy (1.19.4–1.21.3) armor use overrides; pick the trim variant when it exists
        if let Some(mat) = &ctx.trim_material {
            let mat = mat.trim_start_matches("minecraft:");
            let candidate = format!("{ns}:item/{path}_{mat}_trim");
            if assets.read(&colors::model_path(&candidate)).is_some() {
                model = candidate;
            }
        }
        let mut r = resolve_model(assets, &model);
        r.tints = legacy_tints(&id);
        if r.kind == "special" || r.kind == "missing" {
            let kind = if path.ends_with("_bed") {
                Some("bed")
            } else if path == "shield" {
                Some("shield")
            } else if path.ends_with("shulker_box") {
                Some("shulker_box")
            } else if matches!(path, "chest" | "trapped_chest" | "ender_chest") {
                Some("chest")
            } else if path == "decorated_pot" {
                Some("decorated_pot")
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
    resolved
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
    fn block_items() {
        assert_eq!(super::block_item("carrots").as_deref(), Some("carrot"));
        assert_eq!(super::block_item("oak_wall_sign").as_deref(), Some("oak_sign"));
        assert_eq!(super::block_item("creeper_wall_head").as_deref(), Some("creeper_head"));
        assert_eq!(super::block_item("potted_dandelion").as_deref(), Some("dandelion"));
        assert_eq!(super::block_item("stone"), None);
    }
}
