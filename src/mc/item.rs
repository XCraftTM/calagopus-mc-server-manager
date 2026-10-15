//! Item stacks: NBT ⇄ a normalized view model, for every storage format since 1.13:
//!
//! * legacy (`DataVersion` < 3837, up to 1.20.4): `{id, Count:b, tag:{display:{Name,Lore}, Enchantments, ...}}`
//! * data components (1.20.5 – 1.21.4): `{id, count, components:{...}}`, text as JSON strings
//! * data components (1.21.5+, incl. 26.x): text as NBT, simplified enchantment / dye shapes
//!
//! Everything the editor doesn't manage is preserved verbatim in `extra` (as SNBT), so editing an
//! item never strips data the panel does not understand.

use crate::{
    mc::text,
    nbt::{Compound, CompoundExt, Tag, snbt},
};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const DV_COMPONENTS: i32 = 3837; // 1.20.5
pub const DV_NBT_TEXT: i32 = 4325; // 1.21.5

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, utoipa::ToSchema)]
pub struct Enchant {
    pub id: String,
    pub level: i32,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, utoipa::ToSchema)]
pub struct EffectInstance {
    pub id: String,
    #[serde(default)]
    pub amplifier: i32,
    #[serde(default)]
    pub duration: i32,
    #[serde(default)]
    pub ambient: bool,
    #[serde(default = "yes")]
    pub show_particles: bool,
    #[serde(default = "yes")]
    pub show_icon: bool,
}

fn yes() -> bool {
    true
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, utoipa::ToSchema)]
pub struct PotionInfo {
    pub potion: Option<String>,
    pub custom_color: Option<i32>,
    #[serde(default)]
    pub effects: Vec<EffectInstance>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, utoipa::ToSchema)]
pub struct TrimInfo {
    pub material: String,
    pub pattern: String,
}

#[derive(Serialize, Clone, Debug, PartialEq, utoipa::ToSchema)]
pub struct AttributeModifierView {
    pub attribute: String,
    pub amount: f64,
    pub operation: String,
    pub slot: Option<String>,
}

/// Read model for one item stack.
#[derive(Serialize, Clone, Debug, PartialEq, utoipa::ToSchema)]
pub struct ItemView {
    pub slot: Option<i32>,
    pub id: String,
    pub count: i32,
    #[schema(value_type = Option<Object>)]
    pub name: Option<Value>,
    #[schema(value_type = Option<Object>)]
    pub item_name: Option<Value>,
    #[schema(value_type = Vec<Object>)]
    pub lore: Vec<Value>,
    pub enchantments: Vec<Enchant>,
    pub stored_enchantments: Vec<Enchant>,
    pub damage: Option<i32>,
    pub max_damage: Option<i32>,
    pub unbreakable: bool,
    pub glint: Option<bool>,
    pub dyed_color: Option<i32>,
    pub potion: Option<PotionInfo>,
    pub trim: Option<TrimInfo>,
    pub rarity: Option<String>,
    pub custom_model_data: Option<String>,
    pub attribute_modifiers: Vec<AttributeModifierView>,
    pub hide_tooltip: bool,
    pub hidden_components: Vec<String>,
    pub repair_cost: Option<i32>,
    /// Player head owner (name) and skin texture URL when known.
    pub profile_name: Option<String>,
    pub profile_texture: Option<String>,
    /// Items stored inside (shulker boxes, bundles, chests with block entity data).
    #[schema(no_recursion)]
    pub container: Option<Vec<ItemView>>,
    pub container_kind: Option<String>,
    /// Unmanaged components (or legacy tag keys) as SNBT, preserved on edit.
    pub extra: IndexMap<String, String>,
    /// What the item's model selection reads from the stack (custom model data, damage, …).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_state: Option<crate::mc::model_state::ModelState>,
    /// The complete item as SNBT (for the advanced editor).
    pub raw: String,
}

/// Write model sent by the item builder.
#[derive(Deserialize, Clone, Debug, Default, utoipa::ToSchema)]
pub struct ItemSpec {
    /// When set, the item is taken verbatim from this SNBT compound and all other fields are ignored.
    pub raw: Option<String>,
    #[serde(default)]
    pub id: String,
    #[serde(default = "one")]
    pub count: i32,
    #[schema(value_type = Option<Object>)]
    pub name: Option<Value>,
    #[serde(default)]
    #[schema(value_type = Vec<Object>)]
    pub lore: Vec<Value>,
    #[serde(default)]
    pub enchantments: Vec<Enchant>,
    #[serde(default)]
    pub stored_enchantments: Vec<Enchant>,
    pub damage: Option<i32>,
    #[serde(default)]
    pub unbreakable: bool,
    pub glint: Option<bool>,
    pub dyed_color: Option<i32>,
    pub potion: Option<PotionInfo>,
    pub trim: Option<TrimInfo>,
    #[serde(default)]
    pub extra: IndexMap<String, String>,
    /// Replaces the stored contents (shulker boxes / bundles) when present.
    #[schema(no_recursion)]
    pub container: Option<Vec<ContainerEntry>>,
}

