//! Game assets: the vanilla client jar for a Minecraft version, optionally overlaid with the server's
//! resource pack (`resource-pack=` in server.properties), the same way the client stacks a server
//! pack on top of the vanilla one.

use parking_lot::Mutex;
use std::{
    collections::HashMap,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock},
};

const VERSION_MANIFEST: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const MAX_FILE: u64 = 32 * 1024 * 1024;
const PACK_CACHE_MAX: usize = 128;
const JAR_CACHE_MAX: usize = 32;
/// How long a server resource pack without a declared SHA-1 is cached before checking again.
const UNHASHED_PACK_TTL: std::time::Duration = std::time::Duration::from_secs(3600);

pub struct ZipSource {
    path: PathBuf,
    pool: Mutex<Vec<zip::ZipArchive<std::fs::File>>>,
    /// Entry names (for listings such as "all item models").
    names: Vec<String>,
    name_set: std::collections::HashSet<String>,
    prefix: String,
}

impl ZipSource {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        let archive = zip::ZipArchive::new(std::fs::File::open(path)?)?;
        let names: Vec<String> = archive.file_names().map(str::to_string).collect();
        let name_set: std::collections::HashSet<String> = names.iter().cloned().collect();
        let prefix = find_prefix(&names);
        Ok(Self { path: path.to_path_buf(), pool: Mutex::new(vec![archive]), names, name_set, prefix })
    }

    pub fn read(&self, name: &str) -> Option<Vec<u8>> {
        if !self.name_set.contains(name) {
            return None;
        }
        let mut archive = match self.pool.lock().pop() {
            Some(a) => a,
            None => zip::ZipArchive::new(std::fs::File::open(&self.path).ok()?).ok()?,
        };
        let out = {
            let f = archive.by_name(name).ok()?;
            let cap = (f.size() as usize).min(1024 * 1024);
            let mut buf = Vec::with_capacity(cap);
            f.take(MAX_FILE + 1).read_to_end(&mut buf).ok()?;
            if buf.len() as u64 > MAX_FILE { None } else { Some(buf) }
        };
        let mut pool = self.pool.lock();
        if pool.len() < 8 {
            pool.push(archive);
        }
        out
    }

    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// Where a resource pack keeps `assets/` and `pack.mcmeta` (see [`find_prefix`]).
    pub fn pack_prefix(&self) -> String {
        self.prefix.clone()
    }
}

/// The root, or the single sub folder of a zip made from a folder.
fn find_prefix(names: &[String]) -> String {
    names
        .iter()
        .filter_map(|n| {
            n.find("assets/")
                .map(|i| n[..i].to_string())
                .or_else(|| n.strip_suffix("pack.mcmeta").map(str::to_string))
        })
        .filter(|p| p.is_empty() || p.ends_with('/'))
        .min_by_key(|p| p.len())
        .unwrap_or_default()
}

/// A stack of sources; earlier sources win.
#[derive(Clone)]
pub struct AssetStack {
    pub version: String,
    pub sources: Vec<Arc<ZipSource>>,
    /// Some resource packs nest everything in a sub folder (zip of a folder); prefix per source.
    pub prefixes: Vec<String>,
}

impl AssetStack {
    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.read_file(path).or_else(|| super::sprites::legacy_sprite(self, path))
    }

    fn read_file(&self, path: &str) -> Option<Vec<u8>> {
        for (src, prefix) in self.sources.iter().zip(&self.prefixes) {
            if let Some(b) = src.read(&format!("{prefix}{path}")) {
                return Some(b);
            }
        }
        None
    }

    pub fn read_json(&self, path: &str) -> Option<serde_json::Value> {
        serde_json::from_slice(&self.read(path)?).ok()
    }

    /// Asset namespaces present in any source (`minecraft`, mod ids, …).
    pub fn namespaces(&self) -> Vec<String> {
        let mut out = std::collections::BTreeSet::new();
        for (src, prefix) in self.sources.iter().zip(&self.prefixes) {
            let base = format!("{prefix}assets/");
            for n in &src.names {
                if let Some(rest) = n.strip_prefix(&base)
                    && let Some((ns, _)) = rest.split_once('/')
                    && !ns.is_empty()
                {
                    out.insert(ns.to_string());
                }
            }
        }
        out.into_iter().collect()
    }

    /// Every `assets/<ns>/lang/en_us.json` merged; higher sources win.
    pub fn lang(&self) -> serde_json::Map<String, serde_json::Value> {
        let mut out = serde_json::Map::new();
        for (src, prefix) in self.sources.iter().zip(&self.prefixes).rev() {
            let base = format!("{prefix}assets/");
            for n in &src.names {
                let Some(rest) = n.strip_prefix(&base) else { continue };
                if !rest.ends_with("/lang/en_us.json") || rest.matches('/').count() != 2 {
                    continue;
                }
                if let Some(bytes) = src.read(n)
                    && let Ok(serde_json::Value::Object(map)) = serde_json::from_slice::<serde_json::Value>(&bytes)
                {
                    out.extend(map);
                }
            }
        }
        out
    }

    /// Entry names below `dir` across all sources (deduplicated, without the source prefix).
    pub fn list(&self, dir: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for (src, prefix) in self.sources.iter().zip(&self.prefixes) {
            let full = format!("{prefix}{dir}");
            for n in &src.names {
                if let Some(rest) = n.strip_prefix(&full)
                    && !rest.is_empty()
                    && !rest.ends_with('/')
                    && seen.insert(rest.to_string())
                {
                    out.push(rest.to_string());
                }
            }
        }
        out.sort();
        out
    }
}

