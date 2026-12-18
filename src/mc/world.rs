//! World folder layouts.
//!
//! * **Legacy** (up to 1.21.11): `<level>/playerdata`, `<level>/stats`, `<level>/advancements`,
//!   dimensions in `<level>/region`, `<level>/DIM-1`, `<level>/DIM1` (vanilla) or in separate
//!   `<level>_nether/DIM-1` / `<level>_the_end/DIM1` worlds (Bukkit and forks), datapack dimensions in
//!   `<level>/dimensions/<ns>/<path>`.
//! * **Modern** (26.1+): `<level>/players/{data,stats,advancements}` and every dimension, including
//!   the vanilla ones, in `<level>/dimensions/<ns>/<path>`.
//!
//! The layout is detected from what is on disk, not from the version, so upgraded worlds and odd
//! forks work too.

use crate::mc::fs::{self, ServerFs};
use indexmap::IndexMap;
use serde::Serialize;

#[derive(Serialize, Clone, Debug, PartialEq, Eq, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LayoutKind {
    Legacy,
    Modern,
}

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct Dimension {
    /// `minecraft:overworld`, `minecraft:the_nether`, ... or `bukkit:<folder>` for extra Bukkit worlds.
    pub id: String,
    /// The folder holding `region/`, `entities/` and `poi/`.
    pub path: String,
    /// Bukkit world folder (for matching `WorldUUIDMost/Least` of players).
    pub world_folder: String,
}

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct WorldLayout {
    pub kind: LayoutKind,
    pub level_name: String,
    pub player_data: String,
    pub stats: String,
    pub advancements: String,
    pub dimensions: Vec<Dimension>,
    /// Bukkit world UUID (most, least) → world folder
    #[serde(skip)]
    pub world_uuids: Vec<((i64, i64), String)>,
}

pub fn parse_properties(text: &str) -> IndexMap<String, String> {
    let mut out = IndexMap::new();
    for line in text.lines() {
        let line = line.trim_start();
        if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
            continue;
        }
        let (k, v) = match line.find(['=', ':']) {
            Some(i) => (&line[..i], &line[i + 1..]),
            None => (line, ""),
        };
        out.insert(k.trim().to_string(), unescape_property(v.trim_start()));
    }
    out
}

fn unescape_property(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut chars = v.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('u') => {
                    let hex: String = chars.by_ref().take(4).collect();
                    if let Some(ch) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                        out.push(ch);
                    }
                }
                Some(other) => out.push(other),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Decodes a Java `.properties` file: UTF-8 when valid, otherwise ISO-8859-1 (Java's own
/// `Properties.load` encoding), never replacing characters with U+FFFD.
pub fn decode_properties(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    }
}

pub async fn read_properties_strict(fs: &dyn ServerFs) -> anyhow::Result<IndexMap<String, String>> {
    // Pumpkin's `pumpkin.toml` reads as the same keys
    Ok(crate::pumpkin::Settings::load(fs).await?.map())
}

pub async fn read_properties(fs: &dyn ServerFs) -> IndexMap<String, String> {
    read_properties_strict(fs).await.unwrap_or_default()
}

async fn read_uid(fs: &dyn ServerFs, folder: &str) -> Option<(i64, i64)> {
    let bytes = fs.read(&fs::join(&[folder, "uid.dat"]), 64).await.ok()??;
    if bytes.len() < 16 {
        return None;
    }
    Some((
        i64::from_be_bytes(bytes[0..8].try_into().ok()?),
        i64::from_be_bytes(bytes[8..16].try_into().ok()?),
    ))
}

async fn has_region(fs: &dyn ServerFs, path: &str) -> bool {
    fs::exists_dir(fs, &fs::join(&[path, "region"])).await
}

/// A dimension folder, also a fresh one: worlds only write `region/` when chunks are first saved,
/// but `data/` (game rules, world generation settings) exists from the start.
async fn is_dimension(fs: &dyn ServerFs, path: &str) -> bool {
    has_region(fs, path).await || fs::exists_dir(fs, &fs::join(&[path, "data"])).await
}