#[derive(Deserialize, Clone, Debug, utoipa::ToSchema)]
pub struct ContainerEntry {
    pub slot: i32,
    #[schema(no_recursion)]
    pub item: ItemSpec,
}

fn one() -> i32 {
    1
}

const MANAGED: &[&str] = &[
    "minecraft:custom_name",
    "minecraft:lore",
    "minecraft:enchantments",
    "minecraft:stored_enchantments",
    "minecraft:damage",
    "minecraft:unbreakable",
    "minecraft:enchantment_glint_override",
    "minecraft:dyed_color",
    "minecraft:potion_contents",
    "minecraft:trim",
];

const LEGACY_MANAGED: &[&str] = &[
    "display",
    "Enchantments",
    "StoredEnchantments",
    "Damage",
    "Unbreakable",
    "Potion",
    "CustomPotionColor",
    "CustomPotionEffects",
    "custom_potion_effects",
    "Trim",
];

pub fn normalize_id(id: &str) -> String {
    let id = id.trim().to_ascii_lowercase();
    if id.contains(':') { id } else { format!("minecraft:{id}") }
}

fn ench_list_legacy(list: Option<&Vec<Tag>>) -> Vec<Enchant> {
    list.map(|l| {
        l.iter()
            .filter_map(Tag::as_compound)
            .filter_map(|e| {
                Some(Enchant {
                    id: normalize_id(e.get_str("id")?),
                    level: e.get_i64("lvl").unwrap_or(1) as i32,
                })
            })
            .collect()
    })
    .unwrap_or_default()
}

fn ench_map(tag: Option<&Tag>) -> Vec<Enchant> {
    let Some(c) = tag.and_then(Tag::as_compound) else {
        return Vec::new();
    };
    // 1.20.5–1.21.4: {levels:{...}, show_in_tooltip}, 1.21.5+: {...}
    let levels = c.get_compound("levels").unwrap_or(c);
    levels
        .iter()
        .filter_map(|(k, v)| v.as_i64().map(|lvl| Enchant { id: normalize_id(k), level: lvl as i32 }))
        .collect()
}

fn effect_from(c: &Compound) -> Option<EffectInstance> {
    let id = match c.get("id").or_else(|| c.get("Id"))? {
        Tag::String(s) => normalize_id(s),
        other => format!("legacy:{}", other.as_i64()?),
    };
    Some(EffectInstance {
        id,
        amplifier: c.get_i64("amplifier").or_else(|| c.get_i64("Amplifier")).unwrap_or(0) as i32,
        duration: c.get_i64("duration").or_else(|| c.get_i64("Duration")).unwrap_or(0) as i32,
        ambient: c.get_bool("ambient").or_else(|| c.get_bool("Ambient")).unwrap_or(false),
        show_particles: c.get_bool("show_particles").or_else(|| c.get_bool("ShowParticles")).unwrap_or(true),
        show_icon: c.get_bool("show_icon").or_else(|| c.get_bool("ShowIcon")).unwrap_or(true),
    })
}

pub fn effect_to(e: &EffectInstance) -> Compound {
    let mut c = Compound::new();
    c.insert("id".into(), Tag::String(normalize_id(&e.id)));
    if e.amplifier != 0 {
        c.insert("amplifier".into(), Tag::Byte(e.amplifier.clamp(0, 255) as u8 as i8));
    }
    c.insert("duration".into(), Tag::Int(e.duration));
    c.insert("ambient".into(), Tag::Byte(e.ambient as i8));
    c.insert("show_particles".into(), Tag::Byte(e.show_particles as i8));
    c.insert("show_icon".into(), Tag::Byte(e.show_icon as i8));
    c
}

pub fn read_effects(list: Option<&Vec<Tag>>) -> Vec<EffectInstance> {
    list.map(|l| l.iter().filter_map(Tag::as_compound).filter_map(effect_from).collect())
        .unwrap_or_default()
}

