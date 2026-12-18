//! Minecraft 1.8–1.12: the data before "the flattening" of 1.13 (numeric block ids with metadata,
//! item ids plus damage values, numeric enchantments, potions and spawn eggs by damage value, flat
//! statistics). Old data is upgraded to the 1.13.2 format with the game's own tables (dumped from
//! its data fixers and run through them up to 1.13.2), so everything after that works like on a
//! 1.13 server, with 1.13.2's assets. Items the panel builds for an old server go the other way.

use crate::nbt::{Compound, CompoundExt, Tag};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::LazyLock;

/// 17w47a: item and block ids were flattened.
pub const DV_FLATTENING: i32 = 1451;
/// What legacy data is upgraded to (1.13.2), and the assets it is drawn with.
pub const DV_TARGET: i32 = 1631;
pub const ASSET_VERSION: &str = "1.13.2";
/// 1.8 and older have no data version; the game's data fixers call that 99.
pub const DV_NONE: i32 = 99;
/// 15w32a–c: potions by name instead of damage value (ItemPotionFix).
const DV_POTION_NAMES: i32 = 102;
/// Spawn eggs by EntityTag instead of damage value (ItemSpawnEggFix).
const DV_EGG_TAGS: i32 = 105;
/// 16w32a: namespaced entity ids ("minecraft:zombie" instead of "Zombie").
const DV_ENTITY_IDS: i32 = 704;

#[derive(Deserialize)]
struct Raw {
    blocks: Vec<Value>,
    block_defaults: Vec<Value>,
    items: HashMap<String, String>,
    item_damage_ids: Vec<String>,
    item_numeric_ids: HashMap<String, String>,
    potions: Vec<Option<String>>,
    spawn_egg_entities: Vec<Option<String>>,
    spawn_egg_items: HashMap<String, String>,
    enchantments: HashMap<String, String>,
    entity_ids: HashMap<String, String>,
    stats_skip: Vec<String>,
    stats_custom: HashMap<String, String>,
    stats_item_keys: HashMap<String, String>,
    stats_entity_keys: HashMap<String, String>,
    stats_entities: HashMap<String, String>,
}

#[derive(Clone, Debug)]
pub struct BlockState {
    pub name: String,
    pub properties: Vec<(String, String)>,
}

struct Tables {
    blocks: Vec<BlockState>,
    block_defaults: Vec<BlockState>,
    /// "minecraft:wool.14" → "minecraft:red_wool" (every old id with damage 0 too)
    items: HashMap<String, String>,
    /// "minecraft:red_wool" → ("minecraft:wool", 14)
    items_back: HashMap<String, (String, i16)>,
    damageable: Vec<String>,
    item_numeric: HashMap<i64, String>,
    potions: Vec<Option<String>>,
    egg_entities: Vec<Option<String>>,
    /// "minecraft:zombie" → "minecraft:zombie_spawn_egg"
    egg_items: HashMap<String, String>,
    enchantments: HashMap<i64, String>,
    /// "Zombie" → "minecraft:zombie"
    entity_ids: HashMap<String, String>,
    stats_skip: Vec<String>,
    stats_custom: HashMap<String, String>,
    stats_item_keys: HashMap<String, String>,
    stats_entity_keys: HashMap<String, String>,
    stats_entities: HashMap<String, String>,
}

fn state(v: &Value) -> BlockState {
    BlockState {
        name: v["Name"].as_str().unwrap_or("minecraft:air").to_string(),
        properties: v["Properties"]
            .as_object()
            .map(|p| p.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_string())).collect())
            .unwrap_or_default(),
    }
}

