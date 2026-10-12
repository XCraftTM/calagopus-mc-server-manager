//! Player data (`<uuid>.dat`): reading into a view model, applying edits, inventory operations.

use crate::{
    mc::item::{self, DV_NBT_TEXT, EffectInstance, ItemSpec, ItemView},
    nbt::{Compound, CompoundExt, Tag},
};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, Default, utoipa::ToSchema)]
pub struct Abilities {
    pub flying: bool,
    pub may_fly: bool,
    pub instabuild: bool,
    pub invulnerable: bool,
    pub may_build: bool,
    pub walk_speed: f32,
    pub fly_speed: f32,
}

#[derive(Serialize, Deserialize, Clone, Debug, utoipa::ToSchema)]
pub struct AttributeModifier {
    pub id: String,
    pub amount: f64,
    pub operation: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, utoipa::ToSchema)]
pub struct AttributeView {
    pub id: String,
    pub base: f64,
    pub value: f64,
    pub modifiers: Vec<AttributeModifier>,
}

#[derive(Serialize, Deserialize, Clone, Debug, utoipa::ToSchema)]
pub struct Location {
    pub dimension: String,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: Option<f32>,
    pub forced: Option<bool>,
}

#[derive(Serialize, Clone, Debug, Default, utoipa::ToSchema)]
pub struct Equipment {
    pub head: Option<ItemView>,
    pub chest: Option<ItemView>,
    pub legs: Option<ItemView>,
    pub feet: Option<ItemView>,
    pub offhand: Option<ItemView>,
    pub body: Option<ItemView>,
}

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct PlayerView {
    pub uuid: uuid::Uuid,
    pub name: Option<String>,
    pub data_version: i32,
    pub dimension: String,
    pub pos: [f64; 3],
    pub rotation: [f32; 2],
    pub health: f32,
    pub max_health: f64,
    pub absorption: f32,
    pub food: i32,
    pub saturation: f32,
    pub exhaustion: f32,
    pub xp_level: i32,
    pub xp_progress: f32,
    pub xp_total: i32,
    pub score: i32,
    pub gamemode: String,
    pub previous_gamemode: Option<String>,
    pub abilities: Abilities,
    pub air: i32,
    pub fire: i32,
    pub on_ground: bool,
    pub fall_flying: bool,
    pub selected_slot: i32,
    pub effects: Vec<EffectInstance>,
    pub attributes: Vec<AttributeView>,
    pub respawn: Option<Location>,
    pub last_death: Option<Location>,
    pub first_played: Option<i64>,
    pub last_played: Option<i64>,
    pub inventory: Vec<ItemView>,
    pub equipment: Equipment,
    pub ender_chest: Vec<ItemView>,
    pub recipe_count: usize,
}

pub fn gamemode_name(id: i64) -> &'static str {
    match id {
        1 => "creative",
        2 => "adventure",
        3 => "spectator",
        _ => "survival",
    }
}

pub fn gamemode_id(name: &str) -> Option<i32> {
    match name {
        "survival" => Some(0),
        "creative" => Some(1),
        "adventure" => Some(2),
        "spectator" => Some(3),
        _ => None,
    }
}

fn op_name(op: &Tag) -> String {
    match op {
        Tag::String(s) => s.clone(),
        other => match other.as_i64().unwrap_or(0) {
            1 => "add_multiplied_base".into(),
            2 => "add_multiplied_total".into(),
            _ => "add_value".into(),
        },
    }
}