fn profile_texture(props: Option<&Vec<Tag>>) -> Option<String> {
    use base64::Engine;
    let value = props?
        .iter()
        .filter_map(Tag::as_compound)
        .find(|p| p.get_str("name") == Some("textures"))?
        .get_str("value")?
        .to_string();
    let decoded = base64::engine::general_purpose::STANDARD.decode(value.trim()).ok()?;
    let json: Value = serde_json::from_slice(&decoded).ok()?;
    json.pointer("/textures/SKIN/url").and_then(Value::as_str).map(str::to_string)
}

/// Builds the view of an item compound. `slot` comes from the surrounding container.
pub fn view(item: &Compound, slot: Option<i32>) -> ItemView {
    // 1.12 and older: shown as the item it became in 1.13 (the raw data stays as the server has it)
    if crate::mc::legacy::is_legacy_item(item) {
        let mut v = view_current(&crate::mc::legacy::upgrade_item(item), slot);
        v.raw = snbt::compound_to_snbt(item);
        return v;
    }
    view_current(item, slot)
}

fn view_current(item: &Compound, slot: Option<i32>) -> ItemView {
    let id = item.get_str("id").map(normalize_id).unwrap_or_else(|| "minecraft:air".into());
    let count = item.get_i64("count").or_else(|| item.get_i64("Count")).unwrap_or(1) as i32;
    let mut v = ItemView {
        slot,
        id: id.clone(),
        count,
        name: None,
        item_name: None,
        lore: Vec::new(),
        enchantments: Vec::new(),
        stored_enchantments: Vec::new(),
        damage: None,
        max_damage: None,
        unbreakable: false,
        glint: None,
        dyed_color: None,
        potion: None,
        trim: None,
        rarity: None,
        custom_model_data: None,
        attribute_modifiers: Vec::new(),
        hide_tooltip: false,
        hidden_components: Vec::new(),
        repair_cost: None,
        profile_name: None,
        profile_texture: None,
        container: None,
        container_kind: None,
        extra: IndexMap::new(),
        model_state: None,
        raw: snbt::compound_to_snbt(item),
    };

    use crate::mc::model_state::ModelState;
    let state = if let Some(components) = item.get_compound("components") {
        read_components(&mut v, components);
        ModelState::from_components(components, count as i64)
    } else {
        if let Some(tag) = item.get_compound("tag") {
            read_legacy(&mut v, tag);
        }
        ModelState::from_tag(item.get_compound("tag"), count as i64)
    };
    // only the count: the plain item (keeps model requests shareable)
    v.model_state = (state != ModelState { count: state.count, ..Default::default() }).then_some(state);
    v
}

