//! Everything a request about one server needs: Wings access, cached detection, the world layout,
//! the plugin bridge and game assets.

use crate::{
    bridge::{self, BridgeError, Hello},
    detect::{self, PluginPlatform, ServerInfo},
    mc::{
        assets::{AssetManager, AssetStack},
        fs::ServerFs,
        world,
    },
    settings::{self, ExtensionSettingsData},
    wings::WingsFs,
};
use parking_lot::Mutex;
use serde_json::Value;
use shared::{State, models::server::Server};
use std::{
    collections::HashMap,
    sync::LazyLock,
    time::{Duration, Instant},
};
use wings_api::client::WingsClient;

static INFO_CACHE: LazyLock<Mutex<HashMap<uuid::Uuid, (Instant, ServerInfo)>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
const INFO_TTL: Duration = Duration::from_secs(120);
const MAX_INFO_CACHE: usize = 1024;
/// One detection per server at a time (a map view fires many requests at once).
static DETECTING: LazyLock<Mutex<HashMap<uuid::Uuid, std::sync::Arc<tokio::sync::Mutex<()>>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Drops expired server-detection entries and idle per-server detection locks.
pub fn reap_caches() {
    INFO_CACHE.lock().retain(|_, (at, _)| at.elapsed() < INFO_TTL);
    DETECTING.lock().retain(|_, lock| std::sync::Arc::strong_count(lock) > 1);
}

pub struct Ctx {
    pub state: State,
    pub server: Server,
    /// Wings as the user behind this request may use it: for a subuser with ignored files every file
    /// request carries the list, so Wings hides those paths and refuses to change them.
    pub client: std::sync::Arc<WingsClient>,
    /// The server's files, with the same limits.
    pub fs: WingsFs,
    /// Wings without the list, for what is the same for every user and kept per server: detecting the
    /// server and talking to the helper.
    shared: std::sync::Arc<WingsClient>,
    /// A copy of the server for [`Self::hidden`] (the check compiles the list into it). `None`: this
    /// user sees every file.
    restricted: Option<Mutex<Server>>,
    pub settings: ExtensionSettingsData,
    /// The node's host name (for reaching the game server directly, e.g. Query).
    pub node_host: Option<String>,
}

impl Ctx {
    pub async fn new(state: &State, server: Server) -> anyhow::Result<Self> {
        let node = server.node.fetch_cached(&state.database).await?;
        let node_host = node.public_url.as_ref().unwrap_or(&node.url).host_str().map(str::to_string);
        let shared = std::sync::Arc::new(node.api_client(&state.database).await?);
        let ignored = server.subuser_ignored_files.clone().unwrap_or_default();
        let (client, restricted) = if ignored.is_empty() {
            (shared.clone(), None)
        } else {
            (std::sync::Arc::new(node.api_client(&state.database).await?.ignoring(ignored.clone())), Some(Mutex::new(server.clone())))
        };
        let fs = WingsFs { client: client.clone(), server: server.uuid, ignored };
        Ok(Self { state: state.clone(), settings: settings::get(state).await, server, client, fs, shared, restricted, node_host })
    }

    /// Whether the owner hid `path` from this user (a subuser's ignored files). Wings refuses such
    /// paths by itself for everything that goes through [`Self::fs`] and [`Self::client`]; this is for
    /// what the panel keeps on its own (rendered map tiles, hosted packs).
    pub fn hidden(&self, path: &str, is_dir: bool) -> bool {
        self.restricted.as_ref().is_some_and(|s| s.lock().is_ignored(format!("/{}", path.trim_start_matches('/')), is_dir))
    }

    /// Whether this user sees only a part of the server's files. What is kept per server and built
    /// from files must not be shared between such a user and the others.
    pub fn restricted(&self) -> bool {
        self.restricted.is_some()
    }

    /// The files without the user's limits. Only for what every user may know anyway and what is
    /// cached per server (which software and version this is, the game's registries).
    pub fn shared_fs(&self) -> WingsFs {
        WingsFs { client: self.shared.clone(), server: self.server.uuid, ignored: Vec::new() }
    }

    pub fn uuid(&self) -> uuid::Uuid {
        self.server.uuid
    }

    pub fn timeout(&self) -> Duration {
        Duration::from_secs(self.settings.bridge_timeout_seconds as u64)
    }

