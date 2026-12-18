//! Identifies what a server runs: the server jar is hashed by Wings and looked up on mcjars.app
//! (which stores the hashes of every build it knows). `level.dat` and the helper plugin's greeting
//! fill the gaps (custom jars, modpacks, unknown builds).

use crate::{
    bridge,
    mc::{
        fs::{self, ServerFs},
        world,
    },
    nbt::{self, CompoundExt},
};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, Default, utoipa::ToSchema)]
pub struct McjarsBuild {
    pub software: String,
    pub version: Option<String>,
    pub project_version: Option<String>,
    pub build: String,
    pub java: Option<i32>,
    pub experimental: bool,
    pub latest_build: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PluginPlatform {
    /// Spigot, Paper and forks (incl. Folia).
    Bukkit,
    Velocity,
    /// BungeeCord and Waterfall.
    Bungee,
    /// Fabric and Quilt (the helper mod).
    Fabric,
    Forge,
    #[serde(rename = "neoforge")]
    NeoForge,
    /// Vanilla, Pumpkin, ... (no helper: the files and console commands only)
    None,
}

impl ServerInfo {
    pub fn is_pumpkin(&self) -> bool {
        self.software.as_deref() == Some(crate::pumpkin::SOFTWARE)
    }

    /// Where a player list file is (`ops.json`, or `data/ops.json` on Pumpkin).
    pub fn list_path(&self, file: &str) -> String {
        crate::mc::fs::join(&[&self.lists_dir, file])
    }
}

impl PluginPlatform {
    /// The helper is a mod (in `mods/`) rather than a plugin.
    pub fn is_mod(&self) -> bool {
        matches!(self, PluginPlatform::Fabric | PluginPlatform::Forge | PluginPlatform::NeoForge)
    }