fn read_components(v: &mut ItemView, c: &Compound) {
    for (k, val) in c {
        if !MANAGED.contains(&k.as_str()) && !(k == "minecraft:container" || k == "minecraft:bundle_contents") {
            v.extra.insert(k.clone(), snbt::to_snbt(val));
        }
    }
    if let Some(t) = c.get("minecraft:custom_name") {
        v.name = Some(text::read_any(t, true));
    }
    if let Some(t) = c.get("minecraft:item_name") {
        v.item_name = Some(text::read_any(t, true));
    }
    if let Some(l) = c.get_list("minecraft:lore") {
        v.lore = l.iter().map(|t| text::read_any(t, true)).collect();
    }
    v.enchantments = ench_map(c.get("minecraft:enchantments"));
    v.stored_enchantments = ench_map(c.get("minecraft:stored_enchantments"));
    v.damage = c.get_i64("minecraft:damage").map(|d| d as i32);
    v.max_damage = c.get_i64("minecraft:max_damage").map(|d| d as i32);
    v.unbreakable = c.contains_key("minecraft:unbreakable");
    v.glint = c.get_bool("minecraft:enchantment_glint_override");
    v.repair_cost = c.get_i64("minecraft:repair_cost").map(|d| d as i32);
    v.rarity = c.get_str("minecraft:rarity").map(str::to_string);
    v.dyed_color = match c.get("minecraft:dyed_color") {
        Some(Tag::Compound(d)) => d.get_i64("rgb").map(|x| x as i32),
        Some(t) => t.as_i64().map(|x| x as i32),
        None => None,
    };
    if let Some(cmd) = c.get("minecraft:custom_model_data") {
        v.custom_model_data = Some(snbt::to_snbt(cmd));
    }
    if let Some(p) = c.get("minecraft:potion_contents") {
        v.potion = Some(match p {
            Tag::String(s) => PotionInfo { potion: Some(normalize_id(s)), ..Default::default() },
            Tag::Compound(p) => PotionInfo {
                potion: p.get_str("potion").map(normalize_id),
                custom_color: p.get_i64("custom_color").map(|x| x as i32),
                effects: read_effects(p.get_list("custom_effects")),
            },
            _ => PotionInfo::default(),
        });
    }
    if let Some(t) = c.get_compound("minecraft:trim") {
        v.trim = Some(TrimInfo {
            material: t.get_str("material").map(normalize_id).unwrap_or_default(),
            pattern: t.get_str("pattern").map(normalize_id).unwrap_or_default(),
        });
    }
    if let Some(Tag::Compound(td)) = c.get("minecraft:tooltip_display") {
        v.hide_tooltip = td.get_bool("hide_tooltip").unwrap_or(false);
        v.hidden_components = td
            .get_list("hidden_components")
            .map(|l| l.iter().filter_map(Tag::as_str).map(str::to_string).collect())
            .unwrap_or_default();
    }
    if c.contains_key("minecraft:hide_tooltip") {
        v.hide_tooltip = true;
    }
    if let Some(mods) = c.get("minecraft:attribute_modifiers") {
        let list = match mods {
            Tag::Compound(m) => m.get_list("modifiers").cloned().unwrap_or_default(),
            Tag::List(l) => l.clone(),
            _ => Vec::new(),
        };
        v.attribute_modifiers = list
            .iter()
            .filter_map(Tag::as_compound)
            .map(|m| AttributeModifierView {
                attribute: m.get_str("type").map(normalize_id).unwrap_or_default(),
                amount: m.get_f64("amount").unwrap_or_default(),
                operation: m.get_str("operation").unwrap_or("add_value").to_string(),
                slot: m.get_str("slot").map(str::to_string),
            })
            .collect();
    }
    match c.get("minecraft:profile") {
        Some(Tag::String(name)) => v.profile_name = Some(name.clone()),
        Some(Tag::Compound(p)) => {
            v.profile_name = p.get_str("name").map(str::to_string);
            v.profile_texture = profile_texture(p.get_list("properties"));
        }
        _ => {}
    }
    if let Some(l) = c.get_list("minecraft:container") {
        v.container_kind = Some(container_kind(&v.id).into());
        v.container = Some(
            l.iter()
                .filter_map(Tag::as_compound)
                .filter_map(|e| Some(view(e.get_compound("item")?, Some(e.get_i64("slot").unwrap_or(0) as i32))))
                .collect(),
        );
    } else if is_container(&v.id) {
        v.container_kind = Some(container_kind(&v.id).into());
        v.container = Some(Vec::new());
    }
    if let Some(l) = c.get_list("minecraft:bundle_contents") {
        v.container_kind = Some("bundle".into());
        v.container = Some(
            l.iter()
                .filter_map(Tag::as_compound)
                .enumerate()
                .map(|(i, e)| view(e, Some(i as i32)))
                .collect(),
        );
    } else if v.id.ends_with("bundle") && v.container.is_none() {
        v.container_kind = Some("bundle".into());
        v.container = Some(Vec::new());
    }
}