    /// Asks the helper. Loading, unloading and deleting worlds takes a server far longer than
    /// anything else, so those get more time than the administrator's timeout.
    pub async fn bridge(&self, kind: &str, params: Value) -> Result<Value, BridgeError> {
        let timeout = match kind {
            "world.create" | "world.delete" | "world.recreate" => self.timeout().max(Duration::from_secs(60)),
            "world.datapack" => self.timeout().max(Duration::from_secs(30)),
            _ => self.timeout(),
        };
        bridge::request(&self.shared, self.server.uuid, kind, params, timeout).await
    }

    /// The helper's answer, or `None` when the helper certainly did nothing (there is none, it doesn't
    /// know `kind`, or the server never got to it): the caller then does it another way, e.g. with
    /// console commands. Everything else stays an error, also a request whose outcome is unknown:
    /// doing that one again could do it twice.
    pub async fn bridge_optional(&self, kind: &str, params: Value) -> anyhow::Result<Option<Value>> {
        match self.bridge(kind, params).await {
            Ok(v) => Ok(Some(v)),
            Err(e) if e.may_fall_back() => Ok(None),
            Err(e) => Err(anyhow::anyhow!("{e}")),
        }
    }

    pub async fn hello(&self) -> Result<Hello, BridgeError> {
        bridge::hello(&self.shared, self.server.uuid, Duration::from_secs(4).min(self.timeout())).await
    }

    /// Server detection, cached for two minutes (`refresh` bypasses the cache).
    pub async fn info(&self, refresh: bool) -> anyhow::Result<ServerInfo> {
        if !refresh
            && let Some((at, info)) = INFO_CACHE.lock().get(&self.server.uuid)
            && at.elapsed() < INFO_TTL
        {
            return Ok(info.clone());
        }
        let lock = DETECTING.lock().entry(self.server.uuid).or_default().clone();
        let _guard = lock.lock().await;
        if !refresh
            && let Some((at, info)) = INFO_CACHE.lock().get(&self.server.uuid)
            && at.elapsed() < INFO_TTL
        {
            return Ok(info.clone());
        }
        let info = self.detect().await?;
        let mut cache = INFO_CACHE.lock();
        if cache.len() >= MAX_INFO_CACHE {
            cache.retain(|_, (at, _)| at.elapsed() < INFO_TTL);
            if cache.len() >= MAX_INFO_CACHE
                && let Some(oldest) = cache.iter().min_by_key(|(_, (at, _))| *at).map(|(k, _)| *k)
            {
                cache.remove(&oldest);
            }
        }
        cache.insert(self.server.uuid, (Instant::now(), info.clone()));
        Ok(info)
    }

    pub fn invalidate(&self) {
        INFO_CACHE.lock().remove(&self.server.uuid);
    }

    pub(crate) async fn variables(&self) -> Vec<(String, String)> {
        match shared::models::server_variable::ServerVariable::all_by_server_uuid_egg_uuid(
            &self.state.database,
            self.server.uuid,
            self.server.egg.uuid,
        )
        .await
        {
            Ok(vars) => vars
                .into_iter()
                .map(|v| (v.variable.env_variable.to_string(), v.value.to_string()))
                .collect(),
            Err(_) => Vec::new(),
        }
    }

