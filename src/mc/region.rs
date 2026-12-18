//! Region files → top-down map tiles (512×512 px, one pixel per block): Anvil (`r.<x>.<z>.mca`) and
//! Pumpkin's own format (`r.<x>.<z>.pump`, see [`pump`]).
//!
//! Supports chunk formats from 1.8 up to 26.x: numeric `Blocks`/`Add`/`Data` arrays of 1.8–1.12
//! (turned into 1.13.2 block states with the game's own table), the `Level` wrapper and
//! `Sections/Palette/BlockStates` of 1.13–1.17, the flattened `sections/block_states/biomes` of
//! 1.18+, packed arrays with (pre-1.16) and without (1.16+) values spanning longs.

use crate::{
    mc::{
        colors::{BlockColor, ColorTable},
        pump,
    },
    nbt::{self, Compound, CompoundExt, Tag},
};

pub const TILE: u32 = 512;

/// Palette indices of a section's 4096 blocks (yzx order).
enum Indices<'a> {
    /// The palette has a single entry.
    Single,
    /// Read straight from the packed longs: most sections below the surface are never looked at,
    /// so unpacking all of them up front was most of a render's time.
    Packed { data: &'a [i64], bits: usize, spanning: bool },
    Unpacked(Vec<u16>),
    /// One byte per block (Pumpkin's format).
    Bytes(&'a [u8]),
}

impl Indices<'_> {
    fn get(&self, i: usize) -> usize {
        match self {
            Indices::Single => 0,
            Indices::Unpacked(v) => v.get(i).copied().unwrap_or(0) as usize,
            Indices::Bytes(b) => b.get(i).copied().unwrap_or(0) as usize,
            &Indices::Packed { data, bits, spanning } => {
                let (word, offset) = if spanning {
                    (i * bits / 64, i * bits % 64)
                } else {
                    let per_long = 64 / bits;
                    (i / per_long, (i % per_long) * bits)
                };
                let Some(&lo) = data.get(word) else { return 0 };
                let mut v = (lo as u64) >> offset;
                if spanning
                    && offset + bits > 64
                    && let Some(&hi) = data.get(word + 1)
                {
                    v |= (hi as u64) << (64 - offset);
                }
                (v & ((1u64 << bits) - 1)) as usize
            }
        }
    }
}

struct Section<'a> {
    y: i32,
    palette: Vec<&'a str>,
    indices: Indices<'a>,
    biome_palette: Vec<&'a str>,
    /// 64 biome indices (4×4×4 cells) or empty
    biome_indices: Vec<u16>,
}

impl<'a> Section<'a> {
    fn index(&self, x: usize, y: usize, z: usize) -> usize {
        self.indices.get((y << 8) | (z << 4) | x)
    }

    fn block(&self, x: usize, y: usize, z: usize) -> &'a str {
        self.palette.get(self.index(x, y, z)).copied().unwrap_or("minecraft:air")
    }

    fn biome(&self, x: usize, y: usize, z: usize) -> Option<&'a str> {
        if self.biome_palette.len() < 2 || self.biome_indices.is_empty() {
            return self.biome_palette.first().copied();
        }
        let i = self.biome_indices[((y >> 2) << 4) | ((z >> 2) << 2) | (x >> 2)] as usize;
        self.biome_palette.get(i).copied()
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

fn palette_names(list: Option<&Vec<Tag>>) -> Vec<&str> {
    list.map(|l| {
        l.iter()
            .map(|t| match t {
                Tag::Compound(c) => c.get_str("Name").unwrap_or("minecraft:air"),
                Tag::String(s) => s.as_str(),
                _ => "minecraft:air",
            })
            .collect()
    })
    .unwrap_or_default()
}