static TABLES: LazyLock<Tables> = LazyLock::new(|| {
    let gz = include_bytes!("../assets/legacy-1.13.2.json.gz");
    let json = crate::nbt::decompress(gz, 16 * 1024 * 1024).expect("legacy tables");
    let raw: Raw = serde_json::from_slice(&json).expect("legacy tables");
    let mut items_back = HashMap::new();
    // when several old items (or blocks) became the same item: the one with the same name
    // (redstone_ore, not lit_redstone_ore), then the lowest damage value
    let mut keys: Vec<(&String, &String)> = raw.items.iter().collect();
    keys.sort_by_key(|(k, new)| {
        let (id, dmg) = k.rsplit_once('.').unwrap_or((k, "0"));
        (id != new.as_str(), id.to_string(), dmg.parse::<i32>().unwrap_or(0))
    });
    for (key, new) in keys {
        let (id, dmg) = key.rsplit_once('.').unwrap_or((key, "0"));
        items_back.entry(new.clone()).or_insert_with(|| (id.to_string(), dmg.parse().unwrap_or(0)));
    }
    Tables {
        blocks: raw.blocks.iter().map(state).collect(),
        block_defaults: raw.block_defaults.iter().map(state).collect(),
        items: raw.items,
        items_back,
        damageable: raw.item_damage_ids,
        item_numeric: raw.item_numeric_ids.into_iter().filter_map(|(k, v)| Some((k.parse().ok()?, v))).collect(),
        potions: raw.potions,
        egg_entities: raw.spawn_egg_entities,
        egg_items: raw.spawn_egg_items,
        enchantments: raw.enchantments.into_iter().filter_map(|(k, v)| Some((k.parse().ok()?, v))).collect(),
        entity_ids: raw.entity_ids,
        stats_skip: raw.stats_skip,
        stats_custom: raw.stats_custom,
        stats_item_keys: raw.stats_item_keys,
        stats_entity_keys: raw.stats_entity_keys,
        stats_entities: raw.stats_entities,
    }
});

/// The data version of a release that has none in its files (1.8) or whose files the panel
/// couldn't read: known releases before 1.13.
pub fn data_version_for(version: &str) -> Option<i32> {
    let v = parse_version(version)?;
    Some(match v {
        (1, m, _) if m < 9 => DV_NONE,
        (1, 9, 0) => 169,
        (1, 9, 1) => 175,
        (1, 9, 2 | 3) => 176,
        (1, 9, _) => 184,
        (1, 10, 0) => 510,
        (1, 10, 1) => 511,
        (1, 10, _) => 512,
        (1, 11, 0) => 819,
        (1, 11, 1) => 921,
        (1, 11, _) => 922,
        (1, 12, 0) => 1139,
        (1, 12, 1) => 1241,
        (1, 12, _) => 1343,
        _ => return None,
    })
}

pub fn parse_version(version: &str) -> Option<(u32, u32, u32)> {
    let mut parts = version.split(['.', '-', ' ']).map(|p| p.parse::<u32>());
    let major = parts.next()?.ok()?;
    let minor = parts.next()?.ok()?;
    let patch = parts.next().and_then(Result::ok).unwrap_or(0);
    Some((major, minor, patch))
}

/// True for 1.12.2 and older.
pub fn is_legacy_version(version: &str) -> bool {
    matches!(parse_version(version), Some((1, m, _)) if m < 13)
}

// ------------------------------------------------------------------------------------------------
// blocks

/// The 1.13.2 block state of an old block id and metadata (`Blocks`/`Add`/`Data` of old chunks).
pub fn block_state(id: u16, meta: u8) -> &'static BlockState {
    let t = &*TABLES;
    let index = ((id as usize) << 4) | (meta as usize & 15);
    match t.blocks.get(index) {
        Some(s) if s.name != "minecraft:air" || id == 0 => s,
        _ => t.block_defaults.get(id as usize).unwrap_or(&t.blocks[0]),
    }
}

// ------------------------------------------------------------------------------------------------
// items

fn flatten(id: &str, damage: i32) -> Option<&'static str> {
    let t = &*TABLES;
    t.items
        .get(&format!("{id}.{damage}"))
        .or_else(|| t.items.get(&format!("{id}.0")))
        .map(String::as_str)
}

/// Old item stacks have their damage value (or a numeric id) at the top level.
pub fn is_legacy_item(item: &Compound) -> bool {
    item.contains_key("Damage") || matches!(item.get("id"), Some(Tag::Short(_) | Tag::Int(_)))
}

fn entity_id(old: &str) -> String {
    TABLES
        .entity_ids
        .get(old)
        .cloned()
        .unwrap_or_else(|| if old.contains(':') { old.to_string() } else { format!("minecraft:{}", old.to_ascii_lowercase()) })
}