    async fn detect(&self) -> anyhow::Result<ServerInfo> {
        // the result is cached for every user of the server
        let shared_fs = self.shared_fs();
        let fs: &dyn ServerFs = &shared_fs;
        let root = fs.list("").await?.unwrap_or_default();
        let root_jars: Vec<String> = root.iter().filter(|e| !e.directory && e.name.ends_with(".jar")).map(|e| e.name.clone()).collect();
        let vars = self.variables().await;
        let candidates = detect::jar_candidates(&self.server.startup, &vars, &root_jars);

        let mut jar = None;
        let mut jar_sha256 = None;
        let mut mcjars = None;
        for candidate in candidates.iter().take(4) {
            let Ok(Some(hash)) = fs.sha256(candidate).await else { continue };
            if jar.is_none() {
                jar = Some(candidate.clone());
                jar_sha256 = Some(hash.clone());
            }
            if self.settings.mcjars_lookups
                && let Some(build) = detect::mcjars_lookup(&self.state, &hash).await
            {
                jar = Some(candidate.clone());
                jar_sha256 = Some(hash);
                mcjars = Some(build);
                break;
            }
        }

        let properties = world::read_properties(fs).await;
        let has = |name: &str, dir: bool| root.iter().any(|e| e.directory == dir && e.name == name);
        let mut software = mcjars.as_ref().map(|b| b.software.clone());
        // Fabric/Quilt launchers wrap the vanilla jar, which is what mcjars knows
        let loader_files = has(".fabric", true)
            || has(".quilt", true)
            || root.iter().any(|e| !e.directory && (e.name.starts_with("fabric-server-launch") || e.name.starts_with("quilt-server-launch")));
        if software.is_none() || software.as_deref() == Some("VANILLA") && loader_files {
            // educated guesses from the files a server leaves behind
            software = if has("velocity.toml", false) {
                Some("VELOCITY".into())
            } else if has(crate::pumpkin::CONFIG, false) && !has("server.properties", false) {
                Some(crate::pumpkin::SOFTWARE.into())
            } else if has("mods", true) && (has("bukkit.yml", false) || has("spigot.yml", false)) {
                // Forge/NeoForge with Bukkit plugins (Magma, Mohist, Arclight, Youer, …)
                let neoforge = fs.list("libraries/net/neoforged/neoforge").await.ok().flatten().is_some_and(|e| !e.is_empty());
                Some(if neoforge { "YOUER" } else { "MOHIST" }.into())
            } else if has("config", true) && has("paper.yml", false) || root.iter().any(|e| e.name == "purpur.yml") {
                Some(if has("purpur.yml", false) { "PURPUR" } else { "PAPER" }.into())
            } else if has("spigot.yml", false) {
                Some("SPIGOT".into())
            } else if has("bukkit.yml", false) {
                Some("PAPER".into())
            } else if has(".quilt", true) || root.iter().any(|e| !e.directory && e.name.starts_with("quilt-server-launch")) {
                Some("QUILT".into())
            } else if has(".fabric", true) || root.iter().any(|e| !e.directory && e.name.starts_with("fabric-server-launch")) {
                Some("FABRIC".into())
            } else if fs.list("libraries/net/neoforged/neoforge").await.ok().flatten().is_some_and(|e| !e.is_empty()) {
                Some("NEOFORGE".into())
            } else if fs.list("libraries/net/minecraftforge/forge").await.ok().flatten().is_some_and(|e| !e.is_empty()) || has("mods", true) {
                Some("FORGE".into())
            } else if has("server.properties", false) {
                Some("VANILLA".into())
            } else {
                software
            };
        }
        let (mut plugin_platform, is_proxy) = software.as_deref().map(detect::platform_for).unwrap_or((PluginPlatform::None, false));

        let layout = if is_proxy { None } else { world::detect(fs).await.ok() };
        let level = match &layout {
            Some(l) => detect::read_level(fs, &l.level_name).await,
            None => detect::LevelInfo { version: None, data_version: None },
        };

        let helper = |entries: Option<Vec<crate::mc::fs::Entry>>| {
            entries.is_some_and(|p| p.iter().any(|e| e.name.starts_with("CalagopusMcManager") && e.name.ends_with(".jar")))
        };
        let plugin_installed = if plugin_platform.is_mod() {
            helper(fs.list("mods").await.ok().flatten())
        } else {
            helper(fs.list("plugins").await.ok().flatten())
        };

        let (plugin, plugin_error) = match self.hello().await {
            Ok(h) => (Some(h), None),
            Err(e) => (None, Some(e.to_string())),
        };
        if let Some(h) = &plugin {
            plugin_platform = PluginPlatform::from_hello(&h.platform);
            // the helper mod knows its loader better than the jar it was launched through
            if plugin_platform.is_mod() && matches!(software.as_deref(), None | Some("VANILLA")) {
                software = Some(h.platform.to_uppercase());
            }
        }

        let minecraft_version = plugin
            .as_ref()
            .and_then(|h| h.minecraft_version.clone())
            .or_else(|| level.version.clone())
            .or_else(|| mcjars.as_ref().filter(|_| !is_proxy).and_then(|b| b.version.clone()));
        let data_version = plugin.as_ref().and_then(|h| h.data_version).or(level.data_version);
        // Pumpkin: its version is in the log's first line (and names the game version it speaks),
        // or in the release the egg installs
        let pumpkin = software.as_deref() == Some(crate::pumpkin::SOFTWARE);
        let mut software_version = None;
        let mut minecraft_version = minecraft_version;
        if pumpkin {
            software_version = match plugin.as_ref().map(|h| h.software_version.clone()).filter(|v| !v.is_empty()) {
                Some(v) => Some(v),
                None => crate::mc::fs::read_string(fs, "logs/latest.log", 4 * 1024 * 1024).await.ok().flatten().and_then(|log| crate::pumpkin::version_from_log(&log)),
            };
            let tag = software_version.clone().or_else(|| vars.iter().find(|(k, _)| k == "VERSION").map(|(_, v)| v.clone()));
            if minecraft_version.is_none() {
                minecraft_version = tag.as_deref().and_then(crate::pumpkin::minecraft_version);
            }
        }
        // last resort for modded servers: the vanilla jar the launcher unpacked (versions/<mc>/)
        let minecraft_version = match minecraft_version {
            Some(v) => Some(v),
            None if !is_proxy => fs
                .list("versions")
                .await
                .ok()
                .flatten()
                .and_then(|e| {
                    // by number: 1.21.10 is newer than 1.21.9
                    e.into_iter()
                        .filter(|e| e.directory && e.name.chars().next().is_some_and(|c| c.is_ascii_digit()))
                        .map(|e| e.name)
                        .max_by_key(|name| crate::plugin_jar::version_key(name))
                }),
            None => None,
        };

        // the server's own settings win over detection
        let overrides = crate::content::settings::get(&self.state, self.server.uuid).await.unwrap_or_default();
        let detected_software = software.clone();
        let detected_minecraft_version = minecraft_version.clone();
        let software_overridden = overrides.software.is_some();
        let version_overridden = overrides.minecraft_version.is_some();
        let software = overrides.software.or(software);
        let minecraft_version = overrides.minecraft_version.or(minecraft_version);
        // 1.8 has no data version at all (and old worlds may not say): known releases before 1.13
        let data_version = data_version.or_else(|| minecraft_version.as_deref().and_then(crate::mc::legacy::data_version_for));
        if software_overridden && let Some(sw) = &software {
            let (platform, _) = detect::platform_for(sw);
            if plugin.is_none() {
                plugin_platform = platform;
            }
        }

        let pumpkin_now = software.as_deref() == Some(crate::pumpkin::SOFTWARE);
        Ok(ServerInfo {
            jar,
            jar_sha256,
            mcjars,
            software,
            minecraft_version,
            software_version,
            lists_dir: if pumpkin_now { crate::pumpkin::DATA_DIR.into() } else { String::new() },
            detected_software,
            detected_minecraft_version,
            software_overridden,
            version_overridden,
            data_version,
            is_proxy,
            plugin_platform,
            layout,
            plugin_installed,
            plugin,
            plugin_error,
            properties,
        })
    }

