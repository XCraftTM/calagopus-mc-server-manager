//! What an item stack tells the game's model selection: custom model data, damage, count, block
//! state, trim and the values of its components. The game reads these from the stack when an item
//! definition (`select`, `condition`, `range_dispatch`) or an older model's `overrides` pick a model;
//! the panel collects them when it reads the item, and sends them along with the model request.

use crate::nbt::{Compound, CompoundExt, Tag, json::to_json};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, utoipa::ToSchema)]
#[serde(default)]
pub struct ModelState {
    /// Components the stack sets (namespaced ids).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub components: Vec<String>,
    /// `custom_model_data` since 1.21.4: its four lists.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub floats: Vec<f64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub flags: Vec<bool>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub strings: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub colors: Vec<i64>,
    /// `CustomModelData` before 1.21.4 (an int, in the tag or as a component).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legacy_cmd: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub damage: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_damage: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_stack: Option<i64>,
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    pub block_state: IndexMap<String, String>,
    /// Small component values as JSON (for `select`/`condition` on components).
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    pub values: IndexMap<String, Value>,
    /// What a loaded crossbow holds: `arrow` or `rocket`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub charge_type: Option<String>,
    /// How full a bundle is (0..1).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fullness: Option<f64>,
}

/// Who holds the item, for properties that depend on the holder and its world (compass, clock,
/// dimension, the selected hotbar slot). Sent for items in a player's inventory.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, utoipa::ToSchema)]
#[serde(default)]
pub struct Holder {
    /// Dimension id (`minecraft:overworld`, …).
    pub dimension: String,
    pub pos: [f64; 3],
    /// Facing (degrees, like the game's yaw).
    pub yaw: f64,
    /// Entity type (`minecraft:player`).
    pub entity_type: Option<String>,
    /// The item is in the holder's selected hotbar slot.
    pub selected: bool,
    /// Time of day in ticks (0..24000) and days passed (moon phase).
    pub day_time: Option<i64>,
    pub day: Option<i64>,
    /// World spawn (what a plain compass points to, in the overworld).
    pub spawn: Option<[f64; 3]>,
    /// Last death (`recovery` compasses): dimension and position.
    pub last_death: Option<(String, [f64; 3])>,
}

/// The weight bundles give a stack: a 64th per item of a 64-stack, more for smaller stacks.
fn bundle_fullness(contents: &[Tag]) -> f64 {
    contents
        .iter()
        .filter_map(|t| match t {
            Tag::Compound(c) => Some(c),
            _ => None,
        })
        .map(|c| {
            let id = c.get_str("id").unwrap_or_default();
            let count = c.get("count").or_else(|| c.get("Count")).and_then(number).unwrap_or(1.0);
            let comps = c.get_compound("components");
            let max = comps.and_then(|cc| cc.get("minecraft:max_stack_size")).and_then(number).unwrap_or(if default_max_damage(id).is_some() { 1.0 } else { 64.0 });
            // a bundle inside weighs 4 plus its contents
            let nested = comps.and_then(|cc| cc.get_list("minecraft:bundle_contents")).map(|l| bundle_fullness(l) * 64.0 + 4.0);
            nested.unwrap_or(count * 64.0 / max.max(1.0)) / 64.0
        })
        .sum::<f64>()
        .min(1.0)
}

/// Components never compared by models (large or text): left out of `values`.
const SKIP_VALUES: &[&str] = &[
    "minecraft:container",
    "minecraft:bundle_contents",
    "minecraft:written_book_content",
    "minecraft:writable_book_content",
    "minecraft:lore",
    "minecraft:attribute_modifiers",
    "minecraft:charged_projectiles",
    "minecraft:bees",
    "minecraft:block_entity_data",
    "minecraft:entity_data",
    "minecraft:profile",
    "minecraft:debug_stick_state",
    "minecraft:recipes",
];

pub fn ns(id: &str) -> String {
    if id.contains(':') { id.to_string() } else { format!("minecraft:{id}") }
}

fn number(t: &Tag) -> Option<f64> {
    Some(match t {
        Tag::Byte(v) => *v as f64,
        Tag::Short(v) => *v as f64,
        Tag::Int(v) => *v as f64,
        Tag::Long(v) => *v as f64,
        Tag::Float(v) => *v as f64,
        Tag::Double(v) => *v,
        _ => return None,
    })
}

fn list(c: &Compound, key: &str) -> Vec<Tag> {
    match c.get(key) {
        Some(Tag::List(l)) => l.clone(),
        Some(Tag::IntArray(a)) => a.iter().map(|v| Tag::Int(*v)).collect(),
        Some(Tag::ByteArray(a)) => a.iter().map(|v| Tag::Byte(*v)).collect(),
        _ => Vec::new(),
    }
}