fn parse_sections(chunk: &Compound, data_version: i32) -> Vec<Section<'_>> {
    let spanning = data_version < 2527; // 20w17a: values no longer span longs
    let mut out = Vec::new();
    let list = chunk.get_list("sections").or_else(|| chunk.get_list("Sections"));
    for s in list.into_iter().flatten().filter_map(Tag::as_compound).take(256) {
        let Some(y) = s.get_i64("Y").or(Some(0)).filter(|y| (-128..=127).contains(y)) else {
            continue;
        };
        let y = y as i32;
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
                Indices::Packed { data: longs, bits, spanning }
            }
            _ => Indices::Single,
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

/// The sections of a chunk in Pumpkin's format, highest first.
fn pump_sections<'p>(chunk: &pump::Chunk<'p>) -> Vec<Section<'p>> {
    let mut out: Vec<Section<'p>> = chunk
        .sections
        .iter()
        .map(|s| {
            let (palette, indices) = match &s.blocks {
                pump::Blocks::Single(entry) => (vec![chunk.block(*entry)], Indices::Single),
                pump::Blocks::Indexed { palette, indices } => (palette.iter().map(|e| chunk.block(*e)).collect(), Indices::Bytes(indices)),
                pump::Blocks::Dense(raw) => {
                    let mut palette = Vec::new();
                    let mut seen: std::collections::HashMap<u16, u16> = std::collections::HashMap::new();
                    let indices = raw
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|b| {
                            let entry = u16::from_be_bytes(*b);
                            *seen.entry(entry).or_insert_with(|| {
                                palette.push(chunk.block(entry));
                                (palette.len() - 1) as u16
                            })
                        })
                        .collect();
                    (palette, Indices::Unpacked(indices))
                }
            };
            let mut biome_palette = Vec::new();
            let mut biome_indices = Vec::new();
            if let [one] = s.biomes.as_slice() {
                biome_palette.push(chunk.biome(*one));
            } else {
                let mut seen: std::collections::HashMap<u16, u16> = std::collections::HashMap::new();
                for entry in &s.biomes {
                    biome_indices.push(*seen.entry(*entry).or_insert_with(|| {
                        biome_palette.push(chunk.biome(*entry));
                        (biome_palette.len() - 1) as u16
                    }));
                }
                biome_indices.resize(64, 0);
            }
            Section { y: s.y, palette, indices, biome_palette, biome_indices }
        })
        .collect();
    out.sort_by_key(|s| std::cmp::Reverse(s.y));
    out
}

/// A 1.8–1.12 section: block ids (8 bits, plus 4 from `Add`) and metadata (4 bits), yzx order.
fn legacy_section(y: i32, blocks: &[i8], s: &Compound) -> Section<'static> {
    let nibbles = |key: &str| match s.get(key) {
        Some(Tag::ByteArray(a)) if a.len() >= 2048 => Some(a.clone()),
        _ => None,
    };
    let (data, add) = (nibbles("Data"), nibbles("Add"));
    let nibble = |a: &Option<Vec<i8>>, i: usize| a.as_ref().map(|a| ((a[i >> 1] as u8) >> ((i & 1) * 4)) & 15).unwrap_or(0);
    let mut palette: Vec<&'static str> = Vec::new();
    let mut seen: std::collections::HashMap<u16, u16> = std::collections::HashMap::new();
    let mut indices = Vec::with_capacity(4096);
    for (i, &block) in blocks.iter().take(4096).enumerate() {
        let id = (block as u8 as u16) | ((nibble(&add, i) as u16) << 8);
        let meta = nibble(&data, i);
        let key = (id << 4) | meta as u16;
        let index = *seen.entry(key).or_insert_with(|| {
            palette.push(crate::mc::legacy::block_state(id, meta).name.as_str());
            (palette.len() - 1) as u16
        });
        indices.push(index);
    }
    indices.resize(4096, 0);
    Section { y, palette, indices: Indices::Unpacked(indices), biome_palette: Vec::new(), biome_indices: Vec::new() }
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

/// Small plants drawn as the ground they grow on, like the game's own maps do: flowers and grass
/// otherwise speckle meadows and forests.
fn is_decoration(name: &str) -> bool {
    is_passable(name) && !is_air(name) && !matches!(name, "minecraft:snow" | "minecraft:sugar_cane" | "minecraft:sweet_berry_bush" | "minecraft:vine" | "minecraft:glow_lichen")
}

