//! Anvil region files (`r.<x>.<z>.mca`) → top-down map tiles (512×512 px, one pixel per block).
//!
//! Supports chunk formats from 1.8 up to 26.x: numeric `Blocks`/`Add`/`Data` arrays of 1.8–1.12
//! (turned into 1.13.2 block states with the game's own table), the `Level` wrapper and
//! `Sections/Palette/BlockStates` of 1.13–1.17, the flattened `sections/block_states/biomes` of
//! 1.18+, packed arrays with (pre-1.16) and without (1.16+) values spanning longs.

use crate::{
    mc::colors::ColorTable,
    nbt::{self, Compound, CompoundExt, Tag},
};

pub const TILE: u32 = 512;

struct Section {
    y: i32,
    palette: Vec<String>,
    /// 4096 palette indices (yzx order) or empty when the palette has a single entry
    indices: Vec<u16>,
    biome_palette: Vec<String>,
    /// 64 biome indices (4×4×4 cells) or empty
    biome_indices: Vec<u16>,
}

impl Section {
    fn block(&self, x: usize, y: usize, z: usize) -> &str {
        if self.indices.is_empty() {
            return self.palette.first().map(String::as_str).unwrap_or("minecraft:air");
        }
        let i = self.indices[(y << 8) | (z << 4) | x] as usize;
        self.palette.get(i).map(String::as_str).unwrap_or("minecraft:air")
    }

    fn biome(&self, x: usize, y: usize, z: usize) -> Option<&str> {
        if self.biome_palette.is_empty() {
            return None;
        }
        if self.biome_indices.is_empty() {
            return self.biome_palette.first().map(String::as_str);
        }
        let i = self.biome_indices[((y >> 2) << 4) | ((z >> 2) << 2) | (x >> 2)] as usize;
        self.biome_palette.get(i).map(String::as_str)
    }
}

fn unpack(data: &[i64], bits: usize, count: usize, spanning: bool) -> Vec<u16> {
    let mut out = Vec::with_capacity(count);
    if bits == 0 {
        return vec![0; count];
    }
    let mask = (1u64 << bits) - 1;
    if spanning {
        for i in 0..count {
            let bit = i * bits;
            let (word, offset) = (bit / 64, bit % 64);
            let Some(&lo) = data.get(word) else { break };
            let mut v = (lo as u64) >> offset;
            if offset + bits > 64
                && let Some(&hi) = data.get(word + 1)
            {
                v |= (hi as u64) << (64 - offset);
            }
            out.push((v & mask) as u16);
        }
    } else {
        let per_long = 64 / bits;
        'outer: for &l in data {
            let l = l as u64;
            for j in 0..per_long {
                if out.len() >= count {
                    break 'outer;
                }
                out.push(((l >> (j * bits)) & mask) as u16);
            }
        }
    }
    out.resize(count, 0);
    out
}

fn palette_names(list: Option<&Vec<Tag>>) -> Vec<String> {
    list.map(|l| {
        l.iter()
            .map(|t| match t {
                Tag::Compound(c) => c.get_str("Name").unwrap_or("minecraft:air").to_string(),
                Tag::String(s) => s.clone(),
                _ => "minecraft:air".into(),
            })
            .collect()
    })
    .unwrap_or_default()
}

fn parse_sections(chunk: &Compound, data_version: i32) -> Vec<Section> {
    let spanning = data_version < 2527; // 20w17a: values no longer span longs
    let mut out = Vec::new();
    let list = chunk.get_list("sections").or_else(|| chunk.get_list("Sections"));
    for s in list.into_iter().flatten().filter_map(Tag::as_compound) {
        let y = s.get_i64("Y").unwrap_or(0) as i32;
        if let Some(Tag::ByteArray(blocks)) = s.get("Blocks") {
            out.push(legacy_section(y, blocks, s));
            continue;
        }
        let (palette, data) = if let Some(bs) = s.get_compound("block_states") {
            (palette_names(bs.get_list("palette")), bs.get("data"))
        } else {
            (palette_names(s.get_list("Palette")), s.get("BlockStates"))
        };
        if palette.is_empty() {
            continue;
        }
        let indices = match data {
            Some(Tag::LongArray(longs)) if palette.len() > 1 => {
                let bits = (usize::BITS - (palette.len() - 1).leading_zeros()).max(4) as usize;
                unpack(longs, bits, 4096, spanning)
            }
            _ => Vec::new(),
        };
        let (biome_palette, biome_indices) = match s.get_compound("biomes") {
            Some(b) => {
                let pal = palette_names(b.get_list("palette"));
                let idx = match b.get("data") {
                    Some(Tag::LongArray(longs)) if pal.len() > 1 => {
                        let bits = (usize::BITS - (pal.len() - 1).leading_zeros()) as usize;
                        unpack(longs, bits, 64, false)
                    }
                    _ => Vec::new(),
                };
                (pal, idx)
            }
            None => (Vec::new(), Vec::new()),
        };
        out.push(Section { y, palette, indices, biome_palette, biome_indices });
    }
    out.sort_by_key(|s| std::cmp::Reverse(s.y));
    out
}