fn read_legacy(v: &mut ItemView, tag: &Compound) {
    for (k, val) in tag {
        if !LEGACY_MANAGED.contains(&k.as_str()) {
            v.extra.insert(k.clone(), snbt::to_snbt(val));
        }
    }
    if let Some(display) = tag.get_compound("display") {
        if let Some(n) = display.get("Name") {
            v.name = Some(text::read_any(n, true));
        }
        if let Some(l) = display.get_list("Lore") {
            v.lore = l.iter().map(|t| text::read_any(t, true)).collect();
        }
        v.dyed_color = display.get_i64("color").map(|x| x as i32);
        // keep any other display keys (MapColor, ...) alive
        let mut rest = display.clone();
        rest.shift_remove("Name");
        rest.shift_remove("Lore");
        rest.shift_remove("color");
        if !rest.is_empty() {
            v.extra.insert("display".into(), snbt::compound_to_snbt(&rest));
        }
    }
    v.enchantments = ench_list_legacy(tag.get_list("Enchantments"));
    v.stored_enchantments = ench_list_legacy(tag.get_list("StoredEnchantments"));
    v.damage = tag.get_i64("Damage").map(|d| d as i32);
    v.unbreakable = tag.get_bool("Unbreakable").unwrap_or(false);
    v.repair_cost = tag.get_i64("RepairCost").map(|d| d as i32);
    v.custom_model_data = tag.get_i64("CustomModelData").map(|d| d.to_string());
    if tag.contains_key("Potion") || tag.contains_key("CustomPotionEffects") || tag.contains_key("custom_potion_effects") {
        v.potion = Some(PotionInfo {
            potion: tag.get_str("Potion").map(normalize_id),
            custom_color: tag.get_i64("CustomPotionColor").map(|x| x as i32),
            effects: read_effects(tag.get_list("CustomPotionEffects").or_else(|| tag.get_list("custom_potion_effects"))),
        });
    }
    if let Some(t) = tag.get_compound("Trim") {
        v.trim = Some(TrimInfo {
            material: t.get_str("material").map(normalize_id).unwrap_or_default(),
            pattern: t.get_str("pattern").map(normalize_id).unwrap_or_default(),
        });
    }
    v.hide_tooltip = tag.get_i64("HideFlags").unwrap_or(0) & 0x7F == 0x7F;
    match tag.get("SkullOwner") {
        Some(Tag::String(name)) => v.profile_name = Some(name.clone()),
        Some(Tag::Compound(p)) => {
            v.profile_name = p.get_str("Name").map(str::to_string);
            v.profile_texture = p.get_compound("Properties").and_then(|props| profile_texture(props.get_list("textures")));
        }
        _ => {}
    }
    if let Some(items) = tag.get_compound("BlockEntityTag").and_then(|b| b.get_list("Items")) {
        v.container_kind = Some(container_kind(&v.id).into());
        v.container = Some(
            items
                .iter()
                .filter_map(Tag::as_compound)
                .map(|e| view(e, Some(e.get_i64("Slot").unwrap_or(0) as i32)))
                .collect(),
        );
    } else if is_container(&v.id) {
        v.container_kind = Some(container_kind(&v.id).into());
        v.container = Some(Vec::new());
    }
    if let Some(items) = tag.get_list("Items")
        && v.id.ends_with("bundle")
    {
        v.container_kind = Some("bundle".into());
        v.container = Some(
            items
                .iter()
                .filter_map(Tag::as_compound)
                .enumerate()
                .map(|(i, e)| view(e, Some(i as i32)))
                .collect(),
        );
    }
}

pub fn is_container(id: &str) -> bool {
    id.ends_with("shulker_box")
}

fn container_kind(id: &str) -> &'static str {
    if id.ends_with("shulker_box") {
        "shulker"
    } else if id.ends_with("bundle") {
        "bundle"
    } else {
        "container"
    }
}

fn ench_tag(list: &[Enchant], dv: i32) -> Tag {
    let mut levels = Compound::new();
    for e in list {
        levels.insert(normalize_id(&e.id), Tag::Int(e.level.clamp(1, 255)));
    }
    if dv >= DV_NBT_TEXT {
        Tag::Compound(levels)
    } else {
        let mut c = Compound::new();
        c.insert("levels".into(), Tag::Compound(levels));
        Tag::Compound(c)
    }
}

/// Builds the NBT compound for an item for a server running `dv`. Returns `None` for air.
pub fn build(spec: &ItemSpec, dv: i32) -> anyhow::Result<Option<Compound>> {
    let item = build_current(spec, dv)?;
    // 1.12 and older: built like for 1.13, then turned into the old format
    Ok(match item {
        Some(c) if dv < crate::mc::legacy::DV_FLATTENING && !crate::mc::legacy::is_legacy_item(&c) && !c.contains_key("components") => {
            Some(crate::mc::legacy::downgrade_item(&c, dv))
        }
        other => other,
    })
}