    pub async fn layout(&self) -> anyhow::Result<world::WorldLayout> {
        self.info(false)
            .await?
            .layout
            .ok_or_else(|| anyhow::anyhow!("this server has no world (proxy or not set up yet)"))
    }

    pub fn assets_manager(&self) -> std::sync::Arc<AssetManager> {
        AssetManager::global(&self.settings.cache_dir(), &self.state.client, &self.state.env)
    }

    /// Vanilla assets for the server's version, with the server resource pack on top (used for
    /// things everyone shares, like map colors).
    pub async fn assets(&self) -> anyhow::Result<AssetStack> {
        self.stack(Vec::new(), true).await
    }

    /// What `user` sees: [`Self::assets`] with their texture packs between the server pack and vanilla.
    pub async fn assets_for(&self, user: uuid::Uuid) -> anyhow::Result<AssetStack> {
        let layers = crate::texture_packs::layers(&self.state, &self.settings, user).await?;
        let sources = crate::texture_packs::sources(&self.state, &self.settings, &layers).await;
        self.stack(sources, true).await
    }

    /// The game's own assets only: no texture packs, server resource pack or mod assets (e.g. to
    /// show the vanilla font next to a pack's).
    pub async fn vanilla_assets(&self) -> anyhow::Result<AssetStack> {
        self.stack(Vec::new(), false).await
    }

