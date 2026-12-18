//! Pumpkin (the Minecraft server written in Rust).
//!
//! It keeps the vanilla file formats but not the vanilla places: its settings are in `pumpkin.toml`
//! (there is no `server.properties`), the player lists in `data/`, and its own chunk format
//! (`.pump`, see [`crate::mc::pump`]) is the default. The world folder is laid out like a 26.1+
//! vanilla world.
//!
//! [`Settings`] shows `pumpkin.toml` under the `server.properties` names the rest of the extension
//! works with, so quick settings, the resource pack and the world tools need no second code path.

use crate::mc::{fs::ServerFs, world};
use indexmap::IndexMap;

pub const SOFTWARE: &str = "PUMPKIN";
pub const CONFIG: &str = "pumpkin.toml";
/// Where `ops.json`, `whitelist.json`, the ban lists and `usercache.json` are.
pub const DATA_DIR: &str = "data";
const MAX_CONFIG: u64 = 1024 * 1024;

#[derive(Clone, Copy, PartialEq)]
enum Conv {
    Str,
    Bool,
    Int,
    /// An enum written capitalised (`Normal`, `Survival`); the properties use lower case.
    Name,
    /// The port of an `ip:port` address (read only).
    Port,
}

/// `server.properties` key → where `pumpkin.toml` has it.
const KEYS: &[(&str, &[&str], Conv)] = &[
    ("motd", &["networking", "java", "motd"], Conv::Str),
    ("online-mode", &["networking", "java", "online_mode"], Conv::Bool),
    ("max-players", &["networking", "java", "max_players"], Conv::Int),
    ("view-distance", &["networking", "java", "view_distance"], Conv::Int),
    ("simulation-distance", &["networking", "java", "simulation_distance"], Conv::Int),
    ("server-port", &["networking", "java", "address"], Conv::Port),
    ("enable-query", &["networking", "query", "enabled"], Conv::Bool),
    ("query.port", &["networking", "query", "address"], Conv::Port),
    ("difficulty", &["default_difficulty"], Conv::Name),
    ("gamemode", &["default_gamemode"], Conv::Name),
    ("force-gamemode", &["force_gamemode"], Conv::Bool),
    ("hardcore", &["hardcore"], Conv::Bool),
    ("white-list", &["white_list"], Conv::Bool),
    ("enforce-whitelist", &["enforce_whitelist"], Conv::Bool),
    ("allow-flight", &["allow_flight"], Conv::Bool),
    ("allow-nether", &["allow_nether"], Conv::Bool),
    ("spawn-protection", &["spawn_protection"], Conv::Int),
    ("level-name", &["default_level_name"], Conv::Str),
    ("level-seed", &["seed"], Conv::Str),
    ("pvp", &["pvp", "enabled"], Conv::Bool),
    ("resource-pack", &["resource_pack", "java", "url"], Conv::Str),
    ("resource-pack-sha1", &["resource_pack", "java", "sha1"], Conv::Str),
    ("resource-pack-prompt", &["resource_pack", "java", "prompt_message"], Conv::Str),
    ("require-resource-pack", &["resource_pack", "java", "force"], Conv::Bool),
];
const PACK_ENABLED: &[&str] = &["resource_pack", "java", "enabled"];

fn lookup<'a>(table: &'a toml::Table, path: &[&str]) -> Option<&'a toml::Value> {
    let (last, parents) = path.split_last()?;
    let mut t = table;
    for p in parents {
        t = t.get(*p)?.as_table()?;
    }
    t.get(*last)
}

fn port_of(address: &str) -> Option<String> {
    address.rsplit_once(':').map(|(_, p)| p.to_string()).filter(|p| p.parse::<u16>().is_ok())
}

/// `pumpkin.toml` as `server.properties` keys. Keys the file doesn't have are left out.
pub fn properties(text: &str) -> IndexMap<String, String> {
    let mut out = IndexMap::new();
    let Ok(table) = text.parse::<toml::Table>() else { return out };
    for (key, path, conv) in KEYS {
        let Some(v) = lookup(&table, path) else { continue };
        let value = match (conv, v) {
            (Conv::Port, toml::Value::String(s)) => match port_of(s) {
                Some(p) => p,
                None => continue,
            },
            (Conv::Port, _) => continue,
            (Conv::Name, toml::Value::String(s)) => s.to_lowercase(),
            (_, toml::Value::String(s)) => s.clone(),
            (_, toml::Value::Boolean(b)) => b.to_string(),
            (_, toml::Value::Integer(i)) => i.to_string(),
            (_, toml::Value::Float(f)) => f.to_string(),
            _ => continue,
        };
        out.insert(key.to_string(), value);
    }
    // a pack that is switched off is no pack
    if lookup(&table, PACK_ENABLED).and_then(toml::Value::as_bool) == Some(false)
        && let Some(url) = out.get_mut("resource-pack")
    {
        url.clear();
    }
    out
}

