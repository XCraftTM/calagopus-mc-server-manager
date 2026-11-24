//! Map colors derived from the game's own textures: every block's top texture is averaged, biome
//! tints come from the biome definitions plus the grass/foliage color maps. Works for any version
//! and picks up resource pack changes automatically.

use crate::mc::assets::AssetStack;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub enum Tint {
    None,
    Grass,
    Foliage,
    DryFoliage,
    Water,
    Fixed(u32),
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug)]
pub struct BlockColor {
    pub rgba: [u8; 4],
    pub tint: Tint,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug)]
pub struct BiomeColor {
    pub grass: u32,
    pub foliage: u32,
    pub dry_foliage: u32,
    pub water: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct ColorTable {
    pub blocks: HashMap<String, BlockColor>,
    pub biomes: HashMap<String, BiomeColor>,
}

const DEFAULT_BIOME: BiomeColor = BiomeColor { grass: 0x91bd59, foliage: 0x77ab2f, dry_foliage: 0x8c6d43, water: 0x3f76e4 };

impl ColorTable {
    pub fn biome(&self, id: &str) -> BiomeColor {
        self.biomes.get(id).copied().unwrap_or(DEFAULT_BIOME)
    }

    /// Final color of a block in a biome; `None` for air / unknown fully transparent blocks.
    pub fn color(&self, block: &str, biome: &str) -> Option<[u8; 4]> {
        Some(self.tinted(self.block(block)?, biome))
    }

    /// A block's untinted colour, `None` for unknown and fully transparent blocks.
    pub fn block(&self, block: &str) -> Option<BlockColor> {
        self.blocks.get(block).copied().filter(|c| c.rgba[3] != 0)
    }

