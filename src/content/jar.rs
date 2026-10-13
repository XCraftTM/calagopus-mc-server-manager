//! What a plugin, mod or datapack file says about itself: `plugin.yml`, `paper-plugin.yml`,
//! `velocity-plugin.json`, `bungee.yml`, `fabric.mod.json`, `quilt.mod.json`, `META-INF/mods.toml`,
//! `META-INF/neoforge.mods.toml` and `pack.mcmeta`.

use serde::{Deserialize, Serialize};
use std::io::Read;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, utoipa::ToSchema)]
pub struct Meta {
    /// The id other content refers to it by (plugin name, mod id).
    pub id: Option<String>,
    pub name: Option<String>,
    pub version: Option<String>,
    pub description: Option<String>,
    pub authors: Vec<String>,
    /// What the file is built for: `paper`, `bukkit`, `velocity`, `bungeecord`, `fabric`, `quilt`,
    /// `forge`, `neoforge` or `datapack`.
    pub platform: Option<String>,
    /// `folia-supported: true` in plugin.yml
    pub folia: bool,
    /// Hard dependencies by id.
    pub depends: Vec<String>,
}

fn entry(zip: &mut zip::ZipArchive<std::io::Cursor<&[u8]>>, name: &str, max: u64) -> Option<String> {
    let f = zip.by_name(name).ok()?;
    if f.size() > max {
        return None;
    }
    let mut s = String::new();
    f.take(max).read_to_string(&mut s).ok()?;
    Some(s)
}

fn yaml_str(v: &serde_norway::Value, key: &str) -> Option<String> {
    match v.get(key)? {
        serde_norway::Value::String(s) => Some(s.clone()),
        serde_norway::Value::Number(n) => Some(n.to_string()),
        serde_norway::Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn yaml_list(v: &serde_norway::Value, key: &str) -> Vec<String> {
    match v.get(key) {
        Some(serde_norway::Value::Sequence(items)) => items.iter().filter_map(|i| i.as_str().map(str::to_string)).collect(),
        Some(serde_norway::Value::String(s)) => vec![s.clone()],
        _ => Vec::new(),
    }
}

fn bukkit_yaml(text: &str, platform: &str) -> Option<Meta> {
    let v: serde_norway::Value = serde_norway::from_str(text).ok()?;
    let mut authors = yaml_list(&v, "authors");
    if let Some(a) = yaml_str(&v, "author") {
        authors.insert(0, a);
    }
    // paper-plugin.yml: dependencies.server.<name>.required
    let mut depends = yaml_list(&v, "depend");
    if let Some(serde_norway::Value::Mapping(server)) = v.get("dependencies").and_then(|d| d.get("server")) {
        for (k, dep) in server {
            let required = dep.get("required").and_then(|r| r.as_bool()).unwrap_or(true);
            if required && let Some(k) = k.as_str() {
                depends.push(k.to_string());
            }
        }
    }
    let name = yaml_str(&v, "name");
    Some(Meta {
        id: name.clone(),
        name,
        version: yaml_str(&v, "version"),
        description: yaml_str(&v, "description"),
        authors,
        platform: Some(platform.into()),
        folia: v.get("folia-supported").and_then(|f| f.as_bool()).unwrap_or(false),
        depends,
    })
}

fn json_str(v: &serde_json::Value, key: &str) -> Option<String> {
    v.get(key).and_then(|s| s.as_str()).map(str::to_string)
}

fn json_people(v: &serde_json::Value, key: &str) -> Vec<String> {
    v.get(key)
        .and_then(|a| a.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|p| p.as_str().map(str::to_string).or_else(|| json_str(p, "name")))
                .collect()
        })
        .unwrap_or_default()
}

fn velocity_json(text: &str) -> Option<Meta> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    Some(Meta {
        id: json_str(&v, "id"),
        name: json_str(&v, "name").or_else(|| json_str(&v, "id")),
        version: json_str(&v, "version"),
        description: json_str(&v, "description"),
        authors: json_people(&v, "authors"),
        platform: Some("velocity".into()),
        folia: false,
        depends: v
            .get("dependencies")
            .and_then(|d| d.as_array())
            .map(|d| {
                d.iter()
                    .filter(|x| !x.get("optional").and_then(|o| o.as_bool()).unwrap_or(false))
                    .filter_map(|x| json_str(x, "id"))
                    .collect()
            })
            .unwrap_or_default(),
    })
}