fn text_json(s: &str) -> Tag {
    Tag::String(serde_json::json!({ "text": s }).to_string())
}

/// An item stack of 1.12.2 or older in the format of 1.13.2.
pub fn upgrade_item(item: &Compound) -> Compound {
    let t = &*TABLES;
    let mut c = item.clone();
    let mut id = match c.get("id") {
        Some(Tag::String(s)) => crate::mc::item::normalize_id(s),
        Some(other) => other.as_i64().and_then(|n| t.item_numeric.get(&n)).cloned().unwrap_or_else(|| "minecraft:air".into()),
        None => "minecraft:air".into(),
    };
    let damage = c.shift_remove("Damage").and_then(|d| d.as_i64()).unwrap_or(0) as i32;
    let mut tag = c.get_compound("tag").cloned().unwrap_or_default();

    // potions by damage value (1.8): bit 14 is "splash", the low 7 bits the kind
    if id == "minecraft:potion" && !tag.contains_key("Potion") {
        let kind = t.potions.get((damage & 127) as usize).cloned().flatten().unwrap_or_else(|| "minecraft:water".into());
        tag.insert("Potion".into(), Tag::String(kind));
        if damage & 16384 != 0 {
            id = "minecraft:splash_potion".into();
        }
    }
    // spawn eggs: the entity by damage value (1.8) or EntityTag, then one item per entity (1.13)
    if id == "minecraft:spawn_egg" {
        let mut entity_tag = tag.get_compound("EntityTag").cloned().unwrap_or_default();
        let old = entity_tag.get_str("id").map(str::to_string).or_else(|| t.egg_entities.get((damage & 255) as usize).cloned().flatten());
        let entity = old.map(|o| entity_id(&o)).unwrap_or_else(|| "minecraft:pig".into());
        id = t.egg_items.get(&entity).cloned().unwrap_or_else(|| "minecraft:pig_spawn_egg".into());
        entity_tag.shift_remove("id");
        if entity_tag.is_empty() {
            tag.shift_remove("EntityTag");
        } else {
            tag.insert("EntityTag".into(), Tag::Compound(entity_tag));
        }
    } else if let Some(new) = flatten(&id, damage) {
        let old = id.clone();
        id = new.to_string();
        if t.damageable.contains(&old) && damage != 0 {
            tag.insert("Damage".into(), Tag::Int(damage));
        }
    } else if damage != 0 {
        // unknown pre-1.13 damage/meta value: keep it so downgrade_item puts it back
        tag.insert("Damage".into(), Tag::Int(damage));
    }
    // numeric enchantments
    for (from, to) in [("ench", "Enchantments"), ("StoredEnchantments", "StoredEnchantments")] {
        if let Some(list) = tag.get_list(from).cloned() {
            let fixed: Vec<Tag> = list
                .iter()
                .filter_map(Tag::as_compound)
                .map(|e| {
                    let mut e = e.clone();
                    if let Some(n) = e.get("id").and_then(Tag::as_i64)
                        && let Some(name) = t.enchantments.get(&n)
                    {
                        e.insert("id".into(), Tag::String(name.clone()));
                    }
                    Tag::Compound(e)
                })
                .collect();
            tag.shift_remove(from);
            tag.insert(to.into(), Tag::List(fixed));
        }
    }
    // names and lore were plain strings with § codes (JSON text since 1.13 / 1.14)
    if let Some(display) = tag.get("display").and_then(Tag::as_compound).cloned() {
        let mut display = display;
        if let Some(Tag::String(name)) = display.get("Name").cloned() {
            display.insert("Name".into(), text_json(&name));
        }
        if let Some(lore) = display.get_list("Lore").cloned() {
            display.insert("Lore".into(), Tag::List(lore.iter().map(|l| l.as_str().map(text_json).unwrap_or_else(|| l.clone())).collect()));
        }
        tag.insert("display".into(), Tag::Compound(display));
    }
    // banners: the colour numbers were dye damage values (0 = black), now dye colours (0 = white)
    if id.ends_with("_banner")
        && let Some(Tag::Compound(be)) = tag.get_mut("BlockEntityTag")
    {
        be.shift_remove("Base");
        if let Some(Tag::List(patterns)) = be.get_mut("Patterns") {
            for p in patterns.iter_mut() {
                if let Some(p) = p.as_compound_mut()
                    && let Some(c) = p.get("Color").and_then(Tag::as_i64)
                {
                    p.insert("Color".into(), Tag::Int(15 - c as i32));
                }
            }
        }
    }
    // shulker boxes (1.11–1.12) and other containers: their items too
    if let Some(Tag::Compound(be)) = tag.get_mut("BlockEntityTag")
        && let Some(Tag::List(items)) = be.get_mut("Items")
    {
        for it in items.iter_mut() {
            if let Some(inner) = it.as_compound()
                && is_legacy_item(inner)
            {
                *it = Tag::Compound(upgrade_item(inner));
            }
        }
    }
    c.insert("id".into(), Tag::String(id));
    if tag.is_empty() {
        c.shift_remove("tag");
    } else {
        c.insert("tag".into(), Tag::Compound(tag));
    }
    c
}