fn read_attributes(root: &Compound) -> Vec<AttributeView> {
    let list = root.get_list("attributes").or_else(|| root.get_list("Attributes"));
    let Some(list) = list else { return Vec::new() };
    list.iter()
        .filter_map(Tag::as_compound)
        .map(|a| {
            let id = a.get_str("id").or_else(|| a.get_str("Name")).unwrap_or_default();
            let id = item::normalize_id(&id.replace("generic.", "").replace("player.", ""));
            let base = a.get_f64("base").or_else(|| a.get_f64("Base")).unwrap_or_default();
            let modifiers: Vec<AttributeModifier> = a
                .get_list("modifiers")
                .or_else(|| a.get_list("Modifiers"))
                .map(|l| {
                    l.iter()
                        .filter_map(Tag::as_compound)
                        .map(|m| AttributeModifier {
                            id: m.get_str("id").or_else(|| m.get_str("Name")).unwrap_or_default().to_string(),
                            amount: m.get_f64("amount").or_else(|| m.get_f64("Amount")).unwrap_or_default(),
                            operation: m
                                .get("operation")
                                .or_else(|| m.get("Operation"))
                                .map(op_name)
                                .unwrap_or_else(|| "add_value".into()),
                        })
                        .collect()
                })
                .unwrap_or_default();
            let mut value = base;
            for m in modifiers.iter().filter(|m| m.operation == "add_value") {
                value += m.amount;
            }
            let base_mult: f64 = modifiers.iter().filter(|m| m.operation == "add_multiplied_base").map(|m| m.amount).sum();
            value += value * base_mult;
            for m in modifiers.iter().filter(|m| m.operation == "add_multiplied_total") {
                value *= 1.0 + m.amount;
            }
            AttributeView { id, base, value, modifiers }
        })
        .collect()
}

fn int_pos(t: Option<&Tag>) -> Option<[f64; 3]> {
    let v = t?.as_int_vec()?;
    (v.len() == 3).then(|| [v[0] as f64, v[1] as f64, v[2] as f64])
}

fn read_respawn(root: &Compound) -> Option<Location> {
    if let Some(r) = root.get_compound("respawn") {
        let p = int_pos(r.get("pos"))?;
        return Some(Location {
            dimension: r.get_str("dimension").unwrap_or("minecraft:overworld").to_string(),
            x: p[0],
            y: p[1],
            z: p[2],
            yaw: r.get_f64("yaw").or_else(|| r.get_f64("angle")).map(|v| v as f32),
            forced: r.get_bool("forced"),
        });
    }
    Some(Location {
        dimension: root.get_str("SpawnDimension").unwrap_or("minecraft:overworld").to_string(),
        x: root.get_i64("SpawnX")? as f64,
        y: root.get_i64("SpawnY")? as f64,
        z: root.get_i64("SpawnZ")? as f64,
        yaw: root.get_f64("SpawnAngle").map(|v| v as f32),
        forced: root.get_bool("SpawnForced"),
    })
}

fn items_in(list: Option<&Vec<Tag>>, filter: impl Fn(i32) -> Option<i32>) -> Vec<ItemView> {
    list.map(|l| {
        l.iter()
            .filter_map(Tag::as_compound)
            .filter_map(|c| {
                let slot = filter(c.get_i64("Slot").unwrap_or(-1) as i32)?;
                Some(item::view(c, Some(slot)))
            })
            .collect()
    })
    .unwrap_or_default()
}

pub fn data_version(root: &Compound) -> i32 {
    root.get_i64("DataVersion").unwrap_or(0) as i32
}

/// Whether armor and off hand live in the `equipment` compound (1.21.5+) or in `Inventory`.
fn uses_equipment(root: &Compound) -> bool {
    root.contains_key("equipment") || data_version(root) >= DV_NBT_TEXT
}