fn fabric_json(text: &str, platform: &str) -> Option<Meta> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    // quilt.mod.json nests everything under quilt_loader
    let (root, meta) = match v.get("quilt_loader") {
        Some(q) => (q, q.get("metadata").unwrap_or(q)),
        None => (&v, &v),
    };
    let depends = match root.get("depends") {
        Some(serde_json::Value::Object(m)) => m.keys().filter(|k| !matches!(k.as_str(), "minecraft" | "java" | "fabricloader")).cloned().collect(),
        Some(serde_json::Value::Array(a)) => a.iter().filter_map(|d| d.as_str().map(str::to_string).or_else(|| json_str(d, "id"))).collect(),
        _ => Vec::new(),
    };
    let authors = match meta.get("contributors") {
        Some(serde_json::Value::Object(m)) => m.keys().cloned().collect(),
        _ => json_people(meta, "authors"),
    };
    Some(Meta {
        id: json_str(root, "id"),
        name: json_str(meta, "name").or_else(|| json_str(root, "id")),
        version: json_str(root, "version"),
        description: json_str(meta, "description"),
        authors,
        platform: Some(platform.into()),
        folia: false,
        depends,
    })
}

fn forge_toml(text: &str, platform: &str, manifest: Option<&str>) -> Option<Meta> {
    let v: toml::Table = toml::from_str(text).ok()?;
    let m = v.get("mods")?.as_array()?.first()?.as_table()?;
    let s = |k: &str| m.get(k).and_then(|x| x.as_str()).map(|x| x.trim().to_string());
    let id = s("modId");
    let mut version = s("version");
    if version.as_deref().is_some_and(|v| v.contains("${")) {
        // ${file.jarVersion}: the jar's manifest has it
        version = manifest
            .and_then(|mf| mf.lines().find_map(|l| l.strip_prefix("Implementation-Version:").map(|v| v.trim().to_string())))
            .or(version);
    }
    let depends = id
        .as_deref()
        .and_then(|id| v.get("dependencies")?.get(id)?.as_array().cloned())
        .map(|deps| {
            deps.iter()
                .filter_map(|d| d.as_table())
                .filter(|d| {
                    d.get("mandatory").and_then(|m| m.as_bool()).unwrap_or(false)
                        || d.get("type").and_then(|t| t.as_str()) == Some("required")
                })
                .filter_map(|d| d.get("modId").and_then(|x| x.as_str()).map(str::to_string))
                .filter(|d| !matches!(d.as_str(), "minecraft" | "forge" | "neoforge"))
                .collect()
        })
        .unwrap_or_default();
    Some(Meta {
        name: s("displayName").or_else(|| id.clone()),
        id,
        version,
        description: s("description"),
        authors: s("authors").map(|a| vec![a]).unwrap_or_default(),
        platform: Some(platform.into()),
        folia: false,
        depends,
    })
}

/// Plain text of a pack description (a string or a text component).
fn component_text(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Array(a) => a.iter().map(component_text).collect(),
        serde_json::Value::Object(o) => {
            let mut s = o.get("text").and_then(|t| t.as_str()).unwrap_or_default().to_string();
            if let Some(extra) = o.get("extra") {
                s.push_str(&component_text(extra));
            }
            s
        }
        _ => String::new(),
    }
}

/// Removes `§x` formatting codes.
fn strip_codes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            chars.next();
        } else {
            out.push(c);
        }
    }
    out
}

pub fn pack_mcmeta(text: &str) -> Option<Meta> {
    let v: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let description = v.get("pack").and_then(|p| p.get("description")).map(component_text);
    Some(Meta {
        description: description.map(|d| strip_codes(&d)),
        platform: Some("datapack".into()),
        ..Default::default()
    })
}

/// Reads the descriptor of a jar or datapack zip. Unknown files give an empty [`Meta`].
pub fn read(bytes: &[u8]) -> Meta {
    let Ok(mut zip) = zip::ZipArchive::new(std::io::Cursor::new(bytes)) else { return Meta::default() };
    const MAX: u64 = 1024 * 1024;
    if let Some(m) = entry(&mut zip, "paper-plugin.yml", MAX).and_then(|t| bukkit_yaml(&t, "paper")) {
        return m;
    }
    if let Some(m) = entry(&mut zip, "plugin.yml", MAX).and_then(|t| bukkit_yaml(&t, "bukkit")) {
        return m;
    }
    if let Some(m) = entry(&mut zip, "velocity-plugin.json", MAX).and_then(|t| velocity_json(&t)) {
        return m;
    }
    if let Some(m) = entry(&mut zip, "bungee.yml", MAX).and_then(|t| bukkit_yaml(&t, "bungeecord")) {
        return m;
    }
    if let Some(m) = entry(&mut zip, "quilt.mod.json", MAX).and_then(|t| fabric_json(&t, "quilt")) {
        return m;
    }
    if let Some(m) = entry(&mut zip, "fabric.mod.json", MAX).and_then(|t| fabric_json(&t, "fabric")) {
        return m;
    }
    let manifest = entry(&mut zip, "META-INF/MANIFEST.MF", MAX);
    if let Some(m) = entry(&mut zip, "META-INF/neoforge.mods.toml", MAX).and_then(|t| forge_toml(&t, "neoforge", manifest.as_deref())) {
        return m;
    }
    if let Some(m) = entry(&mut zip, "META-INF/mods.toml", MAX).and_then(|t| forge_toml(&t, "forge", manifest.as_deref())) {
        return m;
    }
    if let Some(m) = entry(&mut zip, "pack.mcmeta", MAX).and_then(|t| pack_mcmeta(&t)) {
        return m;
    }
    Meta::default()
}