pub struct AssetManager {
    pub cache_dir: PathBuf,
    client: reqwest::Client,
    env: Arc<shared::env::Env>,
    jars: Mutex<HashMap<String, Arc<ZipSource>>>,
    packs: Mutex<HashMap<String, Arc<ZipSource>>>,
    download_locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
}

static MANAGER: LazyLock<Mutex<Option<Arc<AssetManager>>>> = LazyLock::new(|| Mutex::new(None));

impl AssetManager {
    pub fn new(cache_dir: PathBuf, client: reqwest::Client, env: Arc<shared::env::Env>) -> Self {
        Self {
            cache_dir,
            client,
            env,
            jars: Mutex::new(HashMap::new()),
            packs: Mutex::new(HashMap::new()),
            download_locks: Mutex::new(HashMap::new()),
        }
    }

    /// The process-wide manager (created on first use).
    pub fn global(cache_dir: &Path, client: &reqwest::Client, env: &Arc<shared::env::Env>) -> Arc<AssetManager> {
        let mut m = MANAGER.lock();
        if let Some(existing) = m.as_ref()
            && existing.cache_dir == cache_dir
        {
            return existing.clone();
        }
        let created = Arc::new(AssetManager::new(cache_dir.to_path_buf(), client.clone(), Arc::clone(env)));
        *m = Some(created.clone());
        created
    }

    fn lock_for(&self, key: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut locks = self.download_locks.lock();
        if locks.len() > 256 {
            locks.retain(|_, v| Arc::strong_count(v) > 1);
        }
        locks.entry(key.to_string()).or_default().clone()
    }

    async fn download_req(&self, req: reqwest::RequestBuilder, dest: &Path, max_size: u64, verify_zip: bool, timeout: std::time::Duration) -> anyhow::Result<()> {
        use futures_util::StreamExt;
        use tokio::io::AsyncWriteExt;

        if let Some(parent) = dest.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let tmp = dest.with_extension(format!("part-{}", rand::random::<u32>()));
        let work = async {
            let resp = req.send().await?.error_for_status().map_err(|e| e.without_url())?;
            if let Some(len) = resp.content_length()
                && len > max_size
            {
                anyhow::bail!("download is larger than {} MiB", max_size / 1024 / 1024);
            }
            let mut file = tokio::fs::File::create(&tmp).await?;
            let mut stream = resp.bytes_stream();
            let mut total = 0u64;
            let mut magic = [0u8; 4];
            let mut magic_len = 0usize;
            while let Some(chunk) = stream.next().await {
                let chunk = chunk?;
                if magic_len < 4 {
                    let take = (4 - magic_len).min(chunk.len());
                    magic[magic_len..magic_len + take].copy_from_slice(&chunk[..take]);
                    magic_len += take;
                }
                total += chunk.len() as u64;
                if total > max_size {
                    anyhow::bail!("download is larger than {} MiB", max_size / 1024 / 1024);
                }
                file.write_all(&chunk).await?;
            }
            if verify_zip && (magic_len < 4 || !matches!(&magic, b"PK\x03\x04" | b"PK\x05\x06")) {
                anyhow::bail!("downloaded file is not a zip archive");
            }
            file.flush().await?;
            drop(file);
            if verify_zip {
                let p = tmp.clone();
                tokio::task::spawn_blocking(move || ZipSource::open(&p)).await??;
            }
            tokio::fs::rename(&tmp, dest).await?;
            anyhow::Ok(())
        };
        let res = match tokio::time::timeout(timeout, work).await {
            Ok(r) => r,
            Err(_) => Err(anyhow::anyhow!("download timed out")),
        };
        if res.is_err() {
            let _ = tokio::fs::remove_file(&tmp).await;
        }
        res
    }