impl PlayerView {
    pub fn from_nbt(uuid: uuid::Uuid, root: &Compound) -> Self {
        let pos = root
            .get_list("Pos")
            .map(|l| {
                let v: Vec<f64> = l.iter().filter_map(Tag::as_f64).collect();
                [v.first().copied().unwrap_or(0.0), v.get(1).copied().unwrap_or(0.0), v.get(2).copied().unwrap_or(0.0)]
            })
            .unwrap_or_default();
        let rotation = root
            .get_list("Rotation")
            .map(|l| {
                let v: Vec<f32> = l.iter().filter_map(Tag::as_f64).map(|f| f as f32).collect();
                [v.first().copied().unwrap_or(0.0), v.get(1).copied().unwrap_or(0.0)]
            })
            .unwrap_or_default();
        let dimension = match root.get("Dimension") {
            Some(Tag::String(s)) => s.clone(),
            Some(t) => match t.as_i64().unwrap_or(0) {
                -1 => "minecraft:the_nether".into(),
                1 => "minecraft:the_end".into(),
                _ => "minecraft:overworld".into(),
            },
            None => "minecraft:overworld".into(),
        };
        let attributes = read_attributes(root);
        let max_health = attributes
            .iter()
            .find(|a| a.id == "minecraft:max_health")
            .map(|a| a.value)
            .unwrap_or(20.0);
        let abilities = root
            .get_compound("abilities")
            .map(|a| Abilities {
                flying: a.get_bool("flying").unwrap_or(false),
                may_fly: a.get_bool("mayfly").unwrap_or(false),
                instabuild: a.get_bool("instabuild").unwrap_or(false),
                invulnerable: a.get_bool("invulnerable").unwrap_or(false),
                may_build: a.get_bool("mayBuild").unwrap_or(true),
                walk_speed: a.get_f64("walkSpeed").unwrap_or(0.1) as f32,
                fly_speed: a.get_f64("flySpeed").unwrap_or(0.05) as f32,
            })
            .unwrap_or_default();

        let equipment_mode = uses_equipment(root);
        let inventory = items_in(root.get_list("Inventory"), |s| (0..36).contains(&s).then_some(s));
        let mut equipment = Equipment::default();
        if let Some(eq) = root.get_compound("equipment") {
            let get = |k: &str| eq.get_compound(k).map(|c| item::view(c, None));
            equipment.head = get("head");
            equipment.chest = get("chest");
            equipment.legs = get("legs");
            equipment.feet = get("feet");
            equipment.offhand = get("offhand");
            equipment.body = get("body");
        }
        if !equipment_mode || root.get_compound("equipment").is_none() {
            for v in items_in(root.get_list("Inventory"), |s| (s >= 100 || s == -106).then_some(s)) {
                match v.slot {
                    Some(100) => equipment.feet = Some(v),
                    Some(101) => equipment.legs = Some(v),
                    Some(102) => equipment.chest = Some(v),
                    Some(103) => equipment.head = Some(v),
                    Some(-106) => equipment.offhand = Some(v),
                    _ => {}
                }
            }
        }
        for v in [&mut equipment.head, &mut equipment.chest, &mut equipment.legs, &mut equipment.feet, &mut equipment.offhand]
            .into_iter()
            .flatten()
        {
            v.slot = None;
        }

        let bukkit = root.get_compound("bukkit");
        let paper = root.get_compound("Paper");
        let last_death = root.get_compound("LastDeathLocation").and_then(|d| {
            let p = int_pos(d.get("pos"))?;
            Some(Location {
                dimension: d.get_str("dimension").unwrap_or("minecraft:overworld").to_string(),
                x: p[0],
                y: p[1],
                z: p[2],
                yaw: None,
                forced: None,
            })
        });

        Self {
            uuid,
            name: bukkit.and_then(|b| b.get_str("lastKnownName")).map(str::to_string),
            data_version: data_version(root),
            dimension,
            pos,
            rotation,
            health: root.get_f64("Health").unwrap_or(20.0) as f32,
            max_health,
            absorption: root.get_f64("AbsorptionAmount").unwrap_or(0.0) as f32,
            food: root.get_i64("foodLevel").unwrap_or(20) as i32,
            saturation: root.get_f64("foodSaturationLevel").unwrap_or(5.0) as f32,
            exhaustion: root.get_f64("foodExhaustionLevel").unwrap_or(0.0) as f32,
            xp_level: root.get_i64("XpLevel").unwrap_or(0) as i32,
            xp_progress: root.get_f64("XpP").unwrap_or(0.0) as f32,
            xp_total: root.get_i64("XpTotal").unwrap_or(0) as i32,
            score: root.get_i64("Score").unwrap_or(0) as i32,
            gamemode: gamemode_name(root.get_i64("playerGameType").unwrap_or(0)).into(),
            previous_gamemode: root
                .get_i64("previousPlayerGameType")
                .filter(|g| *g >= 0)
                .map(|g| gamemode_name(g).to_string()),
            abilities,
            air: root.get_i64("Air").unwrap_or(300) as i32,
            fire: root.get_i64("Fire").unwrap_or(-20) as i32,
            on_ground: root.get_bool("OnGround").unwrap_or(true),
            fall_flying: root.get_bool("FallFlying").unwrap_or(false),
            selected_slot: root.get_i64("SelectedItemSlot").unwrap_or(0) as i32,
            effects: item::read_effects(root.get_list("active_effects").or_else(|| root.get_list("ActiveEffects"))),
            attributes,
            respawn: read_respawn(root),
            last_death,
            first_played: bukkit.and_then(|b| b.get_i64("firstPlayed")),
            last_played: paper
                .and_then(|p| p.get_i64("LastSeen"))
                .or_else(|| bukkit.and_then(|b| b.get_i64("lastPlayed"))),
            inventory,
            equipment,
            ender_chest: items_in(root.get_list("EnderItems"), |s| (0..27).contains(&s).then_some(s)),
            recipe_count: root
                .get_compound("recipeBook")
                .and_then(|r| r.get_list("recipes"))
                .map(Vec::len)
                .unwrap_or(0),
        }
    }
}