/// CurseForge's file fingerprint: MurmurHash2 (seed 1) over the file without whitespace bytes.
pub fn curseforge_fingerprint(bytes: &[u8]) -> u32 {
    let data: Vec<u8> = bytes.iter().copied().filter(|b| !matches!(b, 9 | 10 | 13 | 32)).collect();
    const M: u32 = 0x5bd1_e995;
    let len = data.len() as u32;
    let mut h: u32 = 1 ^ len;
    let (chunks, rest) = data.as_chunks::<4>();
    for c in chunks {
        let mut k = u32::from_le_bytes(*c);
        k = k.wrapping_mul(M);
        k ^= k >> 24;
        k = k.wrapping_mul(M);
        h = h.wrapping_mul(M);
        h ^= k;
    }
    if rest.len() >= 3 {
        h ^= (rest[2] as u32) << 16;
    }
    if rest.len() >= 2 {
        h ^= (rest[1] as u32) << 8;
    }
    if !rest.is_empty() {
        h ^= rest[0] as u32;
        h = h.wrapping_mul(M);
    }
    h ^= h >> 13;
    h = h.wrapping_mul(M);
    h ^= h >> 15;
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jar(files: &[(&str, &str)]) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        {
            let mut w = zip::ZipWriter::new(&mut out);
            for (name, content) in files {
                w.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
                std::io::Write::write_all(&mut w, content.as_bytes()).unwrap();
            }
            w.finish().unwrap();
        }
        out.into_inner()
    }

    #[test]
    fn plugin_yml() {
        let m = read(&jar(&[(
            "plugin.yml",
            "name: CommandAPI\nversion: 12.1.0\nmain: x.Y\nauthors: [JorelAli]\nfolia-supported: true\ndepend: [Vault]\n",
        )]));
        assert_eq!(m.name.as_deref(), Some("CommandAPI"));
        assert_eq!(m.version.as_deref(), Some("12.1.0"));
        assert_eq!(m.platform.as_deref(), Some("bukkit"));
        assert!(m.folia);
        assert_eq!(m.depends, vec!["Vault"]);
        assert_eq!(m.authors, vec!["JorelAli"]);
    }

    #[test]
    fn mods_toml_with_manifest_version() {
        let m = read(&jar(&[
            ("META-INF/MANIFEST.MF", "Manifest-Version: 1.0\nImplementation-Version: 2.3.4\n"),
            (
                "META-INF/neoforge.mods.toml",
                "modLoader=\"javafml\"\n[[mods]]\nmodId=\"jei\"\nversion=\"${file.jarVersion}\"\ndisplayName=\"Just Enough Items\"\n[[dependencies.jei]]\nmodId=\"neoforge\"\ntype=\"required\"\n[[dependencies.jei]]\nmodId=\"foo\"\ntype=\"required\"\n",
            ),
        ]));
        assert_eq!(m.id.as_deref(), Some("jei"));
        assert_eq!(m.version.as_deref(), Some("2.3.4"));
        assert_eq!(m.platform.as_deref(), Some("neoforge"));
        assert_eq!(m.depends, vec!["foo"]);
    }

    #[test]
    fn fabric_and_pack() {
        let m = read(&jar(&[("fabric.mod.json", r#"{"id":"sodium","version":"0.6","name":"Sodium","depends":{"fabricloader":">=0.15","fabric-api":"*"}}"#)]));
        assert_eq!(m.name.as_deref(), Some("Sodium"));
        assert_eq!(m.depends, vec!["fabric-api"]);
        let p = read(&jar(&[("pack.mcmeta", r#"{"pack":{"pack_format":48,"description":{"text":"§aHello","extra":[" world"]}}}"#)]));
        assert_eq!(p.platform.as_deref(), Some("datapack"));
        assert_eq!(p.description.as_deref(), Some("Hello world"));
    }

    #[test]
    fn curseforge_murmur() {
        assert_eq!(curseforge_fingerprint(b""), 1_540_447_798);
        assert_eq!(curseforge_fingerprint(b"abc"), 1_621_425_345);
        assert_eq!(curseforge_fingerprint(b"a b\tc\n"), curseforge_fingerprint(b"abc"));
    }
}