fn block_state_of(t: Option<&Tag>) -> IndexMap<String, String> {
    match t {
        Some(Tag::Compound(c)) => c
            .iter()
            .filter_map(|(k, v)| {
                let s = match v {
                    Tag::String(s) => s.clone(),
                    other => number(other).map(|n| (n as i64).to_string())?,
                };
                Some((k.clone(), s))
            })
            .collect(),
        _ => IndexMap::new(),
    }
}

impl ModelState {
    /// From an item stack's `components` (1.20.5+).
    pub fn from_components(c: &Compound, count: i64) -> Self {
        let mut s = ModelState { count: Some(count), ..Default::default() };
        for (k, v) in c {
            let key = ns(k.trim_start_matches('!'));
            if k.starts_with('!') {
                continue;
            }
            s.components.push(key.clone());
            if SKIP_VALUES.contains(&key.as_str()) {
                continue;
            }
            let json = to_json(v);
            if json.to_string().len() <= 512 {
                s.values.insert(key, json);
            }
        }
        match c.get("minecraft:custom_model_data") {
            Some(Tag::Compound(cmd)) => {
                s.floats = list(cmd, "floats").iter().filter_map(number).collect();
                s.flags = list(cmd, "flags").iter().filter_map(number).map(|n| n != 0.0).collect();
                s.strings = list(cmd, "strings").iter().filter_map(|t| t.as_str().map(str::to_string)).collect();
                s.colors = list(cmd, "colors")
                    .iter()
                    .filter_map(|t| match t {
                        // a colour is an int, or [r, g, b] in 0..1
                        Tag::List(rgb) if rgb.len() >= 3 => {
                            let ch = |i: usize| ((number(&rgb[i]).unwrap_or(0.0).clamp(0.0, 1.0) * 255.0).round() as i64) & 0xff;
                            Some((ch(0) << 16) | (ch(1) << 8) | ch(2))
                        }
                        other => number(other).map(|n| n as i64 & 0xffffff),
                    })
                    .collect();
            }
            Some(t) => s.legacy_cmd = number(t).map(|n| n as i64),
            None => {}
        }
        s.damage = c.get("minecraft:damage").and_then(number).map(|n| n as i64);
        s.max_damage = c.get("minecraft:max_damage").and_then(number).map(|n| n as i64);
        s.max_stack = c.get("minecraft:max_stack_size").and_then(number).map(|n| n as i64);
        s.block_state = block_state_of(c.get("minecraft:block_state"));
        if let Some(projectiles) = c.get_list("minecraft:charged_projectiles").filter(|l| !l.is_empty()) {
            let rocket = projectiles.iter().any(|p| matches!(p, Tag::Compound(p) if p.get_str("id").is_some_and(|id| id.ends_with("firework_rocket"))));
            s.charge_type = Some(if rocket { "rocket" } else { "arrow" }.into());
        }
        if let Some(contents) = c.get_list("minecraft:bundle_contents") {
            s.fullness = Some(bundle_fullness(contents));
        }
        s
    }

    /// From an item's `tag` (before 1.20.5).
    pub fn from_tag(tag: Option<&Compound>, count: i64) -> Self {
        let mut s = ModelState { count: Some(count), ..Default::default() };
        if let Some(tag) = tag {
            s.legacy_cmd = tag.get("CustomModelData").and_then(number).map(|n| n as i64);
            s.damage = tag.get("Damage").and_then(number).map(|n| n as i64);
            s.block_state = block_state_of(tag.get("BlockStateTag"));
        }
        s
    }

    pub fn has(&self, component: &str) -> bool {
        let c = ns(component);
        self.components.contains(&c)
    }

    /// Max durability: the stack's own, else the vanilla default for the item.
    pub fn max_damage_for(&self, id: &str) -> i64 {
        self.max_damage.unwrap_or_else(|| default_max_damage(id).unwrap_or(0))
    }

    /// Damage as the game's `damage` predicate/property sees it (0..1 of the durability).
    pub fn damage_fraction(&self, id: &str) -> f64 {
        let max = self.max_damage_for(id);
        if max <= 0 {
            return 0.0;
        }
        (self.damage.unwrap_or(0) as f64 / max as f64).clamp(0.0, 1.0)
    }

    pub fn max_stack_for(&self, id: &str) -> i64 {
        self.max_stack.unwrap_or(if default_max_damage(id).is_some() { 1 } else { 64 })
    }
}