/// Partial update of a player's state. Every field is optional.
#[derive(Deserialize, Serialize, Clone, Debug, Default, utoipa::ToSchema)]
pub struct PlayerPatch {
    pub health: Option<f32>,
    pub food: Option<i32>,
    pub saturation: Option<f32>,
    pub xp_level: Option<i32>,
    pub xp_progress: Option<f32>,
    pub gamemode: Option<String>,
    pub fire: Option<i32>,
    pub air: Option<i32>,
    pub absorption: Option<f32>,
    pub flying: Option<bool>,
    pub may_fly: Option<bool>,
    pub invulnerable: Option<bool>,
    pub walk_speed: Option<f32>,
    pub fly_speed: Option<f32>,
    pub selected_slot: Option<i32>,
    /// Teleport target.
    pub location: Option<Location>,
    /// Replaces all active effects when set.
    pub effects: Option<Vec<EffectInstance>>,
}

impl PlayerPatch {
    pub fn validate(&self) -> Vec<String> {
        let mut errors = Vec::new();
        if let Some(h) = self.health
            && !(0.0..=1024.0).contains(&h)
        {
            errors.push("health: must be between 0 and 1024".into());
        }
        if let Some(f) = self.food
            && !(0..=20).contains(&f)
        {
            errors.push("food: must be between 0 and 20".into());
        }
        if let Some(s) = self.saturation
            && !(0.0..=20.0).contains(&s)
        {
            errors.push("saturation: must be between 0 and 20".into());
        }
        if let Some(l) = self.xp_level
            && !(0..=21863).contains(&l)
        {
            errors.push("xp_level: must be between 0 and 21863".into());
        }
        if let Some(p) = self.xp_progress
            && !(0.0..=1.0).contains(&p)
        {
            errors.push("xp_progress: must be between 0 and 1".into());
        }
        if let Some(g) = &self.gamemode
            && gamemode_id(g).is_none()
        {
            errors.push("gamemode: unknown game mode".into());
        }
        for s in [self.walk_speed, self.fly_speed].into_iter().flatten() {
            if !(0.0..=1.0).contains(&s) {
                errors.push("speed: must be between 0 and 1".into());
            }
        }
        if let Some(s) = self.selected_slot
            && !(0..=8).contains(&s)
        {
            errors.push("selected_slot: must be between 0 and 8".into());
        }
        if let Some(l) = &self.location
            && (!l.x.is_finite() || !l.y.is_finite() || !l.z.is_finite() || l.x.abs() > 3.0e7 || l.z.abs() > 3.0e7 || l.y.abs() > 20000.0)
        {
            errors.push("location: coordinates out of range".into());
        }
        if let Some(effects) = &self.effects {
            if effects.len() > 64 {
                errors.push("effects: too many effects".into());
            }
            for e in effects {
                if !(0..=255).contains(&e.amplifier) {
                    errors.push("effects: amplifier must be between 0 and 255".into());
                }
            }
        }
        errors
    }