    async fn download(&self, url: &str, dest: &Path, max_size: u64) -> anyhow::Result<()> {
        let req = self.client.get(url);
        self.download_req(req, dest, max_size, true, std::time::Duration::from_secs(180)).await
    }

    async fn download_outbound(&self, url: &str, dest: &Path, max_size: u64) -> anyhow::Result<()> {
        let parsed = reqwest::Url::parse(url).map_err(|_| anyhow::anyhow!("invalid url"))?;
        if !matches!(parsed.scheme(), "http" | "https") {
            anyhow::bail!("url must be http(s)");
        }
        let req = shared::net::outbound_request(&self.env, reqwest::Method::GET, parsed)?;
        self.download_req(req, dest, max_size, true, std::time::Duration::from_secs(60)).await
    }

    /// Path of the vanilla client jar for `version`, downloading it on first use.
    pub async fn client_jar(&self, version: &str) -> anyhow::Result<Arc<ZipSource>> {
        if !version.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ')) || version.is_empty() {
            anyhow::bail!("invalid minecraft version");
        }
        if let Some(j) = self.jars.lock().get(version) {
            return Ok(j.clone());
        }
        let lock = self.lock_for(&format!("jar:{version}"));
        let _guard = lock.lock().await;
        if let Some(j) = self.jars.lock().get(version) {
            return Ok(j.clone());
        }