/// What a palette entry means for the map, worked out once per section instead of per block.
#[derive(Clone, Copy)]
enum Kind {
    Air,
    Water,
    /// unknown, invisible or a decoration: look further down
    Skip,
    Block(BlockColor),
}

fn kind(name: &str, colors: &ColorTable, water: bool) -> Kind {
    if is_air(name) {
        Kind::Air
    } else if is_water(name) {
        if water { Kind::Water } else { Kind::Skip }
    } else if is_decoration(name) {
        Kind::Skip
    } else {
        colors.block(name).map_or(Kind::Skip, Kind::Block)
    }
}

struct Prepared<'s, 'a> {
    section: &'s Section<'a>,
    kinds: Vec<Kind>,
    empty: bool,
}

fn prepare<'s, 'a>(sections: &'s [Section<'a>], colors: &ColorTable, water: bool) -> Vec<Prepared<'s, 'a>> {
    sections
        .iter()
        .map(|section| {
            let kinds: Vec<Kind> = section.palette.iter().map(|n| kind(n, colors, water)).collect();
            // a single entry is the whole section; with more, unused entries may linger in the palette
            let empty = kinds.len() == 1 && matches!(kinds[0], Kind::Air);
            Prepared { section, kinds, empty }
        })
        .collect()
}

/// Deeper water than this all shades the same.
const DEEP_WATER: i32 = 13;
const PLAINS: &str = "minecraft:plains";

fn scan_column(sections: &[Prepared], x: usize, z: usize, mode: Mode, colors: &ColorTable, water: Option<BlockColor>) -> Column {
    let mut seen_air = matches!(mode, Mode::Surface);
    let mut water_top: Option<(i32, &str)> = None;
    let water_column = |wy: i32, biome: &str, depth: i32| Column {
        color: water.map(|w| colors.tinted(w, biome)),
        height: wy,
        water_depth: depth,
    };
    for p in sections {
        let top = match mode {
            Mode::Surface => 15,
            Mode::Cave { start_y } => (start_y - p.section.y * 16).min(15),
        };
        if top < 0 {
            continue;
        }
        if p.empty {
            seen_air = true;
            continue;
        }
        for ly in (0..=top as usize).rev() {
            let y = p.section.y * 16 + ly as i32;
            match p.kinds.get(p.section.index(x, ly, z)).copied().unwrap_or(Kind::Air) {
                Kind::Air => seen_air = true,
                _ if !seen_air => {}
                Kind::Skip => {}
                Kind::Water => match water_top {
                    None => water_top = Some((y, p.section.biome(x, ly, z).unwrap_or(PLAINS))),
                    Some((wy, biome)) if wy - y >= DEEP_WATER => return water_column(wy, biome, DEEP_WATER),
                    Some(_) => {}
                },
                Kind::Block(c) => {
                    if let Some((wy, biome)) = water_top {
                        return water_column(wy, biome, wy - y);
                    }
                    let biome = p.section.biome(x, ly, z).unwrap_or(PLAINS);
                    return Column { color: Some(colors.tinted(c, biome)), height: y, water_depth: 0 };
                }
            }
        }
    }
    match water_top {
        Some((wy, biome)) => water_column(wy, biome, DEEP_WATER),
        None => Column { color: None, height: i32::MIN, water_depth: 0 },
    }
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
        1 | 2 => nbt::decompress(body, 16 * 1024 * 1024).ok()?,
        3 if body.len() <= 16 * 1024 * 1024 => body.to_vec(),
        _ => return None,
    };
    nbt::read_root_with_limit(&raw, 16 * 1024 * 1024, 64 * 1024 * 1024).ok().map(|(_, c)| c)
}