    /// Applies the patch to saved player data (for offline players).
    pub fn apply(&self, root: &mut Compound) {
        if let Some(h) = self.health {
            root.insert("Health".into(), Tag::Float(h));
        }
        if let Some(f) = self.food {
            root.insert("foodLevel".into(), Tag::Int(f));
        }
        if let Some(s) = self.saturation {
            root.insert("foodSaturationLevel".into(), Tag::Float(s));
        }
        if let Some(l) = self.xp_level {
            root.insert("XpLevel".into(), Tag::Int(l));
        }
        if let Some(p) = self.xp_progress {
            root.insert("XpP".into(), Tag::Float(p));
        }
        if let Some(a) = self.absorption {
            root.insert("AbsorptionAmount".into(), Tag::Float(a));
        }
        if let Some(f) = self.fire {
            root.insert("Fire".into(), Tag::Short(f.clamp(-20, i16::MAX as i32) as i16));
        }
        if let Some(a) = self.air {
            root.insert("Air".into(), Tag::Short(a.clamp(-20, 300) as i16));
        }
        if let Some(s) = self.selected_slot {
            root.insert("SelectedItemSlot".into(), Tag::Int(s));
        }
        if let Some(g) = self.gamemode.as_deref().and_then(gamemode_id) {
            let old = root.get_i64("playerGameType").unwrap_or(0) as i32;
            if old != g {
                root.insert("previousPlayerGameType".into(), Tag::Int(old));
            }
            root.insert("playerGameType".into(), Tag::Int(g));
            let abilities = abilities_mut(root);
            let creative = g == 1;
            let spectator = g == 3;
            abilities.insert("instabuild".into(), Tag::Byte(creative as i8));
            abilities.insert("mayfly".into(), Tag::Byte((creative || spectator) as i8));
            abilities.insert("invulnerable".into(), Tag::Byte((creative || spectator) as i8));
            abilities.insert("mayBuild".into(), Tag::Byte((g == 0 || g == 1) as i8));
            if !(creative || spectator) {
                abilities.insert("flying".into(), Tag::Byte(0));
            } else if spectator {
                abilities.insert("flying".into(), Tag::Byte(1));
            }
        }
        {
            let has_ability_change = self.flying.is_some()
                || self.may_fly.is_some()
                || self.invulnerable.is_some()
                || self.walk_speed.is_some()
                || self.fly_speed.is_some();
            if has_ability_change {
                let abilities = abilities_mut(root);
                if let Some(v) = self.flying {
                    abilities.insert("flying".into(), Tag::Byte(v as i8));
                }
                if let Some(v) = self.may_fly {
                    abilities.insert("mayfly".into(), Tag::Byte(v as i8));
                }
                if let Some(v) = self.invulnerable {
                    abilities.insert("invulnerable".into(), Tag::Byte(v as i8));
                }
                if let Some(v) = self.walk_speed {
                    abilities.insert("walkSpeed".into(), Tag::Float(v));
                }
                if let Some(v) = self.fly_speed {
                    abilities.insert("flySpeed".into(), Tag::Float(v));
                }
            }
        }
        if let Some(l) = &self.location {
            root.insert("Pos".into(), Tag::List(vec![Tag::Double(l.x), Tag::Double(l.y), Tag::Double(l.z)]));
            if let Some(yaw) = l.yaw {
                let pitch = root
                    .get_list("Rotation")
                    .and_then(|r| r.get(1))
                    .and_then(Tag::as_f64)
                    .unwrap_or(0.0) as f32;
                root.insert("Rotation".into(), Tag::List(vec![Tag::Float(yaw), Tag::Float(pitch)]));
            }
            if !l.dimension.starts_with("bukkit:") {
                let current_is_string = matches!(root.get("Dimension"), Some(Tag::String(_)) | None);
                if current_is_string {
                    root.insert("Dimension".into(), Tag::String(l.dimension.clone()));
                }
                // Bukkit keeps the world in WorldUUID*; drop it so the server resolves from Dimension
                root.shift_remove("WorldUUIDMost");
                root.shift_remove("WorldUUIDLeast");
            }
            root.insert("Motion".into(), Tag::List(vec![Tag::Double(0.0), Tag::Double(0.0), Tag::Double(0.0)]));
            root.insert("fall_distance".into(), Tag::Double(0.0));
        }
        if let Some(effects) = &self.effects {
            let key = if root.contains_key("ActiveEffects") && !root.contains_key("active_effects") {
                "ActiveEffects"
            } else {
                "active_effects"
            };
            root.insert(
                key.into(),
                Tag::List(effects.iter().map(|e| Tag::Compound(item::effect_to(e))).collect()),
            );
        }
    }
}