        let path = self.cache_dir.join("client").join(format!("{version}.jar"));
        if tokio::fs::metadata(&path).await.is_err() {
            let manifest: serde_json::Value = self.client.get(VERSION_MANIFEST).send().await?.error_for_status()?.json().await?;
            let entry = manifest["versions"]
                .as_array()
                .and_then(|v| v.iter().find(|e| e["id"].as_str() == Some(version)))
                .ok_or_else(|| anyhow::anyhow!("minecraft version {version} not found in the Mojang version manifest"))?;
            let url = entry["url"].as_str().ok_or_else(|| anyhow::anyhow!("version entry has no url"))?;
            let meta: serde_json::Value = self.client.get(url).send().await?.error_for_status()?.json().await?;
            let jar = meta["downloads"]["client"]["url"]
                .as_str()
                .ok_or_else(|| anyhow::anyhow!("version {version} has no client download"))?;
            tracing::info!(version, "downloading minecraft client jar for assets");
            self.download(jar, &path, 512 * 1024 * 1024).await?;
        }
        let p = path.clone();
        let source = Arc::new(tokio::task::spawn_blocking(move || ZipSource::open(&p)).await??);
        let mut jars = self.jars.lock();
        if jars.len() >= JAR_CACHE_MAX {
            jars.clear();
        }
        jars.insert(version.to_string(), source.clone());
        Ok(source)
    }

    /// Server resource pack, cached by URL (+ sha1 if the server declares one).
    pub async fn resource_pack(&self, url: &str, sha1: Option<&str>, max_mb: u64) -> anyhow::Result<Arc<ZipSource>> {
        let (key, path) = self.resource_pack_file(url, sha1, max_mb).await?;
        if let Some(p) = self.packs.lock().get(&key) {
            return Ok(p.clone());
        }
        let source = Arc::new(tokio::task::spawn_blocking(move || ZipSource::open(&path)).await??);
        self.cache_pack(&key, source.clone());
        Ok(source)
    }

    /// The downloaded server resource pack on disk (and its cache key).
    pub async fn resource_pack_file(&self, url: &str, sha1: Option<&str>, max_mb: u64) -> anyhow::Result<(String, std::path::PathBuf)> {
        use sha2::Digest;
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            anyhow::bail!("resource pack url must be http(s)");
        }
        let key = hex::encode(sha2::Sha256::digest(format!("{url}#{}", sha1.unwrap_or_default())));
        let path = self.cache_dir.join("packs").join(format!("{key}.zip"));
        let lock = self.lock_for(&format!("pack:{key}"));
        let _guard = lock.lock().await;
        let stale = match tokio::fs::metadata(&path).await {
            Err(_) => true,
            Ok(meta) => sha1.is_none() && meta.modified().ok().and_then(|m| m.elapsed().ok()).is_some_and(|age| age > UNHASHED_PACK_TTL),
        };
        if stale {
            tracing::info!(url, "downloading server resource pack");
            let had_file = tokio::fs::metadata(&path).await.is_ok();
            match self.download_outbound(url, &path, max_mb * 1024 * 1024).await {
                Ok(()) => {
                    self.packs.lock().remove(&key);
                }
                Err(e) if had_file => {
                    tracing::warn!(url, "refreshing server resource pack failed, keeping cached copy: {e:#}");
                }
                Err(e) => return Err(e),
            }
        }
        Ok((key, path))
    }

    /// A version to preview packs with outside a server: the newest client jar already downloaded,
    /// else Mojang's latest release.
    pub async fn preview_version(&self) -> anyhow::Result<String> {
        let mut best: Option<(Vec<u64>, String)> = None;
        if let Ok(mut rd) = tokio::fs::read_dir(self.cache_dir.join("client")).await {
            while let Ok(Some(e)) = rd.next_entry().await {
                let name = e.file_name().to_string_lossy().to_string();
                let Some(v) = name.strip_suffix(".jar") else { continue };
                // releases only ("1.21.11", "26.3"), compared numerically
                let Some(key) = v.split('.').map(|p| p.parse::<u64>().ok()).collect::<Option<Vec<_>>>() else { continue };
                if best.as_ref().is_none_or(|(k, _)| key > *k) {
                    best = Some((key, v.to_string()));
                }
            }
        }
        if let Some((_, v)) = best {
            return Ok(v);
        }
        let manifest: serde_json::Value = self.client.get(VERSION_MANIFEST).send().await?.error_for_status()?.json().await?;
        manifest["latest"]["release"].as_str().map(str::to_string).ok_or_else(|| anyhow::anyhow!("no latest release in the version manifest"))
    }

    /// An opened pack by key (texture packs: `tp:<sha256>`).
    pub fn cached_pack(&self, key: &str) -> Option<Arc<ZipSource>> {
        self.packs.lock().get(key).cloned()
    }

    pub fn cache_pack(&self, key: &str, source: Arc<ZipSource>) {
        let mut packs = self.packs.lock();
        if packs.len() >= PACK_CACHE_MAX && !packs.contains_key(key) {
            packs.clear();
        }
        packs.insert(key.to_string(), source);
    }

    pub fn clear_cached_packs(&self) {
        self.packs.lock().clear();
        self.jars.lock().clear();
    }

    pub fn forget_pack(&self, key: &str) {
        self.packs.lock().remove(key);
    }

    /// Vanilla assets for `version`, with the server pack on top when given and `layers` (the
    /// viewer's texture packs, top first) between the two, like client packs below a server pack.
    pub async fn stack(
        &self,
        version: &str,
        pack: Option<(&str, Option<&str>)>,
        max_pack_mb: u64,
        layers: Vec<Arc<ZipSource>>,
        mods: Vec<Arc<ZipSource>>,
    ) -> anyhow::Result<AssetStack> {
        let vanilla = self.client_jar(version).await?;
        let mut sources = Vec::new();
        let mut prefixes = Vec::new();
        if let Some((url, sha1)) = pack {
            match self.resource_pack(url, sha1, max_pack_mb).await {
                Ok(p) => {
                    prefixes.push(p.pack_prefix());
                    sources.push(p);
                }
                Err(e) => tracing::warn!(url, "could not load server resource pack: {e:#}"),
            }
        }
        for layer in layers {
            prefixes.push(layer.pack_prefix());
            sources.push(layer);
        }
        // mods' own assets, below every resource pack (jars keep `assets/` at the root)
        for m in mods {
            prefixes.push(String::new());
            sources.push(m);
        }
        // packs for several versions keep files per version in overlay folders (1.20.2+): the
        // ones for this game's pack format sit above their pack, the last listed on top
        let format = game_pack_format(&vanilla);
        let mut layered_sources = Vec::new();
        let mut layered_prefixes = Vec::new();
        for (src, prefix) in sources.into_iter().zip(prefixes) {
            if let Some(format) = format {
                for dir in active_overlays(&src, &prefix, format).into_iter().rev() {
                    layered_sources.push(src.clone());
                    layered_prefixes.push(format!("{prefix}{dir}/"));
                }
            }
            layered_sources.push(src);
            layered_prefixes.push(prefix);
        }
        layered_sources.push(vanilla);
        layered_prefixes.push(String::new());
        Ok(AssetStack { version: version.to_string(), sources: layered_sources, prefixes: layered_prefixes })
    }
}

/// A resource pack format: `(major, minor)` (formats had no minor part before 1.21.9).
pub type PackFormat = (u32, u32);