fn capitalised(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

fn section_of(line: &str) -> Option<&str> {
    let t = line.trim();
    if t.starts_with("[[") {
        return None;
    }
    t.strip_prefix('[')?.strip_suffix(']').map(str::trim)
}

/// Sets one key in place (the file keeps its order): the line is replaced, or added to its section,
/// or the section is added at the end.
fn set_value(text: &str, path: &[&str], literal: &str) -> String {
    let (key, parents) = path.split_last().expect("a key");
    let section = parents.join(".");
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let mut current = String::new();
    // where the section's last line of content is (for a key it doesn't have yet)
    let mut end_of_section: Option<usize> = if section.is_empty() { Some(0) } else { None };
    for (i, line) in lines.iter().enumerate() {
        if let Some(s) = section_of(line) {
            current = s.to_string();
            if current == section {
                end_of_section = Some(i + 1);
            }
            continue;
        }
        if current != section {
            continue;
        }
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        end_of_section = Some(i + 1);
        if t.split_once('=').is_some_and(|(k, _)| k.trim().trim_matches('"') == *key) {
            lines[i] = format!("{key} = {literal}");
            return lines.join("\n") + "\n";
        }
    }
    match end_of_section {
        Some(at) => lines.insert(at, format!("{key} = {literal}")),
        None => {
            if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push(format!("[{section}]"));
            lines.push(format!("{key} = {literal}"));
        }
    }
    lines.join("\n") + "\n"
}

/// Writes `server.properties`-style changes into `pumpkin.toml`. Keys Pumpkin has no setting for
/// (the world type, generator settings) are skipped; a value of the wrong type is an error.
pub fn set_properties(text: &str, changes: &IndexMap<String, String>) -> anyhow::Result<String> {
    let mut out = text.to_string();
    let mut expected: Vec<(&[&str], toml::Value)> = Vec::new();
    for (key, value) in changes {
        let Some((_, path, conv)) = KEYS.iter().find(|(k, _, _)| k == key) else { continue };
        let v = match conv {
            Conv::Port => continue,
            // an empty seed asks for a random world; Pumpkin only picks one when the key is missing,
            // so a new world would come out like the one before
            Conv::Str if *key == "level-seed" && value.trim().is_empty() => toml::Value::String(rand::random::<i64>().to_string()),
            Conv::Str => toml::Value::String(value.clone()),
            Conv::Name => toml::Value::String(capitalised(value)),
            Conv::Bool => toml::Value::Boolean(match value.as_str() {
                "true" => true,
                "false" => false,
                _ => anyhow::bail!("{key}: expected true or false"),
            }),
            Conv::Int => toml::Value::Integer(value.trim().parse().map_err(|_| anyhow::anyhow!("{key}: expected a number"))?),
        };
        expected.push((path, v));
        if key == "resource-pack" {
            expected.push((PACK_ENABLED, toml::Value::Boolean(!value.trim().is_empty())));
        }
    }
    for (path, v) in &expected {
        out = set_value(&out, path, &v.to_string());
    }
    // the edit works on lines: make sure the file still says what was meant
    let table = out.parse::<toml::Table>().map_err(|e| anyhow::anyhow!("{CONFIG} could not be edited: {e}"))?;
    for (path, v) in &expected {
        if lookup(&table, path) != Some(v) {
            anyhow::bail!("{CONFIG} could not be edited ({} did not take the value)", path.join("."));
        }
    }
    Ok(out)
}

/// The server's main settings file under `server.properties` names: the file itself, or
/// `pumpkin.toml` on a Pumpkin server.
pub struct Settings {
    pub pumpkin: bool,
    pub text: String,
}

impl Settings {
    pub async fn load(fs: &dyn ServerFs) -> anyhow::Result<Self> {
        if let Some(bytes) = fs.read("server.properties", MAX_CONFIG).await? {
            return Ok(Self { pumpkin: false, text: world::decode_properties(&bytes) });
        }
        match fs.read(CONFIG, MAX_CONFIG).await? {
            Some(bytes) => Ok(Self { pumpkin: true, text: String::from_utf8_lossy(&bytes).into_owned() }),
            None => Ok(Self { pumpkin: false, text: String::new() }),
        }
    }

    pub fn path(&self) -> &'static str {
        if self.pumpkin { CONFIG } else { "server.properties" }
    }

    pub fn map(&self) -> IndexMap<String, String> {
        if self.pumpkin { properties(&self.text) } else { world::parse_properties(&self.text) }
    }

    /// Writes `changes` into the file, keeping everything else as it is.
    pub async fn save(&self, fs: &dyn ServerFs, changes: &IndexMap<String, String>) -> anyhow::Result<()> {
        let text = if self.pumpkin { set_properties(&self.text, changes)? } else { crate::quick_settings::set_properties(&self.text, changes) };
        fs.write(self.path(), text.into_bytes()).await
    }
}