    async fn stack(&self, layers: Vec<std::sync::Arc<crate::mc::assets::ZipSource>>, extras: bool) -> anyhow::Result<AssetStack> {
        if !self.settings.game_assets {
            anyhow::bail!("game assets are disabled by the administrator");
        }
        let info = self.info(false).await?;
        let mut version = info
            .minecraft_version
            .clone()
            .ok_or_else(|| anyhow::anyhow!("could not determine the minecraft version of this server"))?;
        // before 1.13 the panel works with the data upgraded to 1.13.2 (see mc::legacy), and 1.13.2
        // still has the old textures
        if crate::mc::legacy::is_legacy_version(&version) {
            version = crate::mc::legacy::ASSET_VERSION.to_string();
        }
        let pack_url = info.properties.get("resource-pack").filter(|u| !u.trim().is_empty()).cloned();
        let pack_sha = info.properties.get("resource-pack-sha1").filter(|u| !u.trim().is_empty()).cloned();
        let pack = if self.settings.resource_packs && extras { pack_url.as_deref().map(|u| (u, pack_sha.as_deref())) } else { None };
        let mods = if extras { crate::content::mod_assets::sources(self).await } else { Default::default() };
        self.assets_manager().stack(&version, pack, self.settings.max_resource_pack_mb as u64, layers, mods).await
    }

    /// Runs console commands (vanilla fallback when no plugin is installed). On Bukkit-based
    /// servers vanilla commands are sent as `minecraft:<command>`, so a plugin that registers a
    /// command of the same name can't change what they do (plain vanilla, Fabric and Forge have no
    /// namespaced commands).
    pub async fn console(&self, commands: Vec<String>) -> anyhow::Result<()> {
        if commands.is_empty() {
            return Ok(());
        }
        let bukkit = self.info(false).await.is_ok_and(|i| i.plugin_platform == PluginPlatform::Bukkit);
        let commands: Vec<String> = if bukkit { commands.iter().map(|c| namespaced(c)).collect() } else { commands };
        for c in &commands {
            // the console is a terminal: a line break starts another command, and other control
            // characters edit the line (erase it, interrupt the server)
            if c.is_empty() || c.len() > 1024 || c.chars().any(char::is_control) {
                anyhow::bail!("invalid console command");
            }
        }
        self.client
            .post_servers_server_commands(
                self.server.uuid,
                &wings_api::servers_server_commands::post::RequestBody { commands: commands.into_iter().map(Into::into).collect() },
            )
            .await?;
        Ok(())
    }

    /// Where the game server can be reached directly: the allocation's alias or address, or the
    /// node's host when it listens on every address.
    pub fn query_host(&self) -> Option<String> {
        let a = &self.server.allocation.as_ref()?.allocation;
        if let Some(alias) = a.ip_alias.as_ref().filter(|a| !a.is_empty()) {
            return Some(alias.to_string());
        }
        let ip = a.ip.ip();
        if ip.is_unspecified() { self.node_host.clone() } else { Some(ip.to_string()) }
    }

    /// Reads a file through Wings' download endpoint with a short-lived token (like the panel's own
    /// downloads). The contents endpoint refuses archives, so jars and zips are read this way.
    pub async fn download(&self, path: &str, max: u64) -> anyhow::Result<Option<Vec<u8>>> {
        if self.hidden(path, false) {
            return Ok(None);
        }
        download_file(&self.state, &self.server, &self.fs.ignored, path, max).await
    }

    /// [`Self::download`] without the user's limits (see [`Self::shared_fs`]).
    pub async fn download_shared(&self, path: &str, max: u64) -> anyhow::Result<Option<Vec<u8>>> {
        download_file(&self.state, &self.server, &[], path, max).await
    }

    /// The game port of the primary allocation.
    pub fn port(&self) -> Option<u16> {
        self.server.allocation.as_ref().map(|a| a.allocation.port as u16)
    }
}