/// A 1.8–1.12 section: block ids (8 bits, plus 4 from `Add`) and metadata (4 bits), yzx order.
fn legacy_section(y: i32, blocks: &[i8], s: &Compound) -> Section {
    let nibbles = |key: &str| match s.get(key) {
        Some(Tag::ByteArray(a)) if a.len() >= 2048 => Some(a.clone()),
        _ => None,
    };
    let (data, add) = (nibbles("Data"), nibbles("Add"));
    let nibble = |a: &Option<Vec<i8>>, i: usize| a.as_ref().map(|a| ((a[i >> 1] as u8) >> ((i & 1) * 4)) & 15).unwrap_or(0);
    let mut palette: Vec<String> = Vec::new();
    let mut seen: std::collections::HashMap<u16, u16> = std::collections::HashMap::new();
    let mut indices = Vec::with_capacity(4096);
    for (i, &block) in blocks.iter().take(4096).enumerate() {
        let id = (block as u8 as u16) | ((nibble(&add, i) as u16) << 8);
        let meta = nibble(&data, i);
        let key = (id << 4) | meta as u16;
        let index = *seen.entry(key).or_insert_with(|| {
            palette.push(crate::mc::legacy::block_state(id, meta).name.clone());
            (palette.len() - 1) as u16
        });
        indices.push(index);
    }
    indices.resize(4096, 0);
    Section { y, palette, indices, biome_palette: Vec::new(), biome_indices: Vec::new() }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// Highest block (overworld, end, custom dimensions).
    Surface,
    /// Skip the ceiling and render the first floor below `start_y` (the nether).
    Cave { start_y: i32 },
}

pub fn mode_for(dimension: &str) -> Mode {
    if dimension == "minecraft:the_nether" || dimension.ends_with("_nether") {
        Mode::Cave { start_y: 118 }
    } else {
        Mode::Surface
    }
}

struct Column {
    color: Option<[u8; 4]>,
    height: i32,
    water_depth: i32,
}