/// The Minecraft version in a Pumpkin version or release tag (`0.3.0+26.4-26.70` → `26.4`).
pub fn minecraft_version(tag: &str) -> Option<String> {
    let rest = tag.split_once('+')?.1;
    let version = rest.split('-').next()?;
    (version.split('.').count() >= 2 && version.chars().all(|c| c.is_ascii_digit() || c == '.')).then(|| version.to_string())
}

/// The version a log's first line names (`Starting Pumpkin 0.3.0+26.4-26.70 Java Minecraft ...`).
pub fn version_from_log(log: &str) -> Option<String> {
    let rest = log.lines().take(8).find_map(|l| l.split_once("Starting Pumpkin ").map(|(_, r)| r))?;
    rest.split_whitespace().next().map(str::to_string)
}

// ---------------------------------------------------------------- releases

/// mcjars.app doesn't list Pumpkin: its builds are the releases of the project on GitHub, shown to
/// the Versions page in the shape of mcjars.app's answers.
const RELEASES: &str = "https://api.github.com/repos/Pumpkin-MC/Pumpkin/releases?per_page=60";
const GAME_VERSION: &str = "https://raw.githubusercontent.com/Pumpkin-MC/Pumpkin/master/assets/game_version.json";
/// The file the Pumpkin egg starts.
pub const BINARY: &str = "pumpkin";

/// The software type as mcjars.app would describe it.
pub fn type_meta(builds: &[serde_json::Value]) -> serde_json::Value {
    let versions: std::collections::HashSet<&str> = builds.iter().filter_map(|b| b["version_id"].as_str()).collect();
    serde_json::json!({
        "name": "Pumpkin",
        "icon": "https://raw.githubusercontent.com/Pumpkin-MC/Pumpkin/master/assets/default_icon.png",
        "color": "#FF7518",
        "homepage": "https://pumpkinmc.org",
        "deprecated": false,
        "experimental": true,
        "description": "A Minecraft server written in Rust: fast and multi-threaded, with WebAssembly plugins. Still in development, not every part of the game works yet.",
        "categories": ["plugins"],
        "compatibility": ["pumpkin"],
        "builds": builds.len(),
        "versions": { "minecraft": versions.len(), "project": builds.len() },
    })
}

/// An id for a release that can't be one of mcjars.app's (those are version 4 uuids).
fn build_uuid(key: &str) -> uuid::Uuid {
    use sha2::Digest;
    let hash = sha2::Sha256::digest(format!("pumpkin:{key}").as_bytes());
    let mut b = [0u8; 16];
    b.copy_from_slice(&hash[..16]);
    b[6] = (b[6] & 0x0f) | 0x80;
    b[8] = (b[8] & 0x3f) | 0x80;
    uuid::Uuid::from_bytes(b)
}

/// Whether a build id is one of [`builds`].
pub fn is_build(id: uuid::Uuid) -> bool {
    id.get_version_num() == 8
}

/// The release's binary for a node: `X64` or `ARM64` (`architecture` as Wings reports it).
pub fn asset_for(build: &serde_json::Value, architecture: &str) -> Option<String> {
    let arch = architecture.to_lowercase();
    let key = if arch.contains("aarch64") || arch.contains("arm64") { "ARM64" } else { "X64" };
    build["assets"][key].as_str().map(str::to_string)
}