fn build_current(spec: &ItemSpec, dv: i32) -> anyhow::Result<Option<Compound>> {
    if let Some(raw) = &spec.raw {
        let c = snbt::parse_compound(raw)?;
        if c.get_str("id").is_none() {
            anyhow::bail!("raw item is missing an id");
        }
        return Ok(Some(c));
    }
    let id = normalize_id(&spec.id);
    if id == "minecraft:air" || spec.count <= 0 {
        return Ok(None);
    }
    if !id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | ':')) {
        anyhow::bail!("invalid item id: {id}");
    }
    let count = spec.count.clamp(1, 99);
    let mut item = Compound::new();
    item.insert("id".into(), Tag::String(id.clone()));

    if dv >= DV_COMPONENTS {
        item.insert("count".into(), Tag::Int(count));
        let json_text = dv < DV_NBT_TEXT;
        let mut c = Compound::new();
        for (k, raw) in &spec.extra {
            if MANAGED.contains(&k.as_str()) {
                continue;
            }
            let value = snbt::parse(raw).map_err(|e| anyhow::anyhow!("component {k}: {e}"))?;
            c.insert(normalize_id(k), value);
        }
        if let Some(name) = &spec.name {
            c.insert("minecraft:custom_name".into(), text::write_any(name, json_text));
        }
        if !spec.lore.is_empty() {
            c.insert(
                "minecraft:lore".into(),
                Tag::List(spec.lore.iter().map(|l| text::write_any(l, json_text)).collect()),
            );
        }
        if !spec.enchantments.is_empty() {
            c.insert("minecraft:enchantments".into(), ench_tag(&spec.enchantments, dv));
        }
        if !spec.stored_enchantments.is_empty() {
            c.insert("minecraft:stored_enchantments".into(), ench_tag(&spec.stored_enchantments, dv));
        }
        if let Some(d) = spec.damage
            && d > 0
        {
            c.insert("minecraft:damage".into(), Tag::Int(d));
        }
        if spec.unbreakable {
            c.insert("minecraft:unbreakable".into(), Tag::Compound(Compound::new()));
        }
        if let Some(g) = spec.glint {
            c.insert("minecraft:enchantment_glint_override".into(), Tag::Byte(g as i8));
        }
        if let Some(rgb) = spec.dyed_color {
            let tag = if dv >= DV_NBT_TEXT {
                Tag::Int(rgb)
            } else {
                let mut d = Compound::new();
                d.insert("rgb".into(), Tag::Int(rgb));
                Tag::Compound(d)
            };
            c.insert("minecraft:dyed_color".into(), tag);
        }
        if let Some(p) = &spec.potion {
            let mut pc = Compound::new();
            if let Some(potion) = &p.potion {
                pc.insert("potion".into(), Tag::String(normalize_id(potion)));
            }
            if let Some(color) = p.custom_color {
                pc.insert("custom_color".into(), Tag::Int(color));
            }
            if !p.effects.is_empty() {
                pc.insert(
                    "custom_effects".into(),
                    Tag::List(p.effects.iter().map(|e| Tag::Compound(effect_to(e))).collect()),
                );
            }
            c.insert("minecraft:potion_contents".into(), Tag::Compound(pc));
        }
        if let Some(t) = &spec.trim {
            let mut tc = Compound::new();
            tc.insert("material".into(), Tag::String(normalize_id(&t.material)));
            tc.insert("pattern".into(), Tag::String(normalize_id(&t.pattern)));
            c.insert("minecraft:trim".into(), Tag::Compound(tc));
        }
        if let Some(entries) = &spec.container {
            let bundle = id.ends_with("bundle");
            let mut list = Vec::new();
            for e in entries {
                if let Some(child) = build(&e.item, dv)? {
                    if bundle {
                        list.push(Tag::Compound(child));
                    } else {
                        let mut entry = Compound::new();
                        entry.insert("slot".into(), Tag::Int(e.slot.clamp(0, 255)));
                        entry.insert("item".into(), Tag::Compound(child));
                        list.push(Tag::Compound(entry));
                    }
                }
            }
            let key = if bundle { "minecraft:bundle_contents" } else { "minecraft:container" };
            if list.is_empty() {
                c.shift_remove(key);
            } else {
                c.insert(key.into(), Tag::List(list));
            }
        }
        if !c.is_empty() {
            item.insert("components".into(), Tag::Compound(c));
        }
    } else {
        item.insert("Count".into(), Tag::Byte(count as i8));
        let mut tag = Compound::new();
        for (k, raw) in &spec.extra {
            if LEGACY_MANAGED.contains(&k.as_str()) && k != "display" {
                continue;
            }
            tag.insert(k.clone(), snbt::parse(raw).map_err(|e| anyhow::anyhow!("tag {k}: {e}"))?);
        }
        let mut display = match tag.shift_remove("display") {
            Some(Tag::Compound(d)) => d,
            _ => Compound::new(),
        };
        if let Some(name) = &spec.name {
            display.insert("Name".into(), text::write_any(name, true));
        }
        if !spec.lore.is_empty() {
            display.insert(
                "Lore".into(),
                Tag::List(spec.lore.iter().map(|l| text::write_any(l, true)).collect()),
            );
        }
        if let Some(rgb) = spec.dyed_color {
            display.insert("color".into(), Tag::Int(rgb));
        }
        if !display.is_empty() {
            tag.insert("display".into(), Tag::Compound(display));
        }
        let ench = |list: &[Enchant]| {
            Tag::List(
                list.iter()
                    .map(|e| {
                        let mut c = Compound::new();
                        c.insert("id".into(), Tag::String(normalize_id(&e.id)));
                        c.insert("lvl".into(), Tag::Short(e.level.clamp(1, 255) as i16));
                        Tag::Compound(c)
                    })
                    .collect(),
            )
        };
        if !spec.enchantments.is_empty() {
            tag.insert("Enchantments".into(), ench(&spec.enchantments));
        } else if spec.glint == Some(true) {
            tag.insert("Enchantments".into(), Tag::List(vec![Tag::Compound(Compound::new())]));
        }
        if !spec.stored_enchantments.is_empty() {
            tag.insert("StoredEnchantments".into(), ench(&spec.stored_enchantments));
        }
        if let Some(d) = spec.damage
            && d > 0
        {
            tag.insert("Damage".into(), Tag::Int(d));
        }
        if spec.unbreakable {
            tag.insert("Unbreakable".into(), Tag::Byte(1));
        }
        if let Some(p) = &spec.potion {
            if let Some(potion) = &p.potion {
                tag.insert("Potion".into(), Tag::String(normalize_id(potion)));
            }
            if let Some(color) = p.custom_color {
                tag.insert("CustomPotionColor".into(), Tag::Int(color));
            }
            if !p.effects.is_empty() {
                tag.insert(
                    "CustomPotionEffects".into(),
                    Tag::List(p.effects.iter().map(|e| Tag::Compound(effect_to(e))).collect()),
                );
            }
        }
        if let Some(t) = &spec.trim {
            let mut tc = Compound::new();
            tc.insert("material".into(), Tag::String(normalize_id(&t.material)));
            tc.insert("pattern".into(), Tag::String(normalize_id(&t.pattern)));
            tag.insert("Trim".into(), Tag::Compound(tc));
        }
        if let Some(entries) = &spec.container {
            let mut list = Vec::new();
            for e in entries {
                if let Some(mut child) = build(&e.item, dv)? {
                    child.insert("Slot".into(), Tag::Byte(e.slot.clamp(0, 127) as i8));
                    list.push(Tag::Compound(child));
                }
            }
            let mut bet = match tag.shift_remove("BlockEntityTag") {
                Some(Tag::Compound(b)) => b,
                _ => Compound::new(),
            };
            bet.insert("Items".into(), Tag::List(list));
            tag.insert("BlockEntityTag".into(), Tag::Compound(bet));
        }
        if !tag.is_empty() {
            item.insert("tag".into(), Tag::Compound(tag));
        }
    }
    Ok(Some(item))
}