fn abilities_mut(root: &mut Compound) -> &mut Compound {
    if !matches!(root.get("abilities"), Some(Tag::Compound(_))) {
        root.insert("abilities".into(), Tag::Compound(Compound::new()));
    }
    root.get_mut("abilities").and_then(Tag::as_compound_mut).unwrap()
}

/// A slot in a player's storage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotRef {
    Inventory(i32),
    Ender(i32),
    Head,
    Chest,
    Legs,
    Feet,
    Offhand,
}

impl SlotRef {
    pub fn parse(s: &str) -> Option<Self> {
        let (kind, idx) = s.split_once(':').unwrap_or((s, ""));
        Some(match kind {
            "inv" => {
                let i: i32 = idx.parse().ok()?;
                if !(0..36).contains(&i) {
                    return None;
                }
                SlotRef::Inventory(i)
            }
            "ender" => {
                let i: i32 = idx.parse().ok()?;
                if !(0..27).contains(&i) {
                    return None;
                }
                SlotRef::Ender(i)
            }
            "armor" => match idx {
                "head" => SlotRef::Head,
                "chest" => SlotRef::Chest,
                "legs" => SlotRef::Legs,
                "feet" => SlotRef::Feet,
                _ => return None,
            },
            "offhand" => SlotRef::Offhand,
            _ => return None,
        })
    }

    pub fn as_string(&self) -> String {
        match self {
            SlotRef::Inventory(i) => format!("inv:{i}"),
            SlotRef::Ender(i) => format!("ender:{i}"),
            SlotRef::Head => "armor:head".into(),
            SlotRef::Chest => "armor:chest".into(),
            SlotRef::Legs => "armor:legs".into(),
            SlotRef::Feet => "armor:feet".into(),
            SlotRef::Offhand => "offhand".into(),
        }
    }

    fn equipment_key(&self) -> Option<&'static str> {
        Some(match self {
            SlotRef::Head => "head",
            SlotRef::Chest => "chest",
            SlotRef::Legs => "legs",
            SlotRef::Feet => "feet",
            SlotRef::Offhand => "offhand",
            _ => return None,
        })
    }

    fn legacy_slot(&self) -> i32 {
        match self {
            SlotRef::Inventory(i) | SlotRef::Ender(i) => *i,
            SlotRef::Head => 103,
            SlotRef::Chest => 102,
            SlotRef::Legs => 101,
            SlotRef::Feet => 100,
            SlotRef::Offhand => -106,
        }
    }
}

fn list_mut<'a>(root: &'a mut Compound, key: &str) -> &'a mut Vec<Tag> {
    if !matches!(root.get(key), Some(Tag::List(_))) {
        root.insert(key.into(), Tag::List(Vec::new()));
    }
    match root.get_mut(key) {
        Some(Tag::List(l)) => l,
        _ => unreachable!(),
    }
}

/// Takes the item out of a slot (removing it from the data).
pub fn take_slot(root: &mut Compound, slot: SlotRef) -> Option<Compound> {
    // falls through when the data still holds armor in `Inventory`
    if let Some(key) = slot.equipment_key()
        && uses_equipment(root)
        && let Some(Tag::Compound(eq)) = root.get_mut("equipment")
        && let Some(Tag::Compound(c)) = eq.shift_remove(key)
    {
        return Some(c);
    }
    let (key, n) = match slot {
        SlotRef::Ender(i) => ("EnderItems", i),
        other => ("Inventory", other.legacy_slot()),
    };
    let list = list_mut(root, key);
    let idx = list
        .iter()
        .position(|t| t.as_compound().and_then(|c| c.get_i64("Slot")) == Some(n as i64))?;
    match list.remove(idx) {
        Tag::Compound(mut c) => {
            c.shift_remove("Slot");
            Some(c)
        }
        _ => None,
    }
}