/// Where a player can stand at block x/z: on the highest block (surface), or on the first floor
/// with two free blocks above it below the ceiling (nether). `None` when the chunk isn't generated.
pub fn standing_y(region: &[u8], x: i32, z: i32, mode: Mode) -> Option<i32> {
    let (cx, cz) = (((x >> 4) & 31) as usize, ((z >> 4) & 31) as usize);
    if pump::is_pump(region) {
        let payload = pump::payload(region, cz * 32 + cx)?;
        let chunk = pump::parse(&payload)?;
        return standing_in(&pump_sections(&chunk), x, z, mode);
    }
    let root = chunk_at(region, cx, cz)?;
    // DataVersion sits on the root compound in 1.13–1.17 (next to `Level`), not inside `Level`
    let dv = root.get_i64("DataVersion").unwrap_or(3000) as i32;
    let chunk = root.get_compound("Level").unwrap_or(&root);
    standing_in(&parse_sections(chunk, dv), x, z, mode)
}

fn standing_in(sections: &[Section], x: i32, z: i32, mode: Mode) -> Option<i32> {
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
    // `status` since 26.4
    match chunk.get_str("Status").or_else(|| chunk.get_str("status")) {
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

    if region.len() < 8192 {
        return (vec![0u8; size * size * 4], 0);
    }
    let water = colors.block("minecraft:water");
    let mut draw = |i: usize, sections: &[Section]| {
        if sections.is_empty() {
            return;
        }
        let (cx, cz) = (i % 32, i / 32);
        let sections = prepare(sections, colors, water.is_some());
        rendered += 1;
        for z in 0..16 {
            for x in 0..16 {
                let col = scan_column(&sections, x, z, mode, colors, water);
                let px = cx * 16 + x;
                let pz = cz * 16 + z;
                let idx = pz * size + px;
                heights[idx] = col.height;
                depth[idx] = col.water_depth;
                base[idx] = col.color;
            }
        }
    };
    let is_pump = pump::is_pump(region);
    // one chunk at a time: holding all 1024 parsed chunks took hundreds of megabytes
    for i in 0..1024 {
        if is_pump {
            let Some(payload) = pump::payload(region, i) else { continue };
            if let Some(chunk) = pump::parse(&payload).filter(|c| c.full) {
                draw(i, &pump_sections(&chunk));
            }
            continue;
        }
        let Some(root) = chunk_at_index(region, i) else { continue };
        let dv = root.get_i64("DataVersion").unwrap_or(0) as i32;
        let chunk = root.get_compound("Level").unwrap_or(&root);
        if chunk_is_complete(chunk) {
            draw(i, &parse_sections(chunk, dv));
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

/// The file names a region may have: Anvil, or Pumpkin's format.
pub fn region_names(x: i32, z: i32) -> [String; 2] {
    [format!("r.{x}.{z}.mca"), format!("r.{x}.{z}.pump")]
}

/// `r.-1.2.mca` or `r.-1.2.pump` → (-1, 2)
pub fn parse_region_name(name: &str) -> Option<(i32, i32)> {
    let rest = name.strip_prefix("r.")?;
    let rest = rest.strip_suffix(".mca").or_else(|| rest.strip_suffix(".pump"))?;
    let (x, z) = rest.split_once('.')?;
    Some((x.parse().ok()?, z.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_pumpkin_regions() {
        let mut colors = ColorTable::default();
        for (name, rgb) in [("minecraft:stone", [125, 125, 125, 255]), ("minecraft:grass_block", [100, 180, 80, 255]), ("minecraft:water", [60, 70, 220, 255])] {
            colors.blocks.insert(name.to_string(), BlockColor { rgba: rgb, tint: crate::mc::colors::Tint::None });
        }
        for named in [true, false] {
            let region = pump::tests::sample_region(named);
            let (pixels, chunks) = render(&region, Mode::Surface, &colors);
            assert_eq!(chunks, 1);
            let at = |x: usize, z: usize| &pixels[(z * TILE as usize + x) * 4..][..4];
            // grass on the western half, water over the eastern one, nothing in the next chunk
            assert!(at(2, 5)[1] > at(2, 5)[2] && at(2, 5)[3] == 255);
            assert!(at(12, 5)[2] > at(12, 5)[1] && at(12, 5)[3] == 255);
            assert_eq!(at(20, 5), [0, 0, 0, 0]);
            // on the grass block at y 64, and on the stone below the water at 63
            assert_eq!(standing_y(&region, 2, 5, Mode::Surface), Some(65));
            assert_eq!(standing_y(&region, 12, 5, Mode::Surface), Some(67));
            assert_eq!(standing_y(&region, 40, 5, Mode::Surface), None);
        }
        assert_eq!(parse_region_name("r.3.-4.pump"), Some((3, -4)));
    }

    #[test]
    fn chunk_status_names() {
        let chunk = |key: &str, value: &str| {
            let mut c = Compound::new();
            c.insert(key.into(), Tag::String(value.into()));
            c
        };
        assert!(chunk_is_complete(&chunk("Status", "minecraft:full")));
        assert!(!chunk_is_complete(&chunk("Status", "minecraft:features")));
        // 26.4 writes the key in lower case
        assert!(chunk_is_complete(&chunk("status", "minecraft:full")));
        assert!(!chunk_is_complete(&chunk("status", "minecraft:noise_biomes")));
        // before 1.13 there is none
        assert!(chunk_is_complete(&Compound::new()));
    }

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

    /// `MCM_BENCH_REGIONS=<dir> cargo test -p dev_xcrafttm_mcmanager --release bench_render -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn bench_render() {
        use crate::mc::colors::Tint;
        let Ok(dir) = std::env::var("MCM_BENCH_REGIONS") else { return };
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let data = std::fs::read(entry.path()).unwrap();
            // a colour for every block of the region, like the game's table has one
            let mut colors = ColorTable::default();
            for (_, _, root) in chunks(&data) {
                let chunk = root.get_compound("Level").unwrap_or(&root);
                for s in chunk.get_list("sections").into_iter().flatten().filter_map(Tag::as_compound) {
                    let palette = s.get_compound("block_states").and_then(|b| b.get_list("palette"));
                    for name in palette_names(palette) {
                        let h = name.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
                        let alpha = if is_air(name) { 0 } else { 255 };
                        colors.blocks.insert(name.to_string(), BlockColor { rgba: [h as u8, (h >> 8) as u8, (h >> 16) as u8, alpha], tint: Tint::None });
                    }
                }
            }
            let start = std::time::Instant::now();
            let runs = 3;
            let mut digest = 0u64;
            for _ in 0..runs {
                let (pixels, n) = render(&data, Mode::Surface, &colors);
                digest = pixels.iter().fold(n as u64, |h, &b| h.wrapping_mul(31).wrapping_add(b as u64));
            }
            println!("{:?}: {:?} per render (digest {digest:x})", entry.file_name(), start.elapsed() / runs);
        }
    }

    #[test]
    fn region_names() {
        assert_eq!(parse_region_name("r.-1.2.mca"), Some((-1, 2)));
        assert_eq!(parse_region_name("r.0.0.mcc"), None);
    }

    #[test]
    fn ignores_out_of_range_section_y() {
        // S7e: a hostile section with extreme Y must not cause huge allocations or bogus heights
        let mut s_bad = Compound::new();
        s_bad.insert("Y".into(), Tag::Int(999_999));
        let mut s_good = Compound::new();
        s_good.insert("Y".into(), Tag::Byte(4));
        let mut bs = Compound::new();
        let mut stone = Compound::new();
        stone.insert("Name".into(), Tag::String("minecraft:stone".into()));
        bs.insert("palette".into(), Tag::List(vec![Tag::Compound(stone)]));
        s_good.insert("block_states".into(), Tag::Compound(bs));

        let mut chunk = Compound::new();
        chunk.insert("DataVersion".into(), Tag::Int(4790));
        chunk.insert("sections".into(), Tag::List(vec![Tag::Compound(s_bad), Tag::Compound(s_good)]));

        let secs = parse_sections(&chunk, 4790);
        assert_eq!(secs.len(), 1);
        assert_eq!(secs[0].y, 4);
    }
}
