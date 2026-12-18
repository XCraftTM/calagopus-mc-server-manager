//! Textures, models and translations inside the server's mods (`assets/<modid>/…` in the jars), as
//! asset layers between the viewer's texture packs and vanilla, like the game stacks them.
//!
//! Jars are fetched once in the background through Wings' download endpoint and kept by SHA-256 in
//! the cache directory; jars without assets only leave a marker.

use crate::{
    ctx::Ctx,
    mc::{
        assets::{AssetManager, ZipSource},
        fs::{self, ServerFs},
    },
};
use parking_lot::Mutex;
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, LazyLock},
    time::{Duration, Instant},
};

const MAX_JAR: u64 = 256 * 1024 * 1024;
const TTL: Duration = Duration::from_secs(60);

type Entry = (Instant, Vec<Arc<ZipSource>>);
static SOURCES: LazyLock<Mutex<HashMap<uuid::Uuid, Entry>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
/// Jars being fetched (by SHA-256), so a burst of asset requests starts each download once.
static FETCHING: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

fn dir(ctx: &Ctx) -> PathBuf {
    ctx.settings.cache_dir().join("mod-assets")
}

/// Asset layers of the server's enabled mods (empty on servers without mods).
pub async fn sources(ctx: &Ctx) -> Vec<Arc<ZipSource>> {
    let fresh = || SOURCES.lock().get(&ctx.uuid()).filter(|(at, _)| at.elapsed() < TTL).map(|(_, s)| s.clone());
    if let Some(s) = fresh() {
        return s;
    }
    // one listing and hashing per server at a time: a page asks for many textures at once
    static LOADING: LazyLock<Mutex<HashMap<uuid::Uuid, Arc<tokio::sync::Mutex<()>>>>> = LazyLock::new(Default::default);
    let lock = LOADING.lock().entry(ctx.uuid()).or_default().clone();
    let _guard = lock.lock().await;
    if let Some(s) = fresh() {
        return s;
    }
    let sources = load(ctx).await.unwrap_or_else(|e| {
        tracing::debug!("mod assets: {e:#}");
        Vec::new()
    });
    SOURCES.lock().insert(ctx.uuid(), (Instant::now(), sources.clone()));
    sources
}

async fn load(ctx: &Ctx) -> anyhow::Result<Vec<Arc<ZipSource>>> {
    let info = ctx.info(false).await?;
    if super::mod_loaders(info.software.as_deref().unwrap_or_default()).is_none() {
        return Ok(Vec::new());
    }
    let target = super::target(ctx, false).await?;
    let Some(kt) = target.kinds.iter().find(|k| k.kind == super::Kind::Mod) else { return Ok(Vec::new()) };
    // kept per server for every user, and only textures and models leave it
    let shared = ctx.shared_fs();
    let fs: &dyn ServerFs = &shared;
    let mut entries: Vec<_> =
        fs.list(&kt.folder).await?.unwrap_or_default().into_iter().filter(|e| !e.directory && e.name.to_lowercase().ends_with(".jar")).collect();
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    let paths: Vec<String> = entries.iter().map(|e| fs::join(&[&kt.folder, &e.name])).collect();
    let hashes = fs.fingerprints(&paths, "sha256").await?;

    let cache = dir(ctx);
    let manager = AssetManager::global(&ctx.settings.cache_dir(), &ctx.state.client, &ctx.state.env);
    let mut out = Vec::new();
    let mut missing = Vec::new();
    for path in &paths {
        let Some(sha) = hashes.get(path) else { continue };
        let key = format!("mod:{sha}");
        if let Some(s) = manager.cached_pack(&key) {
            out.push(s);
            continue;
        }
        let jar = cache.join(format!("{sha}.jar"));
        if tokio::fs::metadata(&jar).await.is_ok() {
            let opened = tokio::task::spawn_blocking(move || ZipSource::open(&jar)).await?;
            match opened {
                Ok(s) => {
                    let s = Arc::new(s);
                    manager.cache_pack(&key, s.clone());
                    out.push(s);
                }
                Err(e) => tracing::debug!("mod assets: {sha}: {e:#}"),
            }
        } else if tokio::fs::metadata(cache.join(format!("{sha}.none"))).await.is_err() {
            missing.push((path.clone(), sha.clone()));
        }
    }
    if !missing.is_empty() {
        fetch_in_background(ctx, missing, cache);
    }
    Ok(out)
}

fn fetch_in_background(ctx: &Ctx, missing: Vec<(String, String)>, cache: PathBuf) {
    let missing: Vec<(String, String)> = {
        let mut busy = FETCHING.lock();
        missing.into_iter().filter(|(_, sha)| busy.insert(sha.clone())).collect()
    };
    if missing.is_empty() {
        return;
    }
    let state = ctx.state.clone();
    let server = ctx.server.clone();
    let uuid = ctx.uuid();
    tokio::spawn(async move {
        let _ = tokio::fs::create_dir_all(&cache).await;
        let mut fetched = false;
        // one at a time: modpacks have hundreds of jars and the node serves the game too
        for (path, sha) in missing {
            let result = crate::ctx::download_file(&state, &server, &[], &path, MAX_JAR).await;
            match result {
                Ok(Some(bytes)) => {
                    let has_assets = tokio::task::spawn_blocking(move || {
                        let names = zip::ZipArchive::new(std::io::Cursor::new(&bytes[..]))
                            .map(|z| z.file_names().any(|n| n.starts_with("assets/") && !n.starts_with("assets/minecraft/lang/")))
                            .unwrap_or(false);
                        (names, bytes)
                    })
                    .await;
                    if let Ok((true, bytes)) = has_assets {
                        let tmp = cache.join(format!("{sha}.tmp"));
                        if tokio::fs::write(&tmp, &bytes).await.is_ok() {
                            let _ = tokio::fs::rename(&tmp, cache.join(format!("{sha}.jar"))).await;
                            fetched = true;
                        }
                    } else {
                        let _ = tokio::fs::write(cache.join(format!("{sha}.none")), b"").await;
                    }
                }
                Ok(None) => {}
                Err(e) => tracing::debug!("mod assets: downloading {path}: {e:#}"),
            }
            FETCHING.lock().remove(&sha);
        }
        if fetched {
            // the next asset request builds the stack with them
            SOURCES.lock().remove(&uuid);
        }
    });
}