/// The resource pack format of the game, from the client jar's `version.json`
/// (`pack_version`: a number, `{resource}` or `{resource_major, resource_minor}`).
pub fn game_pack_format(vanilla: &ZipSource) -> Option<PackFormat> {
    let v: serde_json::Value = serde_json::from_slice(&vanilla.read("version.json")?).ok()?;
    let p = v.get("pack_version")?;
    let n = |x: &serde_json::Value| x.as_u64().map(|n| n as u32);
    if let Some(major) = p.get("resource_major").and_then(n) {
        return Some((major, p.get("resource_minor").and_then(n).unwrap_or(0)));
    }
    p.get("resource").and_then(n).or_else(|| n(p)).map(|f| (f, 0))
}

/// A format bound of an overlay: `n` or `[major, minor]`; a plain upper bound takes every minor.
fn format_bound(v: &serde_json::Value, upper: bool) -> Option<PackFormat> {
    if let Some(n) = v.as_u64() {
        return Some((n as u32, if upper { u32::MAX } else { 0 }));
    }
    let a = v.as_array()?;
    Some((a.first()?.as_u64()? as u32, a.get(1).and_then(|m| m.as_u64()).map(|m| m as u32).unwrap_or(if upper { u32::MAX } else { 0 })))
}

/// Whether an overlay entry applies to `format`: `formats` (a number, `[min, max]` or
/// `{min_inclusive, max_inclusive}`) or, since 1.21.9, `min_format` / `max_format`.
fn overlay_applies(entry: &serde_json::Value, format: PackFormat) -> bool {
    let range = if let Some(f) = entry.get("formats") {
        match f {
            serde_json::Value::Number(_) => format_bound(f, false).zip(format_bound(f, true)),
            serde_json::Value::Array(a) if a.len() == 2 => format_bound(&a[0], false).zip(format_bound(&a[1], true)),
            serde_json::Value::Object(o) => o.get("min_inclusive").and_then(|m| format_bound(m, false)).zip(o.get("max_inclusive").and_then(|m| format_bound(m, true))),
            _ => None,
        }
    } else {
        entry.get("min_format").and_then(|m| format_bound(m, false)).zip(entry.get("max_format").and_then(|m| format_bound(m, true)))
    };
    range.is_some_and(|(min, max)| min <= format && format <= max)
}

/// The overlay folders of a pack that apply to `format`, in the pack's order (later ones on top).
pub fn active_overlays(src: &ZipSource, prefix: &str, format: PackFormat) -> Vec<String> {
    let Some(meta) = src.read(&format!("{prefix}pack.mcmeta")).and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) else {
        return Vec::new();
    };
    meta.pointer("/overlays/entries")
        .and_then(|e| e.as_array())
        .into_iter()
        .flatten()
        .filter(|e| overlay_applies(e, format))
        .filter_map(|e| e.get("directory").and_then(|d| d.as_str()))
        .filter(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-' | '.' | '/')) && !d.contains(".."))
        .map(|d| d.trim_end_matches('/').to_string())
        .collect()
}

/// Content type for an asset path (only what the frontend needs).
pub fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next() {
        Some("png") => "image/png",
        Some("json") | Some("mcmeta") => "application/json",
        Some("ogg") => "audio/ogg",
        _ => "application/octet-stream",
    }
}

/// Only these asset folders are served to the browser.
pub fn is_servable(path: &str) -> bool {
    let ok_chars = path
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/'));
    ok_chars
        && !path.contains("..")
        && path.starts_with("assets/")
        && (path.contains("/textures/")
            || path.contains("/models/")
            || path.contains("/items/")
            || path.contains("/blockstates/")
            || path.contains("/lang/")
            || path.contains("/font/")
            || path.contains("/atlases/")
            || path.contains("/equipment/"))
}

#[cfg(test)]
mod overlay_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn overlay_ranges() {
        assert!(overlay_applies(&json!({ "formats": 46 }), (46, 0)));
        assert!(overlay_applies(&json!({ "formats": [34, 46] }), (42, 0)));
        assert!(!overlay_applies(&json!({ "formats": [34, 46] }), (55, 0)));
        assert!(overlay_applies(&json!({ "formats": { "min_inclusive": 18, "max_inclusive": 32 } }), (22, 0)));
        assert!(overlay_applies(&json!({ "min_format": 69, "max_format": [84, 0] }), (84, 0)));
        assert!(!overlay_applies(&json!({ "min_format": 69, "max_format": [84, 0] }), (84, 1)));
        assert!(overlay_applies(&json!({ "min_format": [75, 0], "max_format": 999 }), (84, 0)));
        assert!(!overlay_applies(&json!({ "directory": "x" }), (84, 0)));
    }
}
