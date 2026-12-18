//! Pumpkin's own region format (`r.<x>.<z>.pump`), the default of a Pumpkin server.
//!
//! A file starts with a 256-byte superblock (`PUMP` + version) followed by 1024 `(sector, length)`
//! entries; sectors are 256 bytes. A chunk is a 12-byte frame header (uncompressed length, XXH64)
//! and one zstd frame holding a `PCHK` payload: a binary layout, not NBT.
//!
//! `PCHK` 4 names every block state and biome it uses. Versions 1 to 3 (still what the 0.3.0 release
//! writes) store the game's numeric block state ids and Pumpkin's biome numbers, which only mean
//! something for one data version: those are looked up in the tables of `src/assets/pump` (written
//! by `scripts/gen-pump-tables.py`). Pumpkin itself refuses such chunks from older data versions.

use std::{collections::HashMap, sync::LazyLock};

const SIGNATURE: &[u8; 8] = b"PUMP\0\0\0\x01";
const SECTOR: usize = 256;
const HEADER: usize = 33 * SECTOR;
const MAX_CHUNK: usize = 16 * 1024 * 1024;
const STATUS_FULL: u8 = 9;
const VOLUME: usize = 4096;
const BIOMES: usize = 64;
const AIR: &str = "minecraft:air";
const PLAINS: &str = "minecraft:plains";

pub fn is_pump(region: &[u8]) -> bool {
    region.len() >= HEADER && region.starts_with(SIGNATURE)
}

/// The ids of one data version: where each block's states start, and the biomes by number.
struct Ids {
    starts: Vec<u32>,
    blocks: Vec<String>,
    biomes: Vec<String>,
}

impl Ids {
    fn parse(text: &str) -> Self {
        let (blocks_text, biomes_text) = text.split_once("\n\n").unwrap_or((text, ""));
        let (mut starts, mut blocks, mut next) = (Vec::new(), Vec::new(), 0u32);
        for line in blocks_text.lines() {
            let Some((name, count)) = line.split_once(' ') else { continue };
            starts.push(next);
            blocks.push(format!("minecraft:{name}"));
            next += count.parse::<u32>().unwrap_or(1);
        }
        let biomes = biomes_text.lines().filter(|l| !l.is_empty()).map(|b| format!("minecraft:{b}")).collect();
        Self { starts, blocks, biomes }
    }

    fn block(&self, state: u16) -> &str {
        let i = self.starts.partition_point(|s| *s <= state as u32);
        self.blocks.get(i.wrapping_sub(1)).map_or(AIR, String::as_str)
    }

    fn biome(&self, id: u16) -> &str {
        self.biomes.get(id as usize).map_or(PLAINS, String::as_str)
    }
}

static IDS: LazyLock<HashMap<i32, Ids>> = LazyLock::new(|| {
    let mut m = HashMap::new();
    m.insert(5023, Ids::parse(include_str!("../assets/pump/5023.txt")));
    m.insert(5136, Ids::parse(include_str!("../assets/pump/5136.txt")));
    m
});

/// The table for a data version. 26.4.1 (5141) changed no block or biome of 26.4 (5136).
fn ids_for(data_version: i32) -> Option<&'static Ids> {
    let key = match data_version {
        5137..=5141 => 5136,
        v => v,
    };
    IDS.get(&key)
}

pub enum Blocks<'a> {
    Single(u16),
    /// A palette of up to 256 entries and one byte per block (yzx order).
    Indexed { palette: Vec<u16>, indices: &'a [u8] },
    /// 4096 big-endian entries.
    Dense(&'a [u8]),
}

pub struct Section<'a> {
    pub y: i32,
    pub blocks: Blocks<'a>,
    /// The biome of each 4×4×4 cell, or one for the whole section.
    pub biomes: Vec<u16>,
}

pub struct Chunk<'a> {
    pub full: bool,
    /// Block states by table index (`PCHK` 4), or `None`: the entries are state ids of [`Chunk::ids`].
    names: Option<Vec<&'a str>>,
    biome_names: Vec<&'a str>,
    ids: Option<&'static Ids>,
    pub sections: Vec<Section<'a>>,
}

