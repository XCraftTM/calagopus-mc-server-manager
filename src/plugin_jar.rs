//! The helper plugin ships inside the extension and is written into the server's `plugins/` folder on
//! request. One jar runs on Spigot/Paper (and forks, incl. Folia) and on Velocity. Modded servers get
//! the helper mod instead, one jar per loader and Minecraft line (mods are built against one version),
//! written into `mods/`.

use crate::{
    ctx::Ctx,
    detect::{PluginPlatform, ServerInfo},
    mc::fs::ServerFs,
};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const FILE_NAME: &str = "CalagopusMcManager.jar";
static JAR: &[u8] = include_bytes!("assets/CalagopusMcManager.jar");

/// SHA-256 of the bundled jar (the plugin reports the hash of the jar it runs from).
pub fn sha256() -> &'static str {
    use sha2::Digest;
    static HASH: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| hex::encode(sha2::Sha256::digest(JAR)));
    &HASH
}

pub struct ModJar {
    /// `fabric` (also Quilt), `forge`, `neoforge`
    pub platform: &'static str,
    /// Minecraft line, `26.1`
    pub minecraft: &'static str,
    pub bytes: &'static [u8],
}

mod bundled {
    use super::ModJar;
    include!("assets/mods/mods.rs");
}

fn platform_name(p: &PluginPlatform) -> Option<&'static str> {
    Some(match p {
        PluginPlatform::Fabric => "fabric",
        PluginPlatform::Forge => "forge",
        PluginPlatform::NeoForge => "neoforge",
        _ => return None,
    })
}

/// `26.1.2` → `26.1`
pub fn minecraft_line(version: &str) -> String {
    version.split('.').take(2).collect::<Vec<_>>().join(".")
}

/// The helper mod for this loader and Minecraft version, if one is bundled.
pub fn mod_jar(platform: &PluginPlatform, minecraft: Option<&str>) -> Option<&'static ModJar> {
    let name = platform_name(platform)?;
    let line = minecraft_line(minecraft?);
    bundled::MODS.iter().find(|m| m.platform == name && m.minecraft == line)
}

/// Lines a loader has a helper mod for (for messages).
pub fn mod_lines(platform: &PluginPlatform) -> Vec<&'static str> {
    let Some(name) = platform_name(platform) else { return Vec::new() };
    bundled::MODS.iter().filter(|m| m.platform == name).map(|m| m.minecraft).collect()
}

/// What this server would get: (file name, bytes, SHA-256).
pub fn bundled_for(info: &ServerInfo) -> Option<(String, &'static [u8], String)> {
    use sha2::Digest;
    if info.plugin_platform.is_mod() {
        let m = mod_jar(&info.plugin_platform, info.minecraft_version.as_deref())?;
        Some((format!("CalagopusMcManager-{}.jar", m.platform), m.bytes, hex::encode(sha2::Sha256::digest(m.bytes))))
    } else if info.plugin_platform != PluginPlatform::None {
        Some((FILE_NAME.to_string(), JAR, sha256().to_string()))
    } else {
        None
    }
}

pub async fn install(ctx: &Ctx, info: &ServerInfo) -> anyhow::Result<String> {
    if info.plugin_platform == PluginPlatform::None {
        anyhow::bail!(
            "the helper runs on Spigot, Paper (and forks), Velocity, Fabric, Quilt, Forge and NeoForge; this server runs {}",
            info.software.as_deref().unwrap_or("unknown software")
        );
    }
    let Some((file, bytes, _)) = bundled_for(info) else {
        anyhow::bail!(
            "there is no helper mod for Minecraft {} yet (available: {})",
            info.minecraft_version.as_deref().unwrap_or("?"),
            mod_lines(&info.plugin_platform).join(", ")
        );
    };
    let folder = if info.plugin_platform.is_mod() { "mods" } else { "plugins" };
    let fs: &dyn ServerFs = &ctx.fs;
    ctx.fs.create_dir(folder).await?;
    // remove older copies under other names
    if let Some(entries) = fs.list(folder).await? {
        let old: Vec<String> = entries
            .into_iter()
            .filter(|e| !e.directory && e.name.starts_with("CalagopusMcManager") && e.name.ends_with(".jar") && e.name != file)
            .map(|e| e.name)
            .collect();
        if !old.is_empty() {
            let _ = fs.delete(folder, &old).await;
        }
    }
    let path = format!("{folder}/{file}");
    ctx.fs.write(&path, bytes.to_vec()).await?;
    Ok(path)
}

/// SHA-256 of the helper jar on disk (plugins/ or mods/), to tell "update installed, restart"
/// apart from "update available" while the server still runs the old one.
pub async fn installed_sha256(ctx: &Ctx, info: &ServerInfo) -> Option<String> {
    let folder = if info.plugin_platform.is_mod() { "mods" } else { "plugins" };
    let fs: &dyn ServerFs = &ctx.fs;
    let entries = fs.list(folder).await.ok().flatten()?;
    let jar = entries.into_iter().find(|e| !e.directory && e.name.starts_with("CalagopusMcManager") && e.name.ends_with(".jar"))?;
    let path = format!("{folder}/{}", jar.name);
    fs.fingerprints(std::slice::from_ref(&path), "sha256").await.ok()?.remove(&path)
}