/// `minecraft:stone[minecraft:custom_name=...]` (1.20.5+) or `minecraft:stone{...}` (legacy): the form
/// accepted by `/give`, `/item` and Bukkit's `ItemFactory#createItemStack`.
pub fn to_command_string(item: &Compound) -> String {
    let id = item.get_str("id").unwrap_or("minecraft:air");
    if let Some(components) = item.get_compound("components") {
        let mut out = String::from(id);
        if !components.is_empty() {
            out.push('[');
            for (i, (k, v)) in components.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(k);
                out.push('=');
                out.push_str(&snbt::to_snbt(v));
            }
            out.push(']');
        }
        out
    } else if let Some(tag) = item.get_compound("tag") {
        format!("{id}{}", snbt::compound_to_snbt(tag))
    } else {
        id.to_string()
    }
}

/// Parses `id[k=v,...]`, `id{tag}` or a full SNBT item compound into an item compound.
pub fn from_command_string(input: &str, count: i32, dv: i32) -> anyhow::Result<Compound> {
    let input = input.trim();
    if input.starts_with('{') {
        return snbt::parse_compound(input);
    }
    let mut p = snbt::Parser::new(input);
    let id = normalize_id(&p.resource_location());
    let mut item = Compound::new();
    item.insert("id".into(), Tag::String(id));
    if dv >= DV_COMPONENTS {
        item.insert("count".into(), Tag::Int(count));
    } else {
        item.insert("Count".into(), Tag::Byte(count as i8));
    }
    p.ws();
    match p.peek() {
        Some('[') => {
            p.pos += 1;
            let mut components = Compound::new();
            if !p.eat(']') {
                loop {
                    let removed = p.eat('!');
                    p.ws();
                    let key = if matches!(p.peek(), Some('"') | Some('\'')) { p.key()? } else { p.resource_location() };
                    let key = normalize_id(&key);
                    if removed {
                        // removals have no meaning for a standalone stack
                    } else {
                        p.expect('=')?;
                        let v = p.value(0)?;
                        components.insert(key, v);
                    }
                    if p.eat(',') {
                        continue;
                    }
                    p.expect(']')?;
                    break;
                }
            }
            if !components.is_empty() {
                item.insert("components".into(), Tag::Compound(components));
            }
        }
        Some('{') => {
            let tag = p.value(0)?;
            item.insert("tag".into(), tag);
        }
        _ => {}
    }
    Ok(item)
}