    pub fn from_hello(platform: &str) -> Self {
        match platform {
            "velocity" => PluginPlatform::Velocity,
            "bungee" => PluginPlatform::Bungee,
            "fabric" | "quilt" => PluginPlatform::Fabric,
            "forge" => PluginPlatform::Forge,
            "neoforge" => PluginPlatform::NeoForge,
            _ => PluginPlatform::Bukkit,
        }
    }
}

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct ServerInfo {
    pub jar: Option<String>,
    pub jar_sha256: Option<String>,
    pub mcjars: Option<McjarsBuild>,
    /// Upper-case software name (PAPER, PURPUR, VELOCITY, VANILLA, FABRIC, PUMPKIN, ...)
    pub software: Option<String>,
    /// The software's own version where it isn't a jar mcjars knows (Pumpkin: `0.3.0+26.4-26.70`).
    pub software_version: Option<String>,
    pub minecraft_version: Option<String>,
    /// What detection found, before the server's overrides.
    pub detected_software: Option<String>,
    pub detected_minecraft_version: Option<String>,
    pub software_overridden: bool,
    pub version_overridden: bool,
    pub data_version: Option<i32>,
    pub is_proxy: bool,
    pub plugin_platform: PluginPlatform,
    pub layout: Option<world::WorldLayout>,
    pub plugin_installed: bool,
    pub plugin: Option<bridge::Hello>,
    pub plugin_error: Option<String>,
    /// The folder of `ops.json`, `whitelist.json`, the ban lists and `usercache.json`: empty (the
    /// server folder), or `data` on Pumpkin.
    pub lists_dir: String,
    /// Only non-sensitive keys are sent to the browser (see [`PUBLIC_PROPERTIES`]).
    #[serde(serialize_with = "public_properties")]
    pub properties: indexmap::IndexMap<String, String>,
}

/// server.properties keys that are safe to show to everyone who can read players. Everything else
/// (rcon.password, management server secrets, ...) never leaves the backend.
pub const PUBLIC_PROPERTIES: &[&str] = &[
    "motd",
    "online-mode",
    "white-list",
    "enforce-whitelist",
    "max-players",
    "difficulty",
    "gamemode",
    "force-gamemode",
    "hardcore",
    "pvp",
    "allow-flight",
    "view-distance",
    "simulation-distance",
    "spawn-protection",
    "level-name",
    "level-type",
    "resource-pack",
    "require-resource-pack",
    "server-port",
];

fn public_properties<S: serde::Serializer>(props: &indexmap::IndexMap<String, String>, s: S) -> Result<S::Ok, S::Error> {
    use serde::ser::SerializeMap;
    let mut map = s.serialize_map(None)?;
    for (k, v) in props {
        if PUBLIC_PROPERTIES.contains(&k.as_str()) {
            map.serialize_entry(k, v)?;
        }
    }
    map.end()
}

pub fn platform_for(software: &str) -> (PluginPlatform, bool) {
    match software {
        "PAPER" | "PUFFERFISH" | "SPIGOT" | "FOLIA" | "PURPUR" | "LEAVES" | "CANVAS" | "ASPAPER" | "DIVINEMC" | "LEAF"
        | "PLUTO" | "MOHIST" | "ARCLIGHT" | "MAGMA" | "YOUER" | "BUKKIT" | "CRAFTBUKKIT" => (PluginPlatform::Bukkit, false),
        "VELOCITY" | "VELOCITY_CTD" => (PluginPlatform::Velocity, true),
        "BUNGEECORD" | "WATERFALL" => (PluginPlatform::Bungee, true),
        "FABRIC" | "QUILT" => (PluginPlatform::Fabric, false),
        "FORGE" => (PluginPlatform::Forge, false),
        "NEOFORGE" => (PluginPlatform::NeoForge, false),
        _ => (PluginPlatform::None, false),
    }
}

/// Looks up a sha256 on mcjars.app (results, including misses, are cached for a week).
pub async fn mcjars_lookup(state: &shared::State, sha256: &str) -> Option<McjarsBuild> {
    if sha256.len() != 64 || !sha256.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let client = state.client.clone();
    let hash = sha256.to_string();
    let key = format!("dev.xcrafttm.mcmanager::mcjars::{sha256}");
    let result: Result<Option<McjarsBuild>, anyhow::Error> = state
        .cache
        .cached(&key, 7 * 24 * 3600, || async move {
            let resp = client
                .get(format!("https://mcjars.app/api/v3/builds/{hash}"))
                .timeout(std::time::Duration::from_secs(8))
                .send()
                .await?;
            if resp.status() == reqwest::StatusCode::NOT_FOUND {
                return Ok::<_, anyhow::Error>(None);
            }
            let json: serde_json::Value = resp.error_for_status()?.json().await?;
            let b = &json["build"];
            Ok(Some(McjarsBuild {
                software: b["type"].as_str().unwrap_or("UNKNOWN").to_string(),
                version: b["version_id"].as_str().map(str::to_string),
                project_version: b["project_version_id"].as_str().map(str::to_string),
                build: b["name"].as_str().unwrap_or_default().to_string(),
                java: json["version"]["java"].as_i64().map(|j| j as i32),
                experimental: b["experimental"].as_bool().unwrap_or(false),
                latest_build: json["latest"]["name"].as_str().map(str::to_string),
            }))
        })
        .await;
    match result {
        Ok(v) => v,
        Err(e) => {
            tracing::debug!("mcjars lookup failed: {e:#}");
            None
        }
    }
}

/// Candidate server jars: what the startup command / SERVER_JARFILE points at, then any jar in the
/// root folder.
pub fn jar_candidates(startup: &str, variables: &[(String, String)], root_jars: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut resolved = startup.to_string();
    for (k, v) in variables {
        resolved = resolved.replace(&format!("{{{{{k}}}}}"), v).replace(&format!("${{{k}}}"), v);
    }
    let words: Vec<&str> = resolved.split_whitespace().collect();
    for w in words.windows(2) {
        if w[0] == "-jar" {
            out.push(w[1].trim_matches(['"', '\'']).trim_start_matches("./").to_string());
        }
    }
    for (k, v) in variables {
        if k == "SERVER_JARFILE" && !v.is_empty() {
            out.push(v.trim_start_matches("./").to_string());
        }
    }
    for j in root_jars {
        out.push(j.clone());
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|j| fs::safe_segment(j) && j.ends_with(".jar") && seen.insert(j.clone()));
    out
}

pub struct LevelInfo {
    pub version: Option<String>,
    pub data_version: Option<i32>,
}

pub async fn read_level(fs: &dyn ServerFs, level: &str) -> LevelInfo {
    let mut info = LevelInfo { version: None, data_version: None };
    if let Ok(Some(bytes)) = fs.read(&fs::join(&[level, "level.dat"]), 16 * 1024 * 1024).await
        && let Ok(Ok((_, root))) = tokio::task::spawn_blocking(move || nbt::read_root_with_limit(&bytes, 16 * 1024 * 1024, 64 * 1024 * 1024)).await
    {
        let data = root.get_compound("Data").unwrap_or(&root);
        info.data_version = data.get_i64("DataVersion").map(|v| v as i32);
        info.version = data.get_compound("Version").and_then(|v| v.get_str("Name")).map(str::to_string);
    }
    info
}