pub async fn detect(fs: &dyn ServerFs) -> anyhow::Result<WorldLayout> {
    let props = read_properties(fs).await;
    let level = props
        .get("level-name")
        .filter(|l| !l.is_empty() && !l.contains("..") && !l.starts_with('/'))
        .cloned()
        .unwrap_or_else(|| "world".into());

    let level_entries = fs.list(&level).await?.unwrap_or_default();
    let has = |name: &str| level_entries.iter().any(|e| e.directory && e.name == name);
    // a world nobody joined yet has no `players/`: then the dimensions folder tells
    let modern = !has("playerdata")
        && (has("players") || (!has("region") && fs::exists_dir(fs, &fs::join(&[&level, "dimensions/minecraft/overworld"])).await));

    let (player_data, stats, advancements) = if modern {
        (
            fs::join(&[&level, "players/data"]),
            fs::join(&[&level, "players/stats"]),
            fs::join(&[&level, "players/advancements"]),
        )
    } else {
        (
            fs::join(&[&level, "playerdata"]),
            fs::join(&[&level, "stats"]),
            fs::join(&[&level, "advancements"]),
        )
    };

    let mut dimensions: Vec<Dimension> = Vec::new();
    let mut push = |id: String, path: String, world_folder: &str| {
        if !dimensions.iter().any(|d| d.id == id) {
            dimensions.push(Dimension { id, path, world_folder: world_folder.to_string() });
        }
    };

    // vanilla dimensions, legacy style
    if !modern {
        if has_region(fs, &level).await || level_entries.iter().any(|e| !e.directory && e.name == "level.dat") {
            push("minecraft:overworld".into(), level.clone(), &level);
        }
        for (id, sub, bukkit) in [
            ("minecraft:the_nether", "DIM-1", format!("{level}_nether")),
            ("minecraft:the_end", "DIM1", format!("{level}_the_end")),
        ] {
            let inside = fs::join(&[&level, sub]);
            let separate = fs::join(&[&bukkit, sub]);
            if has_region(fs, &inside).await {
                push(id.into(), inside, &level);
            } else if has_region(fs, &separate).await {
                push(id.into(), separate, &bukkit);
            }
        }
    }

    // `dimensions/<ns>/<path...>` (all dimensions on modern worlds, datapack dimensions on legacy)
    let dims_root = fs::join(&[&level, "dimensions"]);
    if let Some(namespaces) = fs.list(&dims_root).await? {
        for ns in namespaces.iter().filter(|e| e.directory) {
            let ns_path = fs::join(&[&dims_root, &ns.name]);
            // dimension ids may contain slashes; walk up to three levels deep
            let mut stack = vec![(ns_path.clone(), String::new(), 0)];
            while let Some((dir, rel, depth)) = stack.pop() {
                if depth > 0 && is_dimension(fs, &dir).await {
                    push(format!("{}:{rel}", ns.name), dir.clone(), &level);
                    continue;
                }
                if depth >= 3 {
                    continue;
                }
                if let Some(children) = fs.list(&dir).await? {
                    for c in children.iter().filter(|e| e.directory) {
                        let child_rel = if rel.is_empty() { c.name.clone() } else { format!("{rel}/{}", c.name) };
                        stack.push((fs::join(&[&dir, &c.name]), child_rel, depth + 1));
                    }
                }
            }
        }
    }

    // extra Bukkit worlds: top-level folders with a level.dat (Multiverse & co.)
    let mut world_uuids = Vec::new();
    if let Some(root) = fs.list("").await? {
        for e in root.iter().filter(|e| e.directory) {
            let name = &e.name;
            if name.starts_with('.') || matches!(name.as_str(), "plugins" | "logs" | "cache" | "libraries" | "versions" | "config" | "mods" | "crash-reports") {
                continue;
            }
            let Some(entries) = fs.list(name).await? else { continue };
            if !entries.iter().any(|f| !f.directory && f.name == "level.dat") {
                continue;
            }
            if let Some(uid) = read_uid(fs, name).await {
                world_uuids.push((uid, name.clone()));
            }
            let is_main = *name == level || *name == format!("{level}_nether") || *name == format!("{level}_the_end");
            if !is_main {
                for sub in ["", "DIM-1", "DIM1"] {
                    let p = fs::join(&[name, sub]);
                    if has_region(fs, &p).await {
                        push(format!("bukkit:{name}"), p, name);
                        break;
                    }
                }
            }
        }
    }

    dimensions.sort_by_key(|d| match d.id.as_str() {
        "minecraft:overworld" => 0,
        "minecraft:the_nether" => 1,
        "minecraft:the_end" => 2,
        _ => 3,
    });

    Ok(WorldLayout {
        kind: if modern { LayoutKind::Modern } else { LayoutKind::Legacy },
        level_name: level,
        player_data,
        stats,
        advancements,
        dimensions,
        world_uuids,
    })
}

impl WorldLayout {
    /// Resolves the dimension a player is in from their `Dimension` and Bukkit world UUID.
    pub fn player_dimension(&self, dimension: &str, world_uuid: Option<(i64, i64)>) -> String {
        if let Some(uid) = world_uuid
            && let Some((_, folder)) = self.world_uuids.iter().find(|(u, _)| *u == uid)
            && let Some(d) = self.dimensions.iter().find(|d| d.id.starts_with("bukkit:") && &d.world_folder == folder)
        {
            return d.id.clone();
        }
        dimension.to_string()
    }