/// Puts an item into a slot, replacing what was there. `None` clears the slot.
pub fn put_slot(root: &mut Compound, slot: SlotRef, item: Option<Compound>) {
    take_slot(root, slot);
    let Some(mut item) = item else { return };
    item.shift_remove("Slot");
    if let Some(key) = slot.equipment_key()
        && uses_equipment(root)
    {
        if !matches!(root.get("equipment"), Some(Tag::Compound(_))) {
            root.insert("equipment".into(), Tag::Compound(Compound::new()));
        }
        if let Some(Tag::Compound(eq)) = root.get_mut("equipment") {
            eq.insert(key.into(), Tag::Compound(item));
        }
        return;
    }
    let (key, n) = match slot {
        SlotRef::Ender(i) => ("EnderItems", i),
        other => ("Inventory", other.legacy_slot()),
    };
    let mut entry = Compound::new();
    entry.insert("Slot".into(), Tag::Byte(n as i8));
    entry.extend(item);
    list_mut(root, key).push(Tag::Compound(entry));
}

pub fn get_slot(root: &Compound, slot: SlotRef) -> Option<Compound> {
    let mut copy = root.clone();
    take_slot(&mut copy, slot)
}

#[derive(Deserialize, Clone, Debug, utoipa::ToSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum InventoryOp {
    /// Sets (or clears, with `item: null`) a slot.
    Set { slot: String, item: Option<Box<ItemSpec>> },
    /// Swaps the contents of two slots.
    Move { from: String, to: String },
    /// Clears every slot of a storage: `inventory`, `ender`, `armor` or `all`.
    Clear { target: String },
}

pub fn parse_slot(s: &str) -> anyhow::Result<SlotRef> {
    SlotRef::parse(s).ok_or_else(|| anyhow::anyhow!("invalid slot: {s}"))
}

