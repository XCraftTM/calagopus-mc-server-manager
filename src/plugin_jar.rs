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
    /// The Minecraft version it was built against
    pub minecraft: &'static str,
    /// The Minecraft versions it serves (inclusive)
    pub min: &'static str,
    pub max: &'static str,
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

/// `1.20.4` → [1, 20, 4] (snapshots and suffixes count as the release before them)
pub(crate) fn version_key(version: &str) -> [u32; 3] {
    let mut out = [0; 3];
    for (i, part) in version.split(['.', '-', ' ', '+']).take(3).enumerate() {
        match part.parse() {
            Ok(n) => out[i] = n,
            Err(_) => break,
        }
    }
    out
}

/// The helper mod for this loader and Minecraft version, if one is bundled.
pub fn mod_jar(platform: &PluginPlatform, minecraft: Option<&str>) -> Option<&'static ModJar> {
    let mut name = platform_name(platform)?;
    let v = version_key(minecraft?);
    // NeoForge for 1.20.1 is the Forge fork it started as and runs Forge's mods
    if name == "neoforge" && v < version_key("1.20.2") {
        name = "forge";
    }
    bundled::MODS.iter().find(|m| m.platform == name && version_key(m.min) <= v && v <= version_key(m.max))
}

/// The versions a loader has a helper mod for (for messages): `1.20.3–1.20.4`, `1.21.11`.
pub fn mod_lines(platform: &PluginPlatform) -> Vec<String> {
    let Some(name) = platform_name(platform) else { return Vec::new() };
    bundled::MODS
        .iter()
        .filter(|m| m.platform == name)
        .map(|m| if m.min == m.max { m.min.to_string() } else { format!("{}–{}", m.min, m.max) })
        .collect()
}

/// What this server would get: (file name, bytes, SHA-256).
pub fn bundled_for(info: &ServerInfo) -> Option<(String, &'static [u8], String)> {
    use sha2::Digest;
    if info.plugin_platform.is_mod() {
        let m = mod_jar(&info.plugin_platform, info.minecraft_version.as_deref())?;
        Some((format!("CalagopusMcManager-{}-{}.jar", m.platform, m.minecraft), m.bytes, hex::encode(sha2::Sha256::digest(m.bytes))))
    } else if info.plugin_platform != PluginPlatform::None {
        Some((FILE_NAME.to_string(), JAR, sha256().to_string()))
    } else {
        None
    }
}

pub async fn install(ctx: &Ctx, info: &ServerInfo) -> anyhow::Result<String> {
    if info.plugin_platform == PluginPlatform::None {
        anyhow::bail!(
            "the helper runs on Spigot, Paper (and forks), Velocity, BungeeCord, Waterfall, Fabric, Quilt, Forge and NeoForge; this server runs {}",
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_mod_for_a_version() {
        let pick = |p: PluginPlatform, v: &str| mod_jar(&p, Some(v)).map(|m| m.minecraft);
        assert_eq!(pick(PluginPlatform::Fabric, "1.20.3"), Some("1.20.4"));
        assert_eq!(pick(PluginPlatform::Fabric, "1.21.7"), Some("1.21.8"));
        assert_eq!(pick(PluginPlatform::Fabric, "26.1.1"), Some("26.1.2"));
        assert_eq!(pick(PluginPlatform::Forge, "1.21.7"), Some("1.21.7"));
        assert_eq!(pick(PluginPlatform::Forge, "1.16.5"), Some("1.16.5"));
        assert_eq!(pick(PluginPlatform::NeoForge, "1.20.2"), Some("1.20.2"));
        assert_eq!(pick(PluginPlatform::NeoForge, "1.21"), Some("1.21.1"));
        // no helper mod for these
        assert_eq!(pick(PluginPlatform::Fabric, "1.15.2"), None);
        assert_eq!(pick(PluginPlatform::NeoForge, "1.20.1"), Some("1.20.1"));
        assert_eq!(pick(PluginPlatform::NeoForge, "1.19.2"), Some("1.19.2"));
    }
}