    /// Maps a dimension id reported live (Bukkit world keys such as `minecraft:creative`) onto the id
    /// used for the files (`bukkit:creative` for worlds in their own folder), and back.
    pub fn canonical_dimension(&self, id: &str) -> String {
        if self.dimension(id).is_some() {
            return id.to_string();
        }
        let name = id.split_once(':').map(|(_, n)| n).unwrap_or(id);
        self.dimensions
            .iter()
            .find(|d| d.id.split_once(':').map(|(_, n)| n) == Some(name))
            .map(|d| d.id.clone())
            .unwrap_or_else(|| id.to_string())
    }

    pub fn dimension(&self, id: &str) -> Option<&Dimension> {
        self.dimensions.iter().find(|d| d.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn properties() {
        let p = parse_properties("# c\nlevel-name=my\\ world\nmotd=A\\u00e9B\nempty=\nresource-pack=https\\://x/y.zip\n");
        assert_eq!(p["level-name"], "my world");
        assert_eq!(p["motd"], "AéB");
        assert_eq!(p["empty"], "");
        assert_eq!(p["resource-pack"], "https://x/y.zip");
    }

    async fn mk(dirs: &[&str], files: &[&str]) -> (tempfile::TempDir, fs::LocalFs) {
        let tmp = tempfile::tempdir().unwrap();
        for d in dirs {
            std::fs::create_dir_all(tmp.path().join(d)).unwrap();
        }
        for f in files {
            std::fs::write(tmp.path().join(f), b"x").unwrap();
        }
        let local = fs::LocalFs(tmp.path().to_path_buf());
        (tmp, local)
    }

    #[tokio::test]
    async fn legacy_bukkit_layout() {
        let (_t, f) = mk(
            &["world/region", "world/playerdata", "world_nether/DIM-1/region", "world_the_end/DIM1/region", "creative/region"],
            &["world/level.dat", "world_nether/level.dat", "creative/level.dat"],
        )
        .await;
        let l = detect(&f).await.unwrap();
        assert_eq!(l.kind, LayoutKind::Legacy);
        assert_eq!(l.player_data, "world/playerdata");
        let ids: Vec<_> = l.dimensions.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(ids, vec!["minecraft:overworld", "minecraft:the_nether", "minecraft:the_end", "bukkit:creative"]);
        assert_eq!(l.dimension("minecraft:the_nether").unwrap().path, "world_nether/DIM-1");
    }

    #[tokio::test]
    async fn legacy_vanilla_layout() {
        let (_t, f) = mk(&["world/region", "world/DIM-1/region", "world/DIM1/region", "world/playerdata", "world/dimensions/my/moon/region"], &[]).await;
        let l = detect(&f).await.unwrap();
        assert_eq!(l.dimension("minecraft:the_end").unwrap().path, "world/DIM1");
        assert_eq!(l.dimension("my:moon").unwrap().path, "world/dimensions/my/moon");
    }

    #[tokio::test]
    async fn canonical_dimensions() {
        let (_t, f) = mk(&["world/region", "world/playerdata", "creative/region", "world/dimensions/minecraft/challengeworld/region"], &["creative/level.dat"]).await;
        let l = detect(&f).await.unwrap();
        assert_eq!(l.canonical_dimension("minecraft:creative"), "bukkit:creative");
        assert_eq!(l.canonical_dimension("minecraft:challengeworld"), "minecraft:challengeworld");
        assert_eq!(l.canonical_dimension("bukkit:challengeworld"), "minecraft:challengeworld");
        assert_eq!(l.canonical_dimension("minecraft:overworld"), "minecraft:overworld");
        assert_eq!(l.canonical_dimension("other:unknown"), "other:unknown");
    }

    #[tokio::test]
    async fn fresh_modern_layout() {
        // before the first player joins (and on a new Pumpkin world) there is no `players/` yet
        let (_t, f) = mk(&["world/data/minecraft", "world/dimensions/minecraft/overworld/data", "world/dimensions/minecraft/the_nether/data"], &["world/level.dat"]).await;
        let l = detect(&f).await.unwrap();
        assert_eq!(l.kind, LayoutKind::Modern);
        assert_eq!(l.player_data, "world/players/data");
        assert_eq!(l.dimension("minecraft:overworld").unwrap().path, "world/dimensions/minecraft/overworld");
        assert_eq!(l.dimensions.len(), 2);
    }

    #[tokio::test]
    async fn modern_layout() {
        let (_t, f) = mk(
            &[
                "world/players/data",
                "world/dimensions/minecraft/overworld/region",
                "world/dimensions/minecraft/the_nether/region",
                "world/dimensions/minecraft/the_end/region",
            ],
            &["world/level.dat"],
        )
        .await;
        let l = detect(&f).await.unwrap();
        assert_eq!(l.kind, LayoutKind::Modern);
        assert_eq!(l.player_data, "world/players/data");
        assert_eq!(l.stats, "world/players/stats");
        assert_eq!(l.dimension("minecraft:overworld").unwrap().path, "world/dimensions/minecraft/overworld");
        assert_eq!(l.dimensions.len(), 3);
    }
}
