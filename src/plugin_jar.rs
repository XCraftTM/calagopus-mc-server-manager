//! The helper plugin ships inside the extension and is written into the server's `plugins/` folder on
//! request. One jar runs on Spigot/Paper (and forks, incl. Folia) and on Velocity.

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

pub async fn install(ctx: &Ctx, info: &ServerInfo) -> anyhow::Result<String> {
    if info.plugin_platform == PluginPlatform::None {
        anyhow::bail!(
            "the helper plugin runs on Spigot, Paper (and forks) and Velocity; this server runs {}",
            info.software.as_deref().unwrap_or("unknown software")
        );
    }
    let fs: &dyn ServerFs = &ctx.fs;
    ctx.fs.create_dir("plugins").await?;
    // remove older copies under other names
    if let Some(entries) = fs.list("plugins").await? {
        for e in entries {
            if !e.directory && e.name.starts_with("CalagopusMcManager") && e.name.ends_with(".jar") && e.name != FILE_NAME {
                let _ = ctx
                    .client
                    .post_servers_server_files_delete(
                        ctx.uuid(),
                        &wings_api::servers_server_files_delete::post::RequestBody { root: "/plugins".into(), files: vec![e.name.clone().into()] },
                    )
                    .await;
            }
        }
    }
    let path = format!("plugins/{FILE_NAME}");
    ctx.fs.write(&path, JAR.to_vec()).await?;
    Ok(path)
}