/// Turns GitHub's release list into builds, newest first. `rolling`: the game version the rolling
/// releases (`nightly`, `canary`) are for, which their tag doesn't say.
pub fn builds_from_releases(releases: &serde_json::Value, rolling: Option<&str>) -> Vec<serde_json::Value> {
    let mut out = Vec::new();
    for r in releases.as_array().into_iter().flatten() {
        let Some(tag) = r["tag_name"].as_str() else { continue };
        if r["draft"].as_bool() == Some(true) {
            continue;
        }
        let mut assets = serde_json::Map::new();
        let mut updated: Option<&str> = None;
        for a in r["assets"].as_array().into_iter().flatten() {
            let key = match a["name"].as_str() {
                Some("pumpkin-X64-Linux") => "X64",
                Some("pumpkin-ARM64-Linux") => "ARM64",
                _ => continue,
            };
            let Some(url) = a["browser_download_url"].as_str().filter(|u| u.starts_with("https://github.com/Pumpkin-MC/Pumpkin/releases/download/")) else { continue };
            assets.insert(key.into(), url.into());
            updated = updated.max(a["updated_at"].as_str());
        }
        let Some(x64) = assets.get("X64").cloned() else { continue };
        let version = minecraft_version(tag).or_else(|| rolling.map(str::to_string));
        let Some(version) = version else { continue };
        let is_rolling = minecraft_version(tag).is_none();
        // a rolling release is replaced in place: the day it was built tells them apart
        let created = if is_rolling { updated.or(r["published_at"].as_str()) } else { r["published_at"].as_str() }.unwrap_or_default();
        let day = created.get(..10).unwrap_or(created);
        out.push(serde_json::json!({
            "uuid": build_uuid(&if is_rolling { format!("{tag}:{created}") } else { tag.to_string() }),
            "version_id": version,
            "project_version_id": tag,
            "type": SOFTWARE,
            "experimental": is_rolling || r["prerelease"].as_bool() == Some(true),
            "name": if is_rolling { format!("{tag} ({day})") } else { tag.to_string() },
            "java": null,
            "installation": [[{ "type": "download", "url": x64, "file": BINARY }]],
            "assets": assets,
            "changes": [],
            "created": created,
        }));
    }
    out.sort_by(|a, b| b["created"].as_str().cmp(&a["created"].as_str()));
    out
}

/// Pumpkin's releases as builds (cached for half an hour: GitHub allows 60 requests an hour).
pub async fn builds(state: &shared::State) -> anyhow::Result<Vec<serde_json::Value>> {
    #[derive(serde::Serialize, serde::Deserialize)]
    struct Cached(Vec<serde_json::Value>);
    let client = state.client.clone();
    let v: Cached = crate::content::cached(state, "dev.xcrafttm.mcmanager::pumpkin::builds", 1800, false, || async move {
        let get = |url: &'static str| client.get(url).header("Accept", "application/json").timeout(std::time::Duration::from_secs(15)).send();
        let releases: serde_json::Value = get(RELEASES).await?.error_for_status()?.json().await?;
        let rolling = match get(GAME_VERSION).await {
            Ok(r) => r.json::<serde_json::Value>().await.ok().and_then(|v| v["name"].as_str().map(str::to_string)),
            Err(_) => None,
        };
        Ok(Cached(builds_from_releases(&releases, rolling.as_deref())))
    })
    .await?;
    Ok(v.0)
}

/// The builds grouped by game version, like mcjars.app's version list.
pub fn versions_of(builds: &[serde_json::Value], search: &str) -> Vec<serde_json::Value> {
    let mut by_version: IndexMap<String, Vec<&serde_json::Value>> = IndexMap::new();
    for b in builds {
        if let Some(v) = b["version_id"].as_str().filter(|v| v.contains(search)) {
            by_version.entry(v.to_string()).or_default().push(b);
        }
    }
    let mut out: Vec<serde_json::Value> = by_version
        .into_iter()
        .map(|(id, list)| {
            // the newest release counts as the latest build; a rolling one only when there is no other
            let latest = list.iter().find(|b| b["experimental"].as_bool() != Some(true)).or(list.first());
            serde_json::json!({
                "id": id,
                "type": "RELEASE",
                "supported": true,
                "java": null,
                "builds": list.len(),
                "created": list.iter().filter_map(|b| b["created"].as_str()).min(),
                "latest": latest,
            })
        })
        .collect();
    out.sort_by(|a, b| crate::plugin_jar::version_key(b["id"].as_str().unwrap_or_default()).cmp(&crate::plugin_jar::version_key(a["id"].as_str().unwrap_or_default())));
    out
}