/// Vanilla commands the extension sends.
const VANILLA: &[&str] = &[
    "ban", "ban-ip", "clear", "datapack", "defaultgamemode", "deop", "difficulty", "effect", "execute", "gamemode", "gamerule", "give", "item",
    "kick", "kill", "list", "op", "pardon", "pardon-ip", "save-all", "say", "setworldspawn", "spawnpoint", "summon", "teleport", "tell",
    "tellraw", "time", "title", "tp", "weather", "whitelist", "worldborder", "xp", "experience",
];

/// `tp a b` → `minecraft:tp a b`, also after `run` in `execute … run …`.
pub fn namespaced(command: &str) -> String {
    let execute = command.split(' ').next() == Some("execute");
    let mut out = Vec::new();
    let mut next_is_command = true;
    for word in command.split(' ') {
        if next_is_command && VANILLA.contains(&word) {
            out.push(format!("minecraft:{word}"));
        } else {
            out.push(word.to_string());
        }
        // only `execute` has subcommands; anything else (message text) stays as it is
        next_is_command = execute && word == "run";
    }
    out.join(" ")
}

/// [`Ctx::download`] without a context (for background jobs). `ignored`: the files hidden from the
/// user this is for; Wings refuses those.
pub async fn download_file(
    state: &State,
    server: &Server,
    ignored: &[compact_str::CompactString],
    path: &str,
    max: u64,
) -> anyhow::Result<Option<Vec<u8>>> {
    use futures_util::StreamExt;
    #[derive(serde::Serialize)]
    struct FileDownloadJwt<'a> {
        #[serde(flatten)]
        base: shared::jwt::BasePayload,
        file_path: String,
        ignored_files: &'a [compact_str::CompactString],
        server_uuid: uuid::Uuid,
        unique_id: uuid::Uuid,
    }
    let node = server.node.fetch_cached(&state.database).await?;
    let now = chrono::Utc::now().timestamp();
    let token = node
        .create_jwt(
            &state.database,
            &state.jwt,
            &FileDownloadJwt {
                base: shared::jwt::BasePayload {
                    scope: "file-download".into(),
                    issuer: "panel".into(),
                    subject: None,
                    audience: Vec::new(),
                    expiration_time: Some(now + 300),
                    not_before: None,
                    issued_at: Some(now),
                    jwt_id: uuid::Uuid::new_v4().to_string().into(),
                },
                file_path: format!("/{}", path.trim_start_matches('/')),
                ignored_files: ignored,
                server_uuid: server.uuid,
                unique_id: uuid::Uuid::new_v4(),
            },
        )
        .await?;
    let mut url = node.url("/download/file");
    url.set_query(Some(&format!("token={}&archive_format=tar", urlencoding::encode(&token))));
    // the URL carries the token: it stays out of every error
    let resp = state.client.get(url).timeout(Duration::from_secs(120)).send().await.map_err(reqwest::Error::without_url)?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let resp = resp.error_for_status().map_err(reqwest::Error::without_url)?;
    if resp.content_length().is_some_and(|l| l > max) {
        anyhow::bail!("{path} is larger than {} MiB", max / 1024 / 1024);
    }
    let mut out = Vec::new();
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(reqwest::Error::without_url)?;
        if (out.len() + chunk.len()) as u64 > max {
            anyhow::bail!("{path} is larger than {} MiB", max / 1024 / 1024);
        }
        out.extend_from_slice(&chunk);
    }
    Ok(Some(out))
}

#[cfg(test)]
mod tests {
    #[test]
    fn namespaces_vanilla_commands() {
        assert_eq!(super::namespaced("gamemode creative Steve"), "minecraft:gamemode creative Steve");
        assert_eq!(
            super::namespaced("execute in minecraft:the_nether run tp Steve 1 2 3"),
            "minecraft:execute in minecraft:the_nether run minecraft:tp Steve 1 2 3"
        );
        assert_eq!(super::namespaced("tellraw @a {\"text\":\"run time\"}"), "minecraft:tellraw @a {\"text\":\"run time\"}");
        assert_eq!(super::namespaced("tellraw @a {\"text\":\"we run time out\"}"), "minecraft:tellraw @a {\"text\":\"we run time out\"}");
        assert_eq!(super::namespaced("minecraft:kill Steve"), "minecraft:kill Steve");
        assert_eq!(super::namespaced("customplugincmd x"), "customplugincmd x");
    }
}