fn is_air(name: &str) -> bool {
    matches!(name, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air" | "minecraft:light" | "minecraft:barrier" | "minecraft:structure_void")
}

/// Blocks a player stands in rather than on (like the game's MOTION_BLOCKING heightmap ignores).
fn is_passable(name: &str) -> bool {
    if is_air(name) {
        return true;
    }
    let n = name.trim_start_matches("minecraft:");
    matches!(
        n,
        "short_grass" | "grass" | "tall_grass" | "fern" | "large_fern" | "dead_bush" | "vine" | "glow_lichen" | "snow" | "torch"
            | "wall_torch" | "dandelion" | "poppy" | "blue_orchid" | "allium" | "azure_bluet" | "oxeye_daisy" | "cornflower"
            | "lily_of_the_valley" | "wither_rose" | "sunflower" | "lilac" | "rose_bush" | "peony" | "pink_petals"
            | "brown_mushroom" | "red_mushroom" | "sugar_cane" | "sweet_berry_bush" | "bush" | "firefly_bush"
            | "short_dry_grass" | "tall_dry_grass" | "leaf_litter" | "wildflowers"
    ) || n.ends_with("_tulip")
        || n.ends_with("_sapling")
}

fn is_water(name: &str) -> bool {
    matches!(name, "minecraft:water" | "minecraft:bubble_column" | "minecraft:seagrass" | "minecraft:tall_seagrass" | "minecraft:kelp" | "minecraft:kelp_plant")
}

fn scan_column(sections: &[Section], x: usize, z: usize, mode: Mode, colors: &ColorTable) -> Column {
    let mut seen_air = matches!(mode, Mode::Surface);
    let mut water_top: Option<(i32, [u8; 4])> = None;
    let mut fallback_biome = "minecraft:plains".to_string();
    for s in sections {
        for ly in (0..16).rev() {
            let y = s.y * 16 + ly as i32;
            if let Mode::Cave { start_y } = mode
                && y > start_y
            {
                continue;
            }
            let block = s.block(x, ly, z);
            let biome = s.biome(x, ly, z).map(str::to_string).unwrap_or_else(|| fallback_biome.clone());
            fallback_biome = biome.clone();
            if is_air(block) {
                seen_air = true;
                continue;
            }
            if !seen_air {
                continue;
            }
            if is_water(block) {
                if water_top.is_none()
                    && let Some(c) = colors.color("minecraft:water", &biome)
                {
                    water_top = Some((y, c));
                }
                continue;
            }
            let Some(c) = colors.color(block, &biome) else {
                continue;
            };
            if let Some((wy, wc)) = water_top {
                return Column { color: Some(wc), height: wy, water_depth: wy - y };
            }
            return Column { color: Some(c), height: y, water_depth: 0 };
        }
    }
    if let Some((wy, wc)) = water_top {
        return Column { color: Some(wc), height: wy, water_depth: 32 };
    }
    Column { color: None, height: i32::MIN, water_depth: 0 }
}

/// Reads the chunk compounds of a region file. Chunks stored externally (`.mcc`) or with unsupported
/// compression (LZ4) are skipped.
pub fn chunks(region: &[u8]) -> Vec<(usize, usize, Compound)> {
    if region.len() < 8192 {
        return Vec::new();
    }
    (0..1024).filter_map(|i| chunk_at_index(region, i).map(|c| (i % 32, i / 32, c))).collect()
}

/// One chunk of a region file (`lx`, `lz` in 0..32).
pub fn chunk_at(region: &[u8], lx: usize, lz: usize) -> Option<Compound> {
    if region.len() < 8192 || lx > 31 || lz > 31 {
        return None;
    }
    chunk_at_index(region, lz * 32 + lx)
}

fn chunk_at_index(region: &[u8], i: usize) -> Option<Compound> {
    let loc = u32::from_be_bytes(region[i * 4..i * 4 + 4].try_into().unwrap());
    let offset = ((loc >> 8) as usize) * 4096;
    let sectors = (loc & 0xff) as usize;
    if offset < 8192 || sectors == 0 || offset + 5 > region.len() {
        return None;
    }
    let len = u32::from_be_bytes(region[offset..offset + 4].try_into().unwrap()) as usize;
    let kind = region[offset + 4];
    if len < 1 || offset + 4 + len > region.len() {
        return None;
    }
    let body = &region[offset + 5..offset + 4 + len];
    let raw = match kind {
        1 | 2 => nbt::decompress(body, 64 * 1024 * 1024).ok()?,
        3 => body.to_vec(),
        _ => return None,
    };
    nbt::read_root(&raw).ok().map(|(_, c)| c)
}

/// Where a player can stand at block x/z: on the highest block (surface), or on the first floor
/// with two free blocks above it below the ceiling (nether). `None` when the chunk isn't generated.
pub fn standing_y(region: &[u8], x: i32, z: i32, mode: Mode) -> Option<i32> {
    let chunk = chunk_at(region, ((x >> 4) & 31) as usize, ((z >> 4) & 31) as usize)?;
    let chunk = match chunk.get_compound("Level") {
        Some(level) => level.clone(),
        None => chunk,
    };
    let dv = chunk.get_i64("DataVersion").unwrap_or(3000) as i32;
    let sections = parse_sections(&chunk, dv);
    let (lx, lz) = ((x & 15) as usize, (z & 15) as usize);
    let top = sections.first().map(|s| s.y * 16 + 15)?;
    let bottom = sections.last().map(|s| s.y * 16)?;
    let block = |y: i32| -> &str {
        sections
            .iter()
            .find(|s| s.y == y.div_euclid(16))
            .map(|s| s.block(lx, y.rem_euclid(16) as usize, lz))
            .unwrap_or("minecraft:air")
    };
    match mode {
        Mode::Surface => (bottom..=top).rev().find(|&y| !is_passable(block(y))).map(|y| y + 1),
        Mode::Cave { start_y } => {
            let start = start_y.min(top);
            (bottom + 1..=start)
                .rev()
                .find(|&y| is_air(block(y)) && is_air(block(y + 1)) && !is_air(block(y - 1)) && !block(y - 1).ends_with("lava"))
        }
    }
}

fn chunk_is_complete(chunk: &Compound) -> bool {
    match chunk.get_str("Status") {
        Some(s) => matches!(s, "minecraft:full" | "full" | "postprocessed" | "minecraft:postprocessed" | "fullchunk"),
        None => true,
    }
}

/// Renders a region into RGBA pixels (512×512). Returns `(pixels, chunk_count)`.
pub fn render(region: &[u8], mode: Mode, colors: &ColorTable) -> (Vec<u8>, usize) {
    let size = TILE as usize;
    let mut heights = vec![i32::MIN; size * size];
    let mut depth = vec![0i32; size * size];
    let mut base: Vec<Option<[u8; 4]>> = vec![None; size * size];
    let mut rendered = 0;

    for (cx, cz, root) in chunks(region) {
        let dv = root.get_i64("DataVersion").unwrap_or(0) as i32;
        let chunk = root.get_compound("Level").unwrap_or(&root);
        if !chunk_is_complete(chunk) {
            continue;
        }
        let sections = parse_sections(chunk, dv);
        if sections.is_empty() {
            continue;
        }
        rendered += 1;
        for z in 0..16 {
            for x in 0..16 {
                let col = scan_column(&sections, x, z, mode, colors);
                let px = cx * 16 + x;
                let pz = cz * 16 + z;
                let idx = pz * size + px;
                heights[idx] = col.height;
                depth[idx] = col.water_depth;
                base[idx] = col.color;
            }
        }
    }

    let mut pixels = vec![0u8; size * size * 4];
    for pz in 0..size {
        for px in 0..size {
            let idx = pz * size + px;
            let Some(c) = base[idx] else { continue };
            let shade = if depth[idx] > 0 {
                // deeper water gets darker, like vanilla maps
                match depth[idx] {
                    0..=2 => 1.0,
                    3..=6 => 0.9,
                    7..=12 => 0.8,
                    _ => 0.7,
                }
            } else {
                let north = if pz > 0 { heights[idx - size] } else { heights[idx] };
                let h = heights[idx];
                if north == i32::MIN || h == north {
                    0.92
                } else if h > north {
                    1.0
                } else if h < north - 2 {
                    0.72
                } else {
                    0.82
                }
            };
            let o = idx * 4;
            pixels[o] = (c[0] as f32 * shade) as u8;
            pixels[o + 1] = (c[1] as f32 * shade) as u8;
            pixels[o + 2] = (c[2] as f32 * shade) as u8;
            pixels[o + 3] = 255;
        }
    }
    (pixels, rendered)
}

pub fn encode_png(pixels: &[u8], width: u32, height: u32) -> anyhow::Result<Vec<u8>> {
    let mut out = std::io::Cursor::new(Vec::new());
    let img = image::RgbaImage::from_raw(width, height, pixels.to_vec()).ok_or_else(|| anyhow::anyhow!("bad buffer"))?;
    img.write_to(&mut out, image::ImageFormat::Png)?;
    Ok(out.into_inner())
}

/// Box-filters an RGBA image down by `factor` (a power of two; transparent pixels don't darken
/// their neighbours).
pub fn downscale(pixels: &[u8], width: u32, height: u32, factor: u32) -> (Vec<u8>, u32, u32) {
    let (w, h) = ((width / factor).max(1), (height / factor).max(1));
    let mut out = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let (mut r, mut g, mut b, mut a, mut n) = (0u32, 0u32, 0u32, 0u32, 0u32);
            for dy in 0..factor {
                for dx in 0..factor {
                    let (sx, sy) = (x * factor + dx, y * factor + dy);
                    if sx >= width || sy >= height {
                        continue;
                    }
                    let i = ((sy * width + sx) * 4) as usize;
                    let pa = pixels[i + 3] as u32;
                    a += pa;
                    if pa > 0 {
                        r += pixels[i] as u32 * pa;
                        g += pixels[i + 1] as u32 * pa;
                        b += pixels[i + 2] as u32 * pa;
                        n += pa;
                    }
                }
            }
            let o = ((y * w + x) * 4) as usize;
            if let (Some(r), Some(g), Some(b)) = (r.checked_div(n), g.checked_div(n), b.checked_div(n)) {
                out[o] = r as u8;
                out[o + 1] = g as u8;
                out[o + 2] = b as u8;
            }
            out[o + 3] = (a / (factor * factor)) as u8;
        }
    }
    (out, w, h)
}

/// `r.-1.2.mca` → (-1, 2)
pub fn parse_region_name(name: &str) -> Option<(i32, i32)> {
    let rest = name.strip_prefix("r.")?.strip_suffix(".mca")?;
    let (x, z) = rest.split_once('.')?;
    Some((x.parse().ok()?, z.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpack_modes() {
        // 4 bits, 16 per long, not spanning
        let v = unpack(&[0x0FEDCBA987654321u64 as i64], 4, 16, false);
        assert_eq!(v[0], 1);
        assert_eq!(v[15], 0);
        // 5 bits spanning: value 31 at index 12 crosses the long boundary (bits 60..65)
        let mut data = [0i64; 2];
        data[0] = (0b1111u64 << 60) as i64;
        data[1] = 0b1;
        let v = unpack(&data, 5, 13, true);
        assert_eq!(v[12], 31);
    }

    #[test]
    fn region_names() {
        assert_eq!(parse_region_name("r.-1.2.mca"), Some((-1, 2)));
        assert_eq!(parse_region_name("r.0.0.mcc"), None);
    }
}