impl<'a> Chunk<'a> {
    pub fn block(&self, entry: u16) -> &'a str {
        match (&self.names, self.ids) {
            (Some(names), _) => names.get(entry as usize).copied().unwrap_or(AIR),
            (None, Some(ids)) => ids.block(entry),
            _ => AIR,
        }
    }

    pub fn biome(&self, entry: u16) -> &'a str {
        if let Some(name) = self.biome_names.get(entry as usize).copied().filter(|n| !n.is_empty()) {
            return name;
        }
        self.ids.map_or(PLAINS, |ids| ids.biome(entry))
    }
}

/// The decompressed payload of chunk `index` (`z * 32 + x`), if the region has it.
pub fn payload(region: &[u8], index: usize) -> Option<Vec<u8>> {
    if !is_pump(region) || index >= 1024 {
        return None;
    }
    let entry = SECTOR + index * 8;
    let offset = u32::from_be_bytes(region[entry..entry + 4].try_into().ok()?) as usize * SECTOR;
    let len = u32::from_be_bytes(region[entry + 4..entry + 8].try_into().ok()?) as usize;
    if offset < HEADER || len <= 12 || offset.checked_add(len)? > region.len() {
        return None;
    }
    let frame = &region[offset..offset + len];
    let size = u32::from_be_bytes(frame[..4].try_into().ok()?) as usize;
    if size > MAX_CHUNK {
        return None;
    }
    let out = zstd::bulk::decompress(&frame[12..], size).ok()?;
    (out.len() == size).then_some(out)
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if self.0.len() < n {
            return None;
        }
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Some(head)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
    fn u16(&mut self) -> Option<u16> {
        self.take(2).map(|b| u16::from_be_bytes([b[0], b[1]]))
    }
    fn i32(&mut self) -> Option<i32> {
        self.take(4).map(|b| i32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn str(&mut self) -> Option<&'a str> {
        let len = self.u16()? as usize;
        std::str::from_utf8(self.take(len)?).ok()
    }
}

/// Reads the block and biome data of a payload (everything after the sections is left alone).
pub fn parse(payload: &[u8]) -> Option<Chunk<'_>> {
    let mut r = Reader(payload);
    if r.take(4)? != b"PCHK" {
        return None;
    }
    let version = r.u8()?;
    if !(1..=4).contains(&version) {
        return None;
    }
    let named = version >= 4;
    let data_version = r.i32()?;
    r.take(8)?; // x, z
    let min_y = r.i32()?;
    let status = r.u8()?;
    let flags = r.u8()?;
    r.take(8)?; // inhabited time

    if named {
        for _ in 0..r.u8()? {
            r.u8()?;
            let longs = r.u16()? as usize;
            r.take(longs * 8)?;
        }
    } else {
        for bit in 1..=3 {
            if flags & (1 << bit) != 0 {
                r.take(37 * 8)?;
            }
        }
    }

    let (mut names, mut biome_names, mut ids) = (None, Vec::new(), None);
    if named {
        let mut table = Vec::new();
        for _ in 0..r.u16()? {
            table.push(r.str()?);
            for _ in 0..r.u8()? {
                r.str()?;
                r.str()?;
            }
        }
        names = Some(table);
        for _ in 0..r.u16()? {
            biome_names.push(r.str()?);
        }
        // the blocks and fluids of scheduled ticks
        for _ in 0..2 {
            for _ in 0..r.u16()? {
                r.str()?;
            }
        }
    } else {
        ids = Some(ids_for(data_version)?);
        if version == 3 {
            // biomes of plugins, by the number this chunk uses for them
            biome_names = vec![""; 256];
            for _ in 0..r.u16()? {
                let id = r.u8()? as usize;
                biome_names[id] = r.str()?;
            }
        }
    }

    let count = r.u16()? as usize;
    if count > 256 {
        return None;
    }
    let mut sections = Vec::with_capacity(count);
    for i in 0..count {
        let blocks = match r.u8()? {
            0 => Blocks::Single(r.u16()?),
            1 => {
                let len = r.u16()? as usize;
                if !(1..=256).contains(&len) {
                    return None;
                }
                let mut palette = Vec::with_capacity(len);
                for _ in 0..len {
                    palette.push(r.u16()?);
                    if !named {
                        r.u16()?; // how many blocks use the entry
                    }
                }
                Blocks::Indexed { palette, indices: r.take(VOLUME)? }
            }
            2 => Blocks::Dense(r.take(VOLUME * 2)?),
            _ => return None,
        };
        let biomes = match (r.u8()?, named) {
            (0, true) => vec![r.u16()?],
            (0, false) => vec![r.u8()? as u16],
            (1, true) => {
                let len = r.u8()? as usize;
                let mut palette = Vec::with_capacity(len);
                for _ in 0..len {
                    palette.push(r.u16()?);
                }
                r.take(BIOMES)?.iter().map(|i| palette.get(*i as usize).copied().unwrap_or(0)).collect()
            }
            (1, false) => {
                let len = r.u8()? as usize;
                r.take(len * 3)?;
                // the cells hold the biome numbers themselves
                r.take(BIOMES)?.iter().map(|b| *b as u16).collect()
            }
            _ => return None,
        };
        let light = r.u8()?;
        for (full, uniform) in [(1u8, 4u8), (2, 8)] {
            if light & full != 0 {
                r.take(2048)?;
            } else if light & uniform != 0 {
                r.u8()?;
            }
        }
        sections.push(Section { y: (min_y >> 4) + i as i32, blocks, biomes });
    }
    Some(Chunk { full: status == STATUS_FULL, names, biome_names, ids, sections })
}