fn legacy_text(tag: &Tag) -> Option<Tag> {
    let s = tag.as_str()?;
    let value: Value = serde_json::from_str(s).unwrap_or_else(|_| Value::String(s.to_string()));
    Some(Tag::String(crate::mc::text::to_legacy(&value)))
}

/// A 1.13.2 item stack for a server of data version `dv` (before 1.13).
pub fn downgrade_item(item: &Compound, dv: i32) -> Compound {
    let t = &*TABLES;
    let mut c = item.clone();
    let id = c.get_str("id").map(crate::mc::item::normalize_id).unwrap_or_else(|| "minecraft:air".into());
    let mut tag = c.get_compound("tag").cloned().unwrap_or_default();
    let (mut old_id, mut damage) = t.items_back.get(&id).cloned().unwrap_or((id.clone(), 0));
    if let Some(d) = tag.shift_remove("Damage").and_then(|d| d.as_i64()) {
        damage = d as i16;
    }
    // potions
    if matches!(id.as_str(), "minecraft:potion" | "minecraft:splash_potion" | "minecraft:lingering_potion") && dv < DV_POTION_NAMES {
        let kind = tag.shift_remove("Potion").and_then(|p| p.as_str().map(str::to_string)).unwrap_or_else(|| "minecraft:water".into());
        // drinkable potions have bit 13, splash potions bit 14; the "extended" variants sit higher up
        let index = t.potions.iter().position(|p| p.as_deref() == Some(kind.as_str())).unwrap_or(0) as i16;
        old_id = "minecraft:potion".into();
        damage = index | if id == "minecraft:potion" { 8192 } else { 16384 };
    }
    // spawn eggs
    if let Some(entity) = t.egg_items.iter().find(|(_, item)| **item == id).map(|(e, _)| e.clone()) {
        old_id = "minecraft:spawn_egg".into();
        let old_name = t.entity_ids.iter().find(|(_, v)| **v == entity).map(|(k, _)| k.clone());
        if dv < DV_EGG_TAGS {
            damage = old_name
                .as_ref()
                .and_then(|n| t.egg_entities.iter().position(|e| e.as_deref() == Some(n.as_str())))
                .unwrap_or(90) as i16;
        } else {
            let mut entity_tag = tag.get_compound("EntityTag").cloned().unwrap_or_default();
            let name = if dv < DV_ENTITY_IDS { old_name.unwrap_or_else(|| entity.clone()) } else { entity.clone() };
            entity_tag.insert("id".into(), Tag::String(name));
            tag.insert("EntityTag".into(), Tag::Compound(entity_tag));
        }
    }
    // enchantments by number
    for (from, to) in [("Enchantments", "ench"), ("StoredEnchantments", "StoredEnchantments")] {
        if let Some(list) = tag.get_list(from).cloned() {
            let fixed: Vec<Tag> = list
                .iter()
                .filter_map(Tag::as_compound)
                .filter_map(|e| {
                    let name = crate::mc::item::normalize_id(e.get_str("id")?);
                    let n = t.enchantments.iter().find(|(_, v)| **v == name).map(|(k, _)| *k)?;
                    let mut out = Compound::new();
                    out.insert("id".into(), Tag::Short(n as i16));
                    out.insert("lvl".into(), Tag::Short(e.get_i64("lvl").unwrap_or(1) as i16));
                    Some(Tag::Compound(out))
                })
                .collect();
            tag.shift_remove(from);
            if !fixed.is_empty() {
                tag.insert(to.into(), Tag::List(fixed));
            }
        }
    }
    if let Some(mut display) = tag.get_compound("display").cloned() {
        if let Some(name) = display.get("Name").and_then(legacy_text) {
            display.insert("Name".into(), name);
        }
        if let Some(lore) = display.get_list("Lore").cloned() {
            display.insert("Lore".into(), Tag::List(lore.iter().map(|l| legacy_text(l).unwrap_or_else(|| l.clone())).collect()));
        }
        tag.insert("display".into(), Tag::Compound(display));
    }
    if id.ends_with("_banner")
        && let Some(Tag::Compound(be)) = tag.get_mut("BlockEntityTag")
        && let Some(Tag::List(patterns)) = be.get_mut("Patterns")
    {
        for p in patterns.iter_mut() {
            if let Some(p) = p.as_compound_mut()
                && let Some(col) = p.get("Color").and_then(Tag::as_i64)
            {
                p.insert("Color".into(), Tag::Int(15 - col as i32));
            }
        }
    }
    if let Some(Tag::Compound(be)) = tag.get_mut("BlockEntityTag")
        && let Some(Tag::List(items)) = be.get_mut("Items")
    {
        for it in items.iter_mut() {
            if let Some(inner) = it.as_compound()
                && !is_legacy_item(inner)
            {
                *it = Tag::Compound(downgrade_item(inner, dv));
            }
        }
    }
    let count = c.get_i64("Count").or_else(|| c.get_i64("count")).unwrap_or(1);
    c.shift_remove("count");
    c.insert("id".into(), Tag::String(old_id));
    c.insert("Count".into(), Tag::Byte(count.clamp(1, 64) as i8));
    c.insert("Damage".into(), Tag::Short(damage));
    if tag.is_empty() {
        c.shift_remove("tag");
    } else {
        c.insert("tag".into(), Tag::Compound(tag));
    }
    c
}