    /// The block colour with the biome's tint applied.
    pub fn tinted(&self, c: BlockColor, biome: &str) -> [u8; 4] {
        let tint = match c.tint {
            Tint::None => return c.rgba,
            Tint::Grass => self.biome(biome).grass,
            Tint::Foliage => self.biome(biome).foliage,
            Tint::DryFoliage => self.biome(biome).dry_foliage,
            Tint::Water => self.biome(biome).water,
            Tint::Fixed(rgb) => rgb,
        };
        let mul = |ch: u8, shift: u32| ((ch as u32 * ((tint >> shift) & 0xff)) / 255) as u8;
        [mul(c.rgba[0], 16), mul(c.rgba[1], 8), mul(c.rgba[2], 0), c.rgba[3]]
    }
}

fn tint_for(block: &str) -> Tint {
    let name = block.trim_start_matches("minecraft:");
    match name {
        "grass_block" | "short_grass" | "grass" | "tall_grass" | "fern" | "large_fern" | "potted_fern" | "sugar_cane"
        | "bush" | "short_dry_grass" => Tint::Grass,
        "birch_leaves" => Tint::Fixed(0x80a755),
        "spruce_leaves" => Tint::Fixed(0x619961),
        "lily_pad" => Tint::Fixed(0x208030),
        "leaf_litter" => Tint::DryFoliage,
        "oak_leaves" | "jungle_leaves" | "acacia_leaves" | "dark_oak_leaves" | "mangrove_leaves" | "vine" => Tint::Foliage,
        "water" | "bubble_column" => Tint::Water,
        "melon_stem" | "pumpkin_stem" => Tint::Fixed(0xe0c71c),
        "attached_melon_stem" | "attached_pumpkin_stem" => Tint::Fixed(0xe0c71c),
        _ => Tint::None,
    }
}

fn parse_color(v: &Value) -> Option<u32> {
    match v {
        Value::Number(n) => n.as_i64().map(|x| (x as u32) & 0xffffff),
        Value::String(s) => u32::from_str_radix(s.trim_start_matches('#'), 16).ok(),
        _ => None,
    }
}

fn texture_path(reference: &str) -> String {
    let (ns, path) = reference.split_once(':').unwrap_or(("minecraft", reference));
    format!("assets/{ns}/textures/{path}.png")
}

pub fn model_path(reference: &str) -> String {
    let (ns, path) = reference.split_once(':').unwrap_or(("minecraft", reference));
    format!("assets/{ns}/models/{path}.json")
}

/// Merged textures of a model including its parents (child entries win).
pub fn model_textures(assets: &AssetStack, model: &str) -> HashMap<String, String> {
    let mut chain = Vec::new();
    let mut current = Some(model.to_string());
    while let Some(m) = current.take() {
        if chain.len() > 16 {
            break;
        }
        let Some(json) = assets.read_json(&model_path(&m)) else { break };
        current = json.get("parent").and_then(Value::as_str).map(str::to_string);
        chain.push(json);
    }
    let mut textures = HashMap::new();
    for json in chain.iter().rev() {
        if let Some(t) = json.get("textures").and_then(Value::as_object) {
            for (k, v) in t {
                let v = match v {
                    Value::String(s) => s.clone(),
                    Value::Object(o) => o.get("sprite").and_then(Value::as_str).unwrap_or_default().to_string(),
                    _ => continue,
                };
                textures.insert(k.clone(), v);
            }
        }
    }
    // resolve #references
    let keys: Vec<String> = textures.keys().cloned().collect();
    for k in keys {
        let mut v = textures[&k].clone();
        let mut guard = 0;
        while let Some(r) = v.strip_prefix('#') {
            guard += 1;
            if guard > 8 {
                break;
            }
            match textures.get(r) {
                Some(next) => v = next.clone(),
                None => break,
            }
        }
        textures.insert(k, v);
    }
    textures
}

fn first_model(blockstate: &Value) -> Option<String> {
    let pick = |v: &Value| -> Option<String> {
        let v = if let Value::Array(a) = v { a.first()? } else { v };
        v.get("model").and_then(Value::as_str).map(str::to_string)
    };
    if let Some(variants) = blockstate.get("variants").and_then(Value::as_object) {
        // prefer the default-looking variant (empty key or the first one)
        return variants.get("").and_then(pick).or_else(|| variants.values().next().and_then(pick));
    }
    blockstate
        .get("multipart")
        .and_then(Value::as_array)
        .and_then(|parts| parts.iter().find_map(|p| p.get("apply").and_then(pick)))
}

/// Average color of the top-most frame of a texture (ignores fully transparent pixels).
pub fn average_color(png: &[u8]) -> Option<[u8; 4]> {
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    let frame_h = w.min(h);
    let (mut r, mut g, mut b, mut n, mut total) = (0u64, 0u64, 0u64, 0u64, 0u64);
    for y in 0..frame_h {
        for x in 0..w {
            let p = img.get_pixel(x, y).0;
            total += 1;
            if p[3] > 16 {
                r += p[0] as u64;
                g += p[1] as u64;
                b += p[2] as u64;
                n += 1;
            }
        }
    }
    if n == 0 {
        return Some([0, 0, 0, 0]);
    }
    Some([(r / n) as u8, (g / n) as u8, (b / n) as u8, ((n * 255) / total.max(1)).max(1) as u8])
}

pub fn build(assets: &AssetStack) -> ColorTable {
    let mut table = ColorTable::default();

    for file in assets.list("assets/minecraft/blockstates/") {
        let Some(name) = file.strip_suffix(".json") else { continue };
        let id = format!("minecraft:{name}");
        if matches!(name, "air" | "cave_air" | "void_air" | "light" | "barrier" | "structure_void") {
            table.blocks.insert(id, BlockColor { rgba: [0, 0, 0, 0], tint: Tint::None });
            continue;
        }
        let tint = tint_for(&id);
        let texture = if name == "water" || name == "bubble_column" {
            Some("minecraft:block/water_still".to_string())
        } else if name == "lava" {
            Some("minecraft:block/lava_still".to_string())
        } else {
            assets
                .read_json(&format!("assets/minecraft/blockstates/{file}"))
                .and_then(|bs| first_model(&bs))
                .map(|model| model_textures(assets, &model))
                .and_then(|t| {
                    let order: &[&str] = if name == "grass_block" {
                        &["top"]
                    } else {
                        &["top", "up", "end", "all", "texture", "cross", "plant", "crop", "side", "particle"]
                    };
                    order.iter().find_map(|k| t.get(*k).cloned()).or_else(|| t.values().next().cloned())
                })
        };
        let Some(texture) = texture else { continue };
        if let Some(rgba) = assets.read(&texture_path(&texture)).and_then(|png| average_color(&png)) {
            table.blocks.insert(id, BlockColor { rgba, tint });
        }
    }

    let grass_map = assets
        .read("assets/minecraft/textures/colormap/grass.png")
        .and_then(|b| image::load_from_memory_with_format(&b, image::ImageFormat::Png).ok())
        .map(|i| i.to_rgba8());
    let foliage_map = assets
        .read("assets/minecraft/textures/colormap/foliage.png")
        .and_then(|b| image::load_from_memory_with_format(&b, image::ImageFormat::Png).ok())
        .map(|i| i.to_rgba8());
    let lookup = |map: &Option<image::RgbaImage>, temp: f64, downfall: f64, fallback: u32| -> u32 {
        let Some(m) = map else { return fallback };
        let t = temp.clamp(0.0, 1.0);
        let d = downfall.clamp(0.0, 1.0) * t;
        let x = (((1.0 - t) * 255.0) as u32).min(m.width() - 1);
        let y = (((1.0 - d) * 255.0) as u32).min(m.height() - 1);
        let p = m.get_pixel(x, y).0;
        ((p[0] as u32) << 16) | ((p[1] as u32) << 8) | p[2] as u32
    };

    for file in assets.list("data/minecraft/worldgen/biome/") {
        let Some(name) = file.strip_suffix(".json") else { continue };
        let Some(json) = assets.read_json(&format!("data/minecraft/worldgen/biome/{file}")) else { continue };
        let temp = json.get("temperature").and_then(Value::as_f64).unwrap_or(0.8);
        let downfall = json.get("downfall").and_then(Value::as_f64).unwrap_or(0.4);
        let effects = json.get("effects").cloned().unwrap_or(Value::Null);
        let mut grass = effects.get("grass_color").and_then(parse_color).unwrap_or_else(|| lookup(&grass_map, temp, downfall, DEFAULT_BIOME.grass));
        match effects.get("grass_color_modifier").and_then(Value::as_str) {
            Some("swamp") => grass = 0x6a7039,
            Some("dark_forest") => grass = ((grass & 0xfefefe) + 0x28340a) >> 1,
            _ => {}
        }
        let foliage = effects.get("foliage_color").and_then(parse_color).unwrap_or_else(|| lookup(&foliage_map, temp, downfall, DEFAULT_BIOME.foliage));
        let dry_foliage = effects.get("dry_foliage_color").and_then(parse_color).unwrap_or(DEFAULT_BIOME.dry_foliage);
        let water = effects
            .get("water_color")
            .and_then(parse_color)
            .or_else(|| json.pointer("/attributes/minecraft:visual~1water_color").and_then(parse_color))
            .unwrap_or(DEFAULT_BIOME.water);
        table
            .biomes
            .insert(format!("minecraft:{name}"), BiomeColor { grass, foliage, dry_foliage, water });
    }
    table
}