/// `r.-1.2.pump` → (-1, 2)
pub fn parse_region_name(name: &str) -> Option<(i32, i32)> {
    let rest = name.strip_prefix("r.")?.strip_suffix(".pump")?;
    let (x, z) = rest.split_once('.')?;
    Some((x.parse().ok()?, z.parse().ok()?))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn id_tables() {
        let ids = ids_for(5141).unwrap();
        assert_eq!(ids.block(0), "minecraft:air");
        assert_eq!(ids.block(1), "minecraft:stone");
        // grass_block has two states (snowy or not)
        assert_eq!(ids.block(8), "minecraft:grass_block");
        assert_eq!(ids.block(9), "minecraft:grass_block");
        assert_eq!(ids.block(10), "minecraft:dirt");
        assert_eq!(ids.block(u16::MAX), ids.blocks.last().unwrap().as_str());
        assert_eq!(ids.biome(0), "minecraft:badlands");
        assert_eq!(ids_for(5023).unwrap().block(1), "minecraft:stone");
        assert_eq!(ids.biome(8), "minecraft:dappled_forest");
        assert!(ids_for(4000).is_none());
    }

    fn string(out: &mut Vec<u8>, s: &str) {
        out.extend_from_slice(&(s.len() as u16).to_be_bytes());
        out.extend_from_slice(s.as_bytes());
    }

    /// A region with one chunk at 0,0: stone below y 64, water up to 66 over the eastern half and
    /// grass on the western one. `named`: `PCHK` 4, else 2 with the ids of 26.4.
    pub(crate) fn sample_region(named: bool) -> Vec<u8> {
        let mut p = Vec::new();
        p.extend_from_slice(b"PCHK");
        p.push(if named { 4 } else { 2 });
        p.extend_from_slice(&5136i32.to_be_bytes());
        p.extend_from_slice(&[0; 8]);
        p.extend_from_slice(&(-64i32).to_be_bytes());
        p.push(STATUS_FULL);
        p.push(if named { 1 } else { 1 | 2 });
        p.extend_from_slice(&[0; 8]);
        let ids = ids_for(5136).unwrap();
        let state = |name: &str| ids.starts[ids.blocks.iter().position(|b| b == name).unwrap()] as u16;
        // table index (named) or state id of: air, stone, water, grass_block
        let entries: [u16; 4] = if named {
            [0, 1, 2, 3]
        } else {
            [0, state("minecraft:stone"), state("minecraft:water"), state("minecraft:grass_block")]
        };
        if named {
            p.push(1); // one heightmap
            p.push(0);
            p.extend_from_slice(&2u16.to_be_bytes());
            p.extend_from_slice(&[0; 16]);
            p.extend_from_slice(&4u16.to_be_bytes());
            for (name, props) in [("minecraft:air", 0u8), ("minecraft:stone", 0), ("minecraft:water", 1), ("minecraft:grass_block", 1)] {
                string(&mut p, name);
                p.push(props);
                if props == 1 {
                    string(&mut p, "level");
                    string(&mut p, "0");
                }
            }
            p.extend_from_slice(&2u16.to_be_bytes());
            string(&mut p, "minecraft:plains");
            string(&mut p, "minecraft:swamp");
            p.extend_from_slice(&[0; 4]); // no tick tables
        } else {
            p.extend_from_slice(&[0; 37 * 8]);
        }
        p.extend_from_slice(&9u16.to_be_bytes());
        for section in 0..9 {
            match section {
                // y -64..63: stone
                0..=7 => {
                    p.push(0);
                    p.extend_from_slice(&entries[1].to_be_bytes());
                }
                // y 64..79
                _ => {
                    p.push(1);
                    p.extend_from_slice(&4u16.to_be_bytes());
                    for e in entries {
                        p.extend_from_slice(&e.to_be_bytes());
                        if !named {
                            p.extend_from_slice(&[0, 0]);
                        }
                    }
                    for y in 0..16 {
                        for _z in 0..16 {
                            for x in 0..16 {
                                p.push(match (y, x < 8) {
                                    (0, true) => 3,
                                    (0..=2, false) => 2,
                                    _ => 0,
                                });
                            }
                        }
                    }
                }
            }
            // biomes: swamp everywhere
            p.push(0);
            if named {
                p.extend_from_slice(&1u16.to_be_bytes());
            } else {
                p.push(ids.biomes.iter().position(|b| b == "minecraft:swamp").unwrap() as u8);
            }
            // light: a full block light layer, uniform sky light
            p.push(1 | 8);
            p.extend_from_slice(&[0; 2048]);
            p.push(15);
        }
        p.extend_from_slice(&[0; 12]); // no ticks, no block entities

        let frame = zstd::bulk::compress(&p, 1).unwrap();
        let mut region = vec![0u8; HEADER];
        region[..8].copy_from_slice(SIGNATURE);
        region[SECTOR..SECTOR + 4].copy_from_slice(&33u32.to_be_bytes());
        region[SECTOR + 4..SECTOR + 8].copy_from_slice(&((frame.len() + 12) as u32).to_be_bytes());
        region.extend_from_slice(&(p.len() as u32).to_be_bytes());
        region.extend_from_slice(&[0; 8]);
        region.extend_from_slice(&frame);
        region
    }

    #[test]
    fn reads_both_payload_kinds() {
        for named in [true, false] {
            let region = sample_region(named);
            assert!(is_pump(&region));
            assert!(payload(&region, 1).is_none());
            let raw = payload(&region, 0).unwrap();
            let chunk = parse(&raw).unwrap();
            assert!(chunk.full);
            assert_eq!(chunk.sections.len(), 9);
            assert_eq!(chunk.sections[0].y, -4);
            assert_eq!(chunk.sections[8].y, 4);
            let Blocks::Single(stone) = chunk.sections[0].blocks else { panic!("one block") };
            assert_eq!(chunk.block(stone), "minecraft:stone");
            let Blocks::Indexed { palette, indices } = &chunk.sections[8].blocks else { panic!("a palette") };
            assert_eq!(chunk.block(palette[indices[0] as usize]), "minecraft:grass_block");
            assert_eq!(chunk.block(palette[indices[15] as usize]), "minecraft:water");
            assert_eq!(chunk.block(palette[indices[3 << 8] as usize]), "minecraft:air");
            assert_eq!(chunk.biome(chunk.sections[8].biomes[0]), "minecraft:swamp");
        }
        assert_eq!(parse_region_name("r.-1.2.pump"), Some((-1, 2)));
        assert_eq!(parse_region_name("r.-1.2.mca"), None);
    }
}