/// Whether an old server has this item at all (the 1.13.2 ids that old items became).
pub fn has_item(id: &str) -> bool {
    TABLES.items_back.contains_key(id) || TABLES.egg_items.values().any(|v| v == id) || matches!(id, "minecraft:splash_potion")
}

// ------------------------------------------------------------------------------------------------
// statistics

fn upgrade_stat_item(name: &str) -> String {
    let id = name.replacen('.', ":", 1);
    flatten(&id, 0).map(str::to_string).unwrap_or(id)
}

fn upgrade_stat_block(name: &str) -> String {
    let id = name.replacen('.', ":", 1);
    // the block of that old name with metadata 0
    let t = &*TABLES;
    t.items.get(&format!("{id}.0")).cloned().unwrap_or(id)
}

/// Old flat statistics (`{"stat.walkOneCm": 5, "stat.mineBlock.minecraft.stone": 3, ...}`) in the
/// 1.13 format (`{"stats": {"minecraft:custom": {"minecraft:walk_one_cm": 5}, ...}}`). Achievements
/// are left out (see [`achievements`]).
pub fn upgrade_stats(old: &serde_json::Map<String, Value>) -> Value {
    let t = &*TABLES;
    let mut stats: serde_json::Map<String, Value> = serde_json::Map::new();
    let mut put = |kind: &str, key: String, value: &Value| {
        let Some(n) = value.as_i64() else { return };
        let entry = stats.entry(kind.to_string()).or_insert_with(|| Value::Object(Default::default()));
        if let Some(map) = entry.as_object_mut() {
            let sum = map.get(&key).and_then(Value::as_i64).unwrap_or(0) + n;
            map.insert(key, Value::from(sum));
        }
    };
    'next: for (key, value) in old {
        if t.stats_skip.contains(key) || key.starts_with("achievement.") {
            continue;
        }
        if let Some(custom) = t.stats_custom.get(key) {
            put("minecraft:custom", custom.clone(), value);
            continue;
        }
        if let Some(rest) = key.strip_prefix("stat.mineBlock.") {
            put("minecraft:mined", upgrade_stat_block(rest), value);
            continue;
        }
        for (prefix, kind) in &t.stats_item_keys {
            if let Some(rest) = key.strip_prefix(prefix.as_str()).and_then(|r| r.strip_prefix('.')) {
                put(kind, upgrade_stat_item(rest), value);
                continue 'next;
            }
        }
        for (prefix, kind) in &t.stats_entity_keys {
            if let Some(rest) = key.strip_prefix(prefix.as_str()).and_then(|r| r.strip_prefix('.')) {
                let entity = t.stats_entities.get(rest).cloned().unwrap_or_else(|| entity_id(rest));
                put(kind, entity, value);
                continue 'next;
            }
        }
    }
    serde_json::json!({ "stats": stats, "DataVersion": DV_TARGET })
}