/// Applies inventory operations to saved data.
pub fn apply_inventory_ops(root: &mut Compound, ops: &[InventoryOp]) -> anyhow::Result<()> {
    let dv = data_version(root);
    for op in ops {
        match op {
            InventoryOp::Set { slot, item } => {
                let slot = parse_slot(slot)?;
                let compound = match item {
                    Some(spec) => item::build(spec, dv)?,
                    None => None,
                };
                put_slot(root, slot, compound);
            }
            InventoryOp::Move { from, to } => {
                let (a, b) = (parse_slot(from)?, parse_slot(to)?);
                if a == b {
                    continue;
                }
                let ia = take_slot(root, a);
                let ib = take_slot(root, b);
                put_slot(root, b, ia);
                put_slot(root, a, ib);
            }
            InventoryOp::Clear { target } => {
                let clear_inv = matches!(target.as_str(), "inventory" | "all");
                let clear_armor = matches!(target.as_str(), "armor" | "all");
                let clear_ender = matches!(target.as_str(), "ender" | "all");
                if !(clear_inv || clear_armor || clear_ender) {
                    anyhow::bail!("unknown clear target: {target}");
                }
                if clear_inv {
                    for i in 0..36 {
                        take_slot(root, SlotRef::Inventory(i));
                    }
                }
                if clear_armor {
                    for s in [SlotRef::Head, SlotRef::Chest, SlotRef::Legs, SlotRef::Feet, SlotRef::Offhand] {
                        take_slot(root, s);
                    }
                }
                if clear_ender {
                    root.insert("EnderItems".into(), Tag::List(Vec::new()));
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nbt;

    fn load(name: &str) -> Compound {
        let bytes = std::fs::read(format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap();
        nbt::read_root(&bytes).unwrap().1
    }

    #[test]
    fn reads_both_versions() {
        for f in ["player_1_21_11.dat", "player_26_1_2.dat"] {
            let root = load(f);
            let v = PlayerView::from_nbt(uuid::Uuid::nil(), &root);
            assert_eq!(v.name.as_deref(), Some("TestBot"), "{f}");
            assert_eq!(v.xp_level, 30);
            assert_eq!(v.gamemode, "survival");
            assert_eq!(v.inventory[0].id, "minecraft:diamond_sword");
            assert_eq!(v.inventory[1].container.as_ref().unwrap().len(), 3);
            assert_eq!(v.equipment.head.as_ref().unwrap().id, "minecraft:diamond_helmet");
            assert_eq!(v.equipment.offhand.as_ref().unwrap().id, "minecraft:shield");
            assert_eq!(v.ender_chest.len(), 2);
            assert_eq!(v.effects.len(), 2);
            assert_eq!(v.max_health, 20.0);
            assert!(v.last_played.is_some());
        }
    }

    #[test]
    fn inventory_ops() {
        let mut root = load("player_26_1_2.dat");
        apply_inventory_ops(
            &mut root,
            &[
                InventoryOp::Move { from: "inv:0".into(), to: "armor:chest".into() },
                InventoryOp::Move { from: "ender:0".into(), to: "inv:20".into() },
                InventoryOp::Set {
                    slot: "inv:8".into(),
                    item: Some(Box::new(ItemSpec { id: "golden_carrot".into(), count: 16, ..Default::default() })),
                },
                InventoryOp::Set { slot: "offhand".into(), item: None },
            ],
        )
        .unwrap();
        let v = PlayerView::from_nbt(uuid::Uuid::nil(), &root);
        assert_eq!(v.equipment.chest.as_ref().unwrap().id, "minecraft:diamond_sword");
        assert!(v.inventory.iter().all(|i| i.slot != Some(0)));
        assert_eq!(v.inventory.iter().find(|i| i.slot == Some(20)).unwrap().id, "minecraft:emerald");
        assert_eq!(v.inventory.iter().find(|i| i.slot == Some(8)).unwrap().count, 16);
        assert!(v.equipment.offhand.is_none());
        assert_eq!(v.ender_chest.len(), 1);

        // roundtrip through binary
        let bytes = nbt::write_root("", &root, nbt::Compression::Gzip).unwrap();
        let (_, back) = nbt::read_root(&bytes).unwrap();
        assert_eq!(back, root);
    }

    #[test]
    fn legacy_armor_slots() {
        let mut root = Compound::new();
        root.insert("DataVersion".into(), Tag::Int(3700));
        put_slot(
            &mut root,
            SlotRef::Head,
            Some(nbt::snbt::parse_compound(r#"{id:"minecraft:iron_helmet",Count:1b}"#).unwrap()),
        );
        assert!(root.get("equipment").is_none());
        let v = PlayerView::from_nbt(uuid::Uuid::nil(), &root);
        assert_eq!(v.equipment.head.unwrap().id, "minecraft:iron_helmet");
    }

    #[test]
    fn patch() {
        let mut root = load("player_1_21_11.dat");
        let p = PlayerPatch {
            health: Some(7.5),
            food: Some(3),
            gamemode: Some("creative".into()),
            location: Some(Location { dimension: "minecraft:the_nether".into(), x: 1.0, y: 70.0, z: -3.0, yaw: Some(90.0), forced: None }),
            ..Default::default()
        };
        assert!(p.validate().is_empty());
        p.apply(&mut root);
        let v = PlayerView::from_nbt(uuid::Uuid::nil(), &root);
        assert_eq!(v.health, 7.5);
        assert_eq!(v.food, 3);
        assert_eq!(v.gamemode, "creative");
        assert!(v.abilities.instabuild && v.abilities.may_fly);
        assert_eq!(v.dimension, "minecraft:the_nether");
        assert_eq!(v.pos, [1.0, 70.0, -3.0]);
        assert!(PlayerPatch { food: Some(40), ..Default::default() }.validate().len() == 1);
    }
}