/// View → spec without loss (used for moving / re-wrapping items server side).
pub fn spec_from_raw(item: &Compound) -> ItemSpec {
    ItemSpec { raw: Some(snbt::compound_to_snbt(item)), ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_modern() -> Compound {
        snbt::parse_compound(r#"{id:"minecraft:diamond_sword",count:1,components:{"minecraft:lore":[{color:"gray",text:"A legendary blade"}],"minecraft:custom_name":{italic:0b,text:"Excalibur",color:"gold"},"minecraft:enchantments":{"minecraft:sharpness":5,"minecraft:unbreaking":3},"minecraft:damage":120,"minecraft:custom_data":{foo:1b}}}"#).unwrap()
    }

    #[test]
    fn view_modern() {
        let v = view(&sample_modern(), Some(0));
        assert_eq!(v.id, "minecraft:diamond_sword");
        assert_eq!(v.enchantments.len(), 2);
        assert_eq!(v.damage, Some(120));
        assert_eq!(v.name.as_ref().unwrap()["italic"], Value::Bool(false));
        assert_eq!(v.extra.len(), 1);
        assert!(v.extra.contains_key("minecraft:custom_data"));
    }

    #[test]
    fn view_shulker() {
        let c = snbt::parse_compound(r#"{id:"minecraft:shulker_box",count:1,components:{"minecraft:container":[{slot:0,item:{id:"minecraft:diamond",count:5}},{slot:26,item:{id:"minecraft:enchanted_book",components:{"minecraft:stored_enchantments":{"minecraft:mending":1}}}}]}}"#).unwrap();
        let v = view(&c, None);
        let inner = v.container.unwrap();
        assert_eq!(inner.len(), 2);
        assert_eq!(inner[1].slot, Some(26));
        assert_eq!(inner[1].count, 1);
        assert_eq!(inner[1].stored_enchantments[0].id, "minecraft:mending");
    }

    #[test]
    fn view_legacy() {
        let c = snbt::parse_compound(r#"{id:"minecraft:diamond_sword",Count:1b,tag:{display:{Name:'{"text":"Old"}',Lore:['"line"']},Enchantments:[{id:"minecraft:sharpness",lvl:3s}],Damage:5,Unbreakable:1b,CustomThing:7}}"#).unwrap();
        let v = view(&c, Some(3));
        assert_eq!(v.name.unwrap()["text"], "Old");
        assert_eq!(v.lore[0], Value::String("line".into()));
        assert_eq!(v.enchantments[0].level, 3);
        assert!(v.unbreakable);
        assert!(v.extra.contains_key("CustomThing"));
    }

    #[test]
    fn build_roundtrip_modern_and_legacy() {
        for dv in [3700, 3953, 4790] {
            let spec = ItemSpec {
                id: "diamond_sword".into(),
                count: 1,
                name: Some(serde_json::json!({"text": "Hi", "italic": false})),
                lore: vec![serde_json::json!({"text": "l1"})],
                enchantments: vec![Enchant { id: "sharpness".into(), level: 5 }],
                damage: Some(3),
                unbreakable: true,
                dyed_color: None,
                extra: IndexMap::from([("minecraft:custom_data".into(), "{a:1b}".into())]),
                ..Default::default()
            };
            let item = build(&spec, dv).unwrap().unwrap();
            let v = view(&item, None);
            assert_eq!(v.name.unwrap()["text"], "Hi", "dv {dv}");
            assert_eq!(v.enchantments, vec![Enchant { id: "minecraft:sharpness".into(), level: 5 }]);
            assert_eq!(v.damage, Some(3));
            assert!(v.unbreakable);
        }
    }

    #[test]
    fn command_string_roundtrip() {
        let item = sample_modern();
        let s = to_command_string(&item);
        assert!(s.starts_with("minecraft:diamond_sword[minecraft:lore="));
        let back = from_command_string(&s, 1, 4790).unwrap();
        assert_eq!(back.get("components"), item.get("components"));
    }
}