/// Achievements (1.8–1.11): `achievement.<id>` → done (and the progress of exploreAllBiomes).
pub fn achievements(old: &serde_json::Map<String, Value>) -> Vec<(String, bool, Vec<String>)> {
    old.iter()
        .filter_map(|(k, v)| {
            let id = k.strip_prefix("achievement.")?;
            let done = v.as_i64().map(|n| n > 0).or_else(|| v["value"].as_i64().map(|n| n > 0)).unwrap_or(false);
            let progress = v["progress"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
            Some((id.to_string(), done, progress))
        })
        .collect()
}

/// id, title, description, icon (1.13.2 item), parent, challenge
pub type Achievement = (&'static str, &'static str, &'static str, &'static str, Option<&'static str>, bool);

/// The achievements of 1.8–1.11.
pub const ACHIEVEMENTS: &[Achievement] = &[
    ("openInventory", "Taking Inventory", "Press 'E' to open your inventory.", "minecraft:book", None, false),
    ("mineWood", "Getting Wood", "Attack a tree until a block of wood pops out", "minecraft:oak_log", Some("openInventory"), false),
    ("buildWorkBench", "Benchmarking", "Craft a workbench with four blocks of planks", "minecraft:crafting_table", Some("mineWood"), false),
    ("buildPickaxe", "Time to Mine!", "Use planks and sticks to make a pickaxe", "minecraft:wooden_pickaxe", Some("buildWorkBench"), false),
    ("buildFurnace", "Hot Topic", "Construct a furnace out of eight cobblestone blocks", "minecraft:furnace", Some("buildPickaxe"), false),
    ("acquireIron", "Acquire Hardware", "Smelt an iron ingot", "minecraft:iron_ingot", Some("buildFurnace"), false),
    ("buildHoe", "Time to Farm!", "Use planks and sticks to make a hoe", "minecraft:wooden_hoe", Some("buildWorkBench"), false),
    ("makeBread", "Bake Bread", "Turn wheat into bread", "minecraft:bread", Some("buildHoe"), false),
    ("bakeCake", "The Lie", "Wheat, sugar, milk and eggs!", "minecraft:cake", Some("buildHoe"), false),
    ("buildBetterPickaxe", "Getting an Upgrade", "Construct a better pickaxe", "minecraft:stone_pickaxe", Some("buildPickaxe"), false),
    ("cookFish", "Delicious Fish", "Catch and cook fish!", "minecraft:cooked_cod", Some("buildFurnace"), false),
    ("onARail", "On A Rail", "Travel by minecart at least 1 km from where you started", "minecraft:rail", Some("acquireIron"), true),
    ("buildSword", "Time to Strike!", "Use planks and sticks to make a sword", "minecraft:wooden_sword", Some("buildWorkBench"), false),
    ("killEnemy", "Monster Hunter", "Attack and destroy a monster", "minecraft:bone", Some("buildSword"), false),
    ("killCow", "Cow Tipper", "Harvest some leather", "minecraft:leather", Some("buildSword"), false),
    ("flyPig", "When Pigs Fly", "Fly a pig off a cliff", "minecraft:saddle", Some("killCow"), true),
    ("snipeSkeleton", "Sniper Duel", "Kill a skeleton with an arrow from more than 50 meters", "minecraft:bow", Some("killEnemy"), true),
    ("diamonds", "DIAMONDS!", "Acquire diamonds with your iron tools", "minecraft:diamond", Some("acquireIron"), false),
    ("diamondsToYou", "Diamonds to you!", "Throw diamonds at another player.", "minecraft:diamond", Some("diamonds"), false),
    ("portal", "We Need to Go Deeper", "Build a portal to the Nether", "minecraft:obsidian", Some("diamonds"), false),
    ("ghast", "Return to Sender", "Destroy a Ghast with a fireball", "minecraft:ghast_tear", Some("portal"), true),
    ("blazeRod", "Into Fire", "Relieve a Blaze of its rod", "minecraft:blaze_rod", Some("portal"), false),
    ("potion", "Local Brewery", "Brew a potion", "minecraft:potion", Some("blazeRod"), false),
    ("theEnd", "The End?", "Locate the End", "minecraft:ender_eye", Some("blazeRod"), true),
    ("theEnd2", "The End.", "Defeat the Ender Dragon", "minecraft:dragon_egg", Some("theEnd"), true),
    ("enchantments", "Enchanter", "Use a book, obsidian and diamonds to construct an enchantment table", "minecraft:enchanting_table", Some("diamonds"), false),
    ("overkill", "Overkill", "Deal nine hearts of damage in a single hit", "minecraft:diamond_sword", Some("enchantments"), true),
    ("bookcase", "Librarian", "Build some bookshelves to improve your enchantment table", "minecraft:bookshelf", Some("enchantments"), false),
    ("breedCow", "Repopulation", "Breed two cows with wheat", "minecraft:wheat", Some("killCow"), false),
    ("spawnWither", "The Beginning?", "Spawn the Wither", "minecraft:wither_skeleton_skull", Some("theEnd2"), false),
    ("killWither", "The Beginning.", "Kill the Wither", "minecraft:nether_star", Some("spawnWither"), false),
    ("fullBeacon", "Beaconator", "Create a full beacon", "minecraft:beacon", Some("killWither"), true),
    ("exploreAllBiomes", "Adventuring Time", "Discover all biomes", "minecraft:diamond_boots", Some("theEnd"), true),
    ("overpowered", "Overpowered", "Build a Notch apple", "minecraft:enchanted_golden_apple", Some("buildBetterPickaxe"), true),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nbt::snbt;

    #[test]
    fn upgrades_old_items() {
        let wool = upgrade_item(&snbt::parse_compound(r#"{id:"minecraft:wool",Count:12b,Damage:14s}"#).unwrap());
        assert_eq!(wool.get_str("id"), Some("minecraft:red_wool"));
        assert!(!wool.contains_key("Damage"));
        let sword = upgrade_item(
            &snbt::parse_compound(r#"{id:"minecraft:diamond_sword",Count:1b,Damage:5s,tag:{ench:[{id:16s,lvl:5s}],display:{Name:"§bExcalibur"}}}"#)
                .unwrap(),
        );
        let tag = sword.get_compound("tag").unwrap();
        assert_eq!(tag.get_i64("Damage"), Some(5));
        assert_eq!(tag.get_list("Enchantments").unwrap()[0].as_compound().unwrap().get_str("id"), Some("minecraft:sharpness"));
        assert_eq!(tag.get_compound("display").unwrap().get_str("Name"), Some(r#"{"text":"§bExcalibur"}"#));
        let potion = upgrade_item(&snbt::parse_compound(r#"{id:"minecraft:potion",Count:1b,Damage:16386s}"#).unwrap());
        assert_eq!(potion.get_str("id"), Some("minecraft:splash_potion"));
        assert_eq!(potion.get_compound("tag").unwrap().get_str("Potion"), Some("minecraft:swiftness"));
        let egg = upgrade_item(&snbt::parse_compound(r#"{id:"minecraft:spawn_egg",Count:1b,Damage:54s}"#).unwrap());
        assert_eq!(egg.get_str("id"), Some("minecraft:zombie_spawn_egg"));
        let fish = upgrade_item(&snbt::parse_compound(r#"{id:"minecraft:fish",Count:1b,Damage:2s}"#).unwrap());
        assert_eq!(fish.get_str("id"), Some("minecraft:tropical_fish"));
        let numeric = upgrade_item(&snbt::parse_compound(r#"{id:35s,Count:1b,Damage:1s}"#).unwrap());
        assert_eq!(numeric.get_str("id"), Some("minecraft:orange_wool"));
    }

    #[test]
    fn downgrades_items_for_old_servers() {
        let wool = downgrade_item(&snbt::parse_compound(r#"{id:"minecraft:red_wool",Count:3b}"#).unwrap(), DV_NONE);
        assert_eq!(wool.get_str("id"), Some("minecraft:wool"));
        assert_eq!(wool.get_i64("Damage"), Some(14));
        let sword = downgrade_item(
            &snbt::parse_compound(r#"{id:"minecraft:diamond_sword",Count:1b,tag:{Damage:7,Enchantments:[{id:"minecraft:sharpness",lvl:3s}],display:{Name:'{"text":"Old","color":"gold","bold":true}'}}}"#)
                .unwrap(),
            1343,
        );
        assert_eq!(sword.get_i64("Damage"), Some(7));
        let tag = sword.get_compound("tag").unwrap();
        assert_eq!(tag.get_list("ench").unwrap()[0].as_compound().unwrap().get_i64("id"), Some(16));
        assert_eq!(tag.get_compound("display").unwrap().get_str("Name"), Some("§6§lOld"));
        let potion = downgrade_item(&snbt::parse_compound(r#"{id:"minecraft:splash_potion",Count:1b,tag:{Potion:"minecraft:swiftness"}}"#).unwrap(), DV_NONE);
        assert_eq!((potion.get_str("id"), potion.get_i64("Damage")), (Some("minecraft:potion"), Some(16386)));
        let egg = downgrade_item(&snbt::parse_compound(r#"{id:"minecraft:zombie_spawn_egg",Count:1b}"#).unwrap(), 1343);
        assert_eq!(egg.get_compound("tag").unwrap().get_compound("EntityTag").unwrap().get_str("id"), Some("minecraft:zombie"));
        let egg = downgrade_item(&snbt::parse_compound(r#"{id:"minecraft:zombie_spawn_egg",Count:1b}"#).unwrap(), DV_NONE);
        assert_eq!(egg.get_i64("Damage"), Some(54));
        let ore = downgrade_item(&snbt::parse_compound(r#"{id:"minecraft:redstone_ore",Count:1b}"#).unwrap(), 1343);
        assert_eq!(ore.get_str("id"), Some("minecraft:redstone_ore"));
        let lantern = downgrade_item(&snbt::parse_compound(r#"{id:"minecraft:jack_o_lantern",Count:1b}"#).unwrap(), 1343);
        assert_eq!(lantern.get_str("id"), Some("minecraft:lit_pumpkin"));
        assert!(has_item("minecraft:red_shulker_box") && has_item("minecraft:totem_of_undying") && !has_item("minecraft:trident"));
    }

    #[test]
    fn old_chunks_and_stats() {
        assert_eq!(block_state(35, 14).name, "minecraft:red_wool");
        assert_eq!(block_state(2, 0).name, "minecraft:grass_block");
        assert_eq!(block_state(90, 1).name, "minecraft:nether_portal");
        let old: serde_json::Map<String, Value> = serde_json::from_str(
            r#"{"stat.playOneMinute":665,"stat.mineBlock.minecraft.stone":3,"stat.killEntity.Zombie":2,"stat.useItem.minecraft.wool":1,"achievement.openInventory":1}"#,
        )
        .unwrap();
        let s = upgrade_stats(&old);
        assert_eq!(s["stats"]["minecraft:custom"]["minecraft:play_one_minute"], 665);
        assert_eq!(s["stats"]["minecraft:mined"]["minecraft:stone"], 3);
        assert_eq!(s["stats"]["minecraft:killed"]["minecraft:zombie"], 2);
        assert_eq!(s["stats"]["minecraft:used"]["minecraft:white_wool"], 1);
        assert_eq!(achievements(&old), vec![("openInventory".to_string(), true, vec![])]);
        assert_eq!(data_version_for("1.8.8"), Some(DV_NONE));
        assert_eq!(data_version_for("1.12.2"), Some(1343));
        assert_eq!(data_version_for("1.13"), None);
    }
}