/// The first settings of a server that had none: Pumpkin fills in everything else, but would listen
/// on its default port instead of the server's. `properties`: what a `server.properties` before it
/// said (the common settings carry over).
pub fn initial_config(port: u16, properties: &IndexMap<String, String>) -> String {
    let mut carried = IndexMap::new();
    for (key, _, conv) in KEYS {
        // the pack only with its checksum and the seed only with its world: both stay behind
        if *conv == Conv::Port || key.starts_with("resource-pack") || key.starts_with("require-") || *key == "level-seed" {
            continue;
        }
        if let Some(v) = properties.get(*key) {
            carried.insert(key.to_string(), v.clone());
        }
    }
    let base = format!("[networking.java]\naddress = \"0.0.0.0:{port}\"\n");
    // one setting of the wrong kind must not cost the others
    let mut text = base;
    for (k, v) in carried {
        if let Ok(next) = set_properties(&text, &IndexMap::from([(k, v)])) {
            text = next;
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "seed = \"42\"\ndefault_difficulty = \"Normal\"\nhardcore = false\ndefault_gamemode = \"Survival\"\ndefault_level_name = \"world\"\nwhite_list = false\n\n[resource_pack.java]\nenabled = false\nurl = \"https://x/y.zip\"\nsha1 = \"\"\nforce = false\n\n[networking.query]\nenabled = false\naddress = \"0.0.0.0:25565\"\n\n[networking.java]\nenabled = true\naddress = \"0.0.0.0:25570\"\nonline_mode = true\nmax_players = 1000\nmotd = \"A blazingly fast Pumpkin server!\"\n\n[networking.bedrock]\nenabled = true\nonline_mode = true\nmax_players = 5\nmotd = \"bedrock\"\n\n[pvp]\nenabled = true\n";

    #[test]
    fn reads_as_properties() {
        let p = properties(SAMPLE);
        assert_eq!(p["motd"], "A blazingly fast Pumpkin server!");
        assert_eq!(p["difficulty"], "normal");
        assert_eq!(p["gamemode"], "survival");
        assert_eq!(p["server-port"], "25570");
        assert_eq!(p["max-players"], "1000");
        assert_eq!(p["online-mode"], "true");
        assert_eq!(p["level-name"], "world");
        assert_eq!(p["pvp"], "true");
        // switched off: no pack
        assert_eq!(p["resource-pack"], "");
        assert!(!p.contains_key("allow-flight"));
    }

    #[test]
    fn edits_in_place() {
        let mut ch = IndexMap::new();
        ch.insert("difficulty".to_string(), "hard".to_string());
        ch.insert("motd".to_string(), "Say \"hi\"\nline two".to_string());
        ch.insert("max-players".to_string(), "20".to_string());
        ch.insert("online-mode".to_string(), "false".to_string());
        ch.insert("allow-flight".to_string(), "true".to_string());
        ch.insert("resource-pack".to_string(), "https://a/b.zip".to_string());
        ch.insert("level-type".to_string(), "minecraft:flat".to_string());
        ch.insert("level-seed".to_string(), String::new());
        let out = set_properties(SAMPLE, &ch).unwrap();
        let p = properties(&out);
        assert_eq!(p["difficulty"], "hard");
        assert_eq!(p["motd"], "Say \"hi\"\nline two");
        assert_eq!(p["max-players"], "20");
        assert_eq!(p["online-mode"], "false");
        assert_eq!(p["allow-flight"], "true");
        assert_eq!(p["resource-pack"], "https://a/b.zip");
        // an empty seed became a random one
        assert_ne!(p["level-seed"], "42");
        assert!(p["level-seed"].parse::<i64>().is_ok());
        // only the Java section changed, and the new root key is above the first section
        let table = out.parse::<toml::Table>().unwrap();
        assert_eq!(lookup(&table, &["networking", "bedrock", "max_players"]).unwrap().as_integer(), Some(5));
        assert_eq!(lookup(&table, &["networking", "bedrock", "online_mode"]).unwrap().as_bool(), Some(true));
        assert!(out.find("allow_flight = true").unwrap() < out.find("[resource_pack.java]").unwrap());
        assert!(out.contains("default_difficulty = \"Hard\""));
        assert!(set_properties(SAMPLE, &IndexMap::from([("max-players".to_string(), "many".to_string())])).is_err());
    }

    #[test]
    fn adds_missing_sections() {
        let out = set_properties("seed = \"1\"\n", &IndexMap::from([("pvp".to_string(), "false".to_string())])).unwrap();
        assert_eq!(out, "seed = \"1\"\n\n[pvp]\nenabled = false\n");
    }

    #[test]
    fn releases_become_builds() {
        let asset = |tag: &str, name: &str| serde_json::json!({ "name": name, "updated_at": "2026-12-18T03:59:00Z", "browser_download_url": format!("https://github.com/Pumpkin-MC/Pumpkin/releases/download/{tag}/{name}") });
        let releases = serde_json::json!([
            { "tag_name": "nightly", "prerelease": true, "published_at": "2026-03-25T15:30:45Z", "assets": [asset("nightly", "pumpkin-X64-Linux"), asset("nightly", "pumpkin-ARM64-Linux")] },
            { "tag_name": "0.3.0+26.4-26.70", "prerelease": false, "published_at": "2026-12-12T12:17:31Z", "assets": [asset("0.3.0%2B26.4-26.70", "pumpkin-X64-Linux"), asset("0.3.0%2B26.4-26.70", "pumpkin-X64-Windows.exe")] },
            { "tag_name": "0.2.2+26.3-26.60", "prerelease": false, "published_at": "2026-11-08T15:06:58Z", "assets": [asset("0.2.2%2B26.3-26.60", "pumpkin-X64-Linux")] },
            { "tag_name": "0.1.0+26.3-26.40", "draft": true, "assets": [asset("x", "pumpkin-X64-Linux")] },
            { "tag_name": "windows-only", "assets": [asset("x", "pumpkin-X64-Windows.exe")] },
        ]);
        let builds = builds_from_releases(&releases, Some("26.4"));
        let names: Vec<&str> = builds.iter().filter_map(|b| b["name"].as_str()).collect();
        assert_eq!(names, ["nightly (2026-12-18)", "0.3.0+26.4-26.70", "0.2.2+26.3-26.60"]);
        assert_eq!(builds[0]["version_id"], "26.4");
        assert_eq!(builds[0]["experimental"], true);
        assert_eq!(builds[1]["experimental"], false);
        assert!(is_build(builds[1]["uuid"].as_str().unwrap().parse().unwrap()));
        assert!(!is_build("43ef1aa0-bfff-4da4-95df-50554dafde0e".parse().unwrap()));
        assert!(asset_for(&builds[0], "aarch64").unwrap().ends_with("pumpkin-ARM64-Linux"));
        assert!(asset_for(&builds[0], "x86_64").unwrap().ends_with("pumpkin-X64-Linux"));
        assert_eq!(asset_for(&builds[1], "arm64"), None);
        // without the game version of the rolling releases they are left out
        assert_eq!(builds_from_releases(&releases, None).len(), 2);

        let versions = versions_of(&builds, "");
        assert_eq!(versions.len(), 2);
        assert_eq!(versions[0]["id"], "26.4");
        assert_eq!(versions[0]["builds"], 2);
        // the release, not the nightly, is the version's latest build
        assert_eq!(versions[0]["latest"]["name"], "0.3.0+26.4-26.70");
        assert_eq!(versions_of(&builds, "26.3").len(), 1);
        assert_eq!(type_meta(&builds)["versions"]["minecraft"], 2);
    }

    #[test]
    fn first_config() {
        let props = IndexMap::from([
            ("motd".to_string(), "Hello".to_string()),
            ("max-players".to_string(), "12".to_string()),
            ("difficulty".to_string(), "hard".to_string()),
            ("view-distance".to_string(), "lots".to_string()),
            ("server-port".to_string(), "1".to_string()),
            ("resource-pack".to_string(), "https://x/y.zip".to_string()),
        ]);
        let p = properties(&initial_config(25570, &props));
        assert_eq!(p["server-port"], "25570");
        assert_eq!(p["motd"], "Hello");
        assert_eq!(p["max-players"], "12");
        assert_eq!(p["difficulty"], "hard");
        assert!(!p.contains_key("view-distance"));
        assert!(!p.contains_key("resource-pack"));
    }

    #[test]
    fn versions() {
        assert_eq!(minecraft_version("0.3.0+26.4-26.70").as_deref(), Some("26.4"));
        assert_eq!(minecraft_version("0.2.1+26.3.1-26.51").as_deref(), Some("26.3.1"));
        assert_eq!(minecraft_version("nightly"), None);
        assert_eq!(
            version_from_log("[INFO] Starting Pumpkin 0.3.0+26.4-26.70 Java Minecraft (Protocol 778) | 1.26.70 Bedrock\n").as_deref(),
            Some("0.3.0+26.4-26.70")
        );
    }
}
