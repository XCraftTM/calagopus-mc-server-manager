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

struct Picked {
    model: Option<String>,
    tints: Vec<Option<TintSource>>,
    special: Option<(String, Option<String>)>,
    base: Option<String>,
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
            special: None,
            base: None,
        }),
        "special" => {
            let m = v.get("model")?;
            let kind = m.get("type").and_then(Value::as_str).unwrap_or("").trim_start_matches("minecraft:").to_string();
            let texture = m.get("texture").and_then(Value::as_str).map(str::to_string).or_else(|| {
                // heads: `kind` names the skull type
                m.get("kind").and_then(Value::as_str).map(str::to_string)
            });
            Some(Picked {
                model: None,
                tints: Vec::new(),
                special: Some((kind, texture)),
                base: v.get("base").and_then(Value::as_str).map(str::to_string),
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
        "composite" => v
            .get("models")
            .and_then(Value::as_array)
            .and_then(|m| m.iter().find_map(|m| pick(m, ctx, depth + 1))),
        "bundle/selected_item" | "empty" => None,
        _ => v.get("model").and_then(|m| if m.is_object() { pick(m, ctx, depth + 1) } else { None }),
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
    let particle = textures.get("particle").map(|t| texture_path(t));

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

fn special_texture(kind: &str, texture: Option<&str>, id: &str) -> Option<String> {
    let name = id.trim_start_matches("minecraft:");
    Some(match kind {
        "shulker_box" => {
            let t = texture.unwrap_or("minecraft:shulker");
            let (ns, p) = t.split_once(':').unwrap_or(("minecraft", t));
            format!("assets/{ns}/textures/entity/shulker/{p}.png")
        }
        "chest" => {
            let t = texture.unwrap_or("minecraft:normal");
            let (ns, p) = t.split_once(':').unwrap_or(("minecraft", t));
            format!("assets/{ns}/textures/entity/chest/{p}.png")
        }
        "head" | "player_head" => match name {
            "skeleton_skull" => "assets/minecraft/textures/entity/skeleton/skeleton.png".into(),
            "wither_skeleton_skull" => "assets/minecraft/textures/entity/skeleton/wither_skeleton.png".into(),
            "zombie_head" => "assets/minecraft/textures/entity/zombie/zombie.png".into(),
            "creeper_head" => "assets/minecraft/textures/entity/creeper/creeper.png".into(),
            "piglin_head" => "assets/minecraft/textures/entity/piglin/piglin.png".into(),
            "dragon_head" => return None,
            _ => "assets/minecraft/textures/entity/player/wide/steve.png".into(),
        },
        _ => return None,
    })
}

pub fn resolve(assets: &AssetStack, id: &str, ctx: &Context) -> ResolvedModel {
    let id = ns_id(id);
    let (ns, path) = id.split_once(':').unwrap_or(("minecraft", &id));
    let item_def = assets.read_json(&format!("assets/{ns}/items/{path}.json"));

    let mut resolved = if let Some(def) = item_def {
        match def.get("model").and_then(|m| pick(m, ctx, 0)) {
            Some(Picked { special: Some((kind, texture)), base, .. }) => {
                let mut r = base.map(|b| resolve_model(assets, &b)).unwrap_or_default();
                r.special_texture = special_texture(&kind, texture.as_deref(), &id);
                r.special = Some(kind);
                r.kind = "special".into();
                r
            }
            Some(Picked { model: Some(model), tints, .. }) => {
                let mut r = resolve_model(assets, &model);
                r.tints = tints;
                r
            }
            _ => ResolvedModel { kind: "missing".into(), ..Default::default() },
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
            let kind = if path.ends_with("shulker_box") {
                Some("shulker_box")
            } else if matches!(path, "chest" | "trapped_chest" | "ender_chest") {
                Some("chest")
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
                r.special_texture = special_texture(kind, texture.as_deref(), &id);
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
    ids
}