/// Durability of vanilla items (when the stack doesn't carry `max_damage`).
pub fn default_max_damage(id: &str) -> Option<i64> {
    let path = id.trim_start_matches("minecraft:");
    let single = match path {
        "turtle_helmet" => 275,
        "elytra" => 432,
        "trident" => 250,
        "bow" => 384,
        "crossbow" => 465,
        "fishing_rod" => 64,
        "shears" => 238,
        "flint_and_steel" => 64,
        "shield" => 336,
        "carrot_on_a_stick" => 25,
        "warped_fungus_on_a_stick" => 100,
        "mace" => 500,
        "brush" => 64,
        "wolf_armor" => 64,
        _ => 0,
    };
    if single > 0 {
        return Some(single);
    }
    let (material, kind) = path.rsplit_once('_')?;
    let tier = |m: &str| match m {
        "wooden" => Some(59),
        "stone" => Some(131),
        "iron" => Some(250),
        "golden" => Some(32),
        "diamond" => Some(1561),
        "netherite" => Some(2031),
        "copper" => Some(190),
        _ => None,
    };
    let armor = |m: &str| -> Option<[i64; 4]> {
        Some(match m {
            "leather" => [55, 80, 75, 65],
            "chainmail" | "iron" => [165, 240, 225, 195],
            "golden" => [77, 112, 105, 91],
            "diamond" => [363, 528, 495, 429],
            "netherite" => [407, 592, 555, 481],
            "copper" => [121, 176, 165, 143],
            _ => return None,
        })
    };
    match kind {
        "sword" | "pickaxe" | "axe" | "shovel" | "hoe" | "spear" => tier(material),
        "helmet" => armor(material).map(|a| a[0]),
        "chestplate" => armor(material).map(|a| a[1]),
        "leggings" => armor(material).map(|a| a[2]),
        "boots" => armor(material).map(|a| a[3]),
        _ => None,
    }
}

/// `trim_type` of the trim materials (the override predicate of armor before 1.21.4).
pub fn trim_type(material: &str) -> f64 {
    match material.trim_start_matches("minecraft:") {
        "quartz" => 0.1,
        "iron" => 0.2,
        "netherite" => 0.3,
        "redstone" => 0.4,
        "copper" => 0.5,
        "gold" => 0.6,
        "emerald" => 0.7,
        "diamond" => 0.8,
        "lapis" => 0.9,
        "amethyst" => 1.0,
        "resin" => 1.1,
        _ => 0.0,
    }
}

/// Whether `actual` satisfies a component predicate's `value`: every key of an object is present
/// and matches (like the game's partial NBT match of `custom_data`); numbers may be a
/// `{min, max}` range; lists match when every wanted item is found.
pub fn partial_match(wanted: &Value, actual: &Value) -> bool {
    match (wanted, actual) {
        (Value::Object(w), Value::Number(n)) if w.contains_key("min") || w.contains_key("max") => {
            let n = n.as_f64().unwrap_or(0.0);
            w.get("min").and_then(Value::as_f64).is_none_or(|m| n >= m) && w.get("max").and_then(Value::as_f64).is_none_or(|m| n <= m)
        }
        (Value::Object(w), Value::Object(a)) => w.iter().all(|(k, v)| a.get(k).is_some_and(|x| partial_match(v, x))),
        (Value::Array(w), Value::Array(a)) => w.iter().all(|v| a.iter().any(|x| partial_match(v, x))),
        (Value::Number(w), Value::Number(a)) => (w.as_f64().unwrap_or(f64::NAN) - a.as_f64().unwrap_or(f64::NAN)).abs() < 1e-9,
        // booleans are bytes in NBT
        (Value::Bool(w), Value::Number(a)) => *w == (a.as_f64() != Some(0.0)),
        (Value::String(w), Value::String(a)) => w == a || ns(w) == ns(a),
        (w, a) => w == a,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nbt::snbt;

    #[test]
    fn state_from_components() {
        let c = snbt::parse_compound(
            r#"{"minecraft:custom_model_data":{floats:[3.0f],flags:[1b,0b],strings:["ruby"],colors:[16711680,[0.0f,1.0f,0.0f]]},"minecraft:damage":100,"minecraft:custom_data":{set:"fire"},"minecraft:block_state":{age:"3"}}"#,
        )
        .unwrap();
        let s = ModelState::from_components(&c, 2);
        assert_eq!(s.floats, vec![3.0]);
        assert_eq!(s.flags, vec![true, false]);
        assert_eq!(s.strings, vec!["ruby".to_string()]);
        assert_eq!(s.colors, vec![0xff0000, 0x00ff00]);
        assert_eq!(s.damage, Some(100));
        assert!(s.has("custom_data"));
        assert_eq!(s.block_state.get("age").map(String::as_str), Some("3"));
        assert!((s.damage_fraction("minecraft:diamond_sword") - 100.0 / 1561.0).abs() < 1e-9);
        assert_eq!(s.max_stack_for("minecraft:diamond_sword"), 1);
        assert!(partial_match(&serde_json::json!({ "set": "fire" }), &s.values["minecraft:custom_data"]));
        assert!(!partial_match(&serde_json::json!({ "set": "ice" }), &s.values["minecraft:custom_data"]));
        assert!(partial_match(&serde_json::json!({ "min": 50, "max": 150 }), &s.values["minecraft:damage"]));
        let legacy = snbt::parse_compound(r#"{"minecraft:custom_model_data":1001}"#).unwrap();
        assert_eq!(ModelState::from_components(&legacy, 1).legacy_cmd, Some(1001));
        assert_eq!(default_max_damage("minecraft:netherite_chestplate"), Some(592));
        assert_eq!(default_max_damage("minecraft:stick"), None);
    }
}
