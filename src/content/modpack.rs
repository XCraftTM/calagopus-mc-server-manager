//! Modpacks: a Modrinth `.mrpack` or a CurseForge pack installed into the server.
//!
//! * `.mrpack`: every file the index marks as needed on servers is downloaded by Wings (only from
//!   the hosts the format allows) and checked against its SHA-1; then `overrides/` and
//!   `server-overrides/` are merged into the server.
//! * CurseForge: the pack's server pack when the author published one (its folders are merged,
//!   without libraries, worlds and logs); else the manifest's files (client-only ones are left
//!   out, files CurseForge won't hand out are listed for a manual download) and `overrides/`.
//!
//! The files a pack put in place are remembered in `.mcmanager/modpack.json`, so an update or
//! another pack removes them first. The mods that were there before the first pack are moved
//! to `.mcmanager/backups`.

use super::{Kind, Store, curseforge, project};
use crate::{
    ctx::Ctx,
    mc::fs::{self, ServerFs},
};
use futures_util::StreamExt;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::HashMap, sync::LazyLock};

const STATE: &str = ".mcmanager/modpack.json";
const WORK: &str = ".mcmanager/imports";
/// Hosts `.mrpack` files may download from (the format's rule).
const MRPACK_HOSTS: &[&str] = &["cdn.modrinth.com", "github.com", "raw.githubusercontent.com", "gitlab.com"];
/// Folders of a server pack that aren't the pack's content.
const SERVER_PACK_SKIP: &[&str] = &["libraries", "versions", "logs", "crash-reports", "world", "world_nether", "world_the_end", "cache", ".fabric", "backups"];

#[derive(Deserialize, Clone, Debug, utoipa::ToSchema)]
pub struct ModpackInstall {
    pub store: Store,
    pub project_id: String,
    pub version_id: Option<String>,
    /// Install although the pack is made for another Minecraft version or loader.
    #[serde(default)]
    pub force: bool,
}

#[derive(Serialize, Clone, Debug, Default, utoipa::ToSchema)]
pub struct ModpackJob {
    /// `downloading`, `reading`, `files`, `overrides`, `done` or `failed`
    pub step: String,
    pub title: String,
    pub version: String,
    pub done: usize,
    pub total: usize,
    pub error: Option<String>,
    pub started: i64,
    pub finished: Option<i64>,
    pub installed: usize,
    /// Client-only files left out.
    pub skipped: usize,
    /// Files to download by hand (name, page).
    pub manual: Vec<(String, String)>,
}

static JOBS: LazyLock<Mutex<HashMap<uuid::Uuid, ModpackJob>>> = LazyLock::new(Default::default);

pub fn job(server: uuid::Uuid) -> Option<ModpackJob> {
    JOBS.lock().get(&server).cloned()
}

fn update(server: uuid::Uuid, f: impl FnOnce(&mut ModpackJob)) {
    if let Some(j) = JOBS.lock().get_mut(&server) {
        f(j);
    }
}

/// The pack installed now (from `.mcmanager/modpack.json`).
#[derive(Serialize, Deserialize, Clone, Debug, Default, utoipa::ToSchema)]
pub struct Installed {
    pub store: Option<Store>,
    pub project_id: String,
    pub version_id: String,
    pub title: String,
    pub version: String,
    /// Paths the pack wrote (removed before another pack or version).
    #[serde(default)]
    pub files: Vec<String>,
    pub installed_at: i64,
}

pub async fn installed(fs: &dyn ServerFs) -> Option<Installed> {
    fs::read_json(fs, STATE).await
}

/// A relative path inside the server, without tricks.
fn safe_path(p: &str) -> Option<String> {
    let p = p.replace('\\', "/");
    if p.is_empty() || p.starts_with('/') || p.len() > 300 {
        return None;
    }
    let parts: Vec<&str> = p.split('/').collect();
    if parts.iter().any(|s| s.is_empty() || *s == "." || *s == ".." || s.contains('\0')) || parts[0] == ".mcmanager" {
        return None;
    }
    Some(parts.join("/"))
}

fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

async fn pull(ctx: &Ctx, dir: &str, url: &str, file_name: &str) -> anyhow::Result<()> {
    if !dir.is_empty() {
        ctx.fs.create_dir(dir).await.ok();
    }
    ctx.client
        .post_servers_server_files_pull(
            ctx.uuid(),
            &wings_api::servers_server_files_pull::post::RequestBody {
                root: if dir.is_empty() { "/".into() } else { dir.into() },
                url: url.into(),
                file_name: Some(file_name.into()),
                use_header: false,
                foreground: true,
            },
        )
        .await
        .map_err(|e| anyhow::anyhow!("downloading {file_name}: {e:?}"))?;
    Ok(())
}

async fn unpack(ctx: &Ctx, dir: &str, file: &str) -> anyhow::Result<()> {
    ctx.client
        .post_servers_server_files_decompress(
            ctx.uuid(),
            &wings_api::servers_server_files_decompress::post::RequestBody { root: dir.into(), file: file.into(), foreground: true },
        )
        .await
        .map_err(|e| anyhow::anyhow!("unpacking {file}: {e:?}"))?;
    Ok(())
}

/// Moves everything in `from` into `to`, replacing files that exist (folders are merged).
/// Returns the paths written (below `to`).
fn merge<'a>(fs: &'a dyn ServerFs, from: String, to: String, rel: String) -> futures_util::future::BoxFuture<'a, anyhow::Result<Vec<String>>> {
    Box::pin(async move {
        let mut written = Vec::new();
        let Some(entries) = fs.list(&from).await? else { return Ok(written) };
        let existing: HashMap<String, bool> = fs.list(&to).await?.unwrap_or_default().into_iter().map(|e| (e.name, e.directory)).collect();
        if !to.is_empty() {
            fs.create_dir(&to).await.ok();
        }
        for e in entries {
            let src = fs::join(&[&from, &e.name]);
            let dst = fs::join(&[&to, &e.name]);
            let rel_path = fs::join(&[&rel, &e.name]);
            match existing.get(&e.name) {
                Some(true) if e.directory => written.extend(merge(fs, src, dst, rel_path).await?),
                Some(_) => {
                    fs.delete(&to, std::slice::from_ref(&e.name)).await?;
                    fs.rename("", &src, &dst).await?;
                    written.push(rel_path);
                }
                None => {
                    fs.rename("", &src, &dst).await?;
                    written.push(rel_path);
                }
            }
        }
        Ok(written)
    })
}

pub async fn start(ctx: &Ctx, req: ModpackInstall) -> anyhow::Result<()> {
    let detail = project(ctx, req.store, Kind::Modpack, &req.project_id).await?;
    let version_id = req
        .version_id
        .clone()
        .or(detail.recommended.clone())
        .or_else(|| (req.force).then(|| detail.versions.first().map(|v| v.version.id.clone())).flatten())
        .ok_or_else(|| anyhow::anyhow!("no version of this modpack is made for this server's Minecraft version and loader"))?;
    let v = detail.versions.iter().find(|v| v.version.id == version_id).ok_or_else(|| anyhow::anyhow!("unknown version"))?.clone();
    if !v.compatible && !req.force {
        anyhow::bail!(
            "this version is made for {} {}; change the server's version first (the panel's Versions page) or install anyway",
            v.version.loaders.join("/"),
            v.version.game_versions.join(", ")
        );
    }
    let download = v.version.download.clone().ok_or_else(|| anyhow::anyhow!("the author only allows downloading this modpack on the store's website"))?;
    {
        let mut jobs = JOBS.lock();
        if jobs.get(&ctx.uuid()).is_some_and(|j| j.finished.is_none()) {
            anyhow::bail!("a modpack is being installed already");
        }
        jobs.insert(
            ctx.uuid(),
            ModpackJob {
                step: "downloading".into(),
                title: detail.project.title.clone(),
                version: v.version.name.clone(),
                started: chrono::Utc::now().timestamp_millis(),
                ..Default::default()
            },
        );
    }
    let state = ctx.state.clone();
    let server = ctx.server.clone();
    let title = detail.project.title.clone();
    tokio::spawn(async move {
        let ctx = match Ctx::new(&state, server).await {
            Ok(c) => c,
            Err(e) => return tracing::warn!("modpack: {e:#}"),
        };
        let work = fs::join(&[WORK, &format!("modpack-{}", uuid::Uuid::new_v4().simple())]);
        let result = run(&ctx, &req, &work, &download.url, &v.version.id, &v.version.name, &title).await;
        let _ = ctx.fs.delete(WORK, &[work.rsplit('/').next().unwrap_or_default().to_string()]).await;
        update(ctx.uuid(), |j| {
            j.finished = Some(chrono::Utc::now().timestamp_millis());
            match result {
                Ok(()) => j.step = "done".into(),
                Err(e) => {
                    j.step = "failed".into();
                    j.error = Some(format!("{e:#}"));
                }
            }
        });
    });
    Ok(())
}

async fn run(ctx: &Ctx, req: &ModpackInstall, work: &str, url: &str, version_id: &str, version: &str, title: &str) -> anyhow::Result<()> {
    let server = ctx.uuid();
    let fs: &dyn ServerFs = &ctx.fs;
    fs.create_dir(work).await?;
    // `.mrpack`s are zips; Wings recognises archives by their content
    let pack_file = "pack.zip";
    pull(ctx, work, url, pack_file).await?;
    update(server, |j| j.step = "reading".into());
    let pack_dir = fs::join(&[work, "pack"]);
    fs.create_dir(&pack_dir).await?;
    fs.rename("", &fs::join(&[work, pack_file]), &fs::join(&[&pack_dir, pack_file])).await?;
    unpack(ctx, &pack_dir, pack_file).await?;

    // the previous pack's files go; the mods from before any pack are kept aside
    let previous = installed(fs).await;
    if let Some(p) = &previous {
        for f in &p.files {
            if let Some(f) = safe_path(f) {
                let (dir, name) = split(&f);
                let _ = fs.delete(dir, &[name.to_string()]).await;
            }
        }
    } else if fs.list("mods").await?.is_some_and(|l| !l.is_empty()) {
        let backup = fs::join(&[".mcmanager/backups", &format!("mods-{}", chrono::Local::now().format("%Y-%m-%d_%H-%M-%S"))]);
        fs.create_dir(".mcmanager/backups").await.ok();
        fs.rename("", "mods", &backup).await?;
    }

    let written = match req.store {
        Store::Modrinth => mrpack(ctx, &pack_dir).await?,
        Store::Curseforge => curseforge_pack(ctx, req, &pack_dir, version_id).await?,
        _ => anyhow::bail!("modpacks come from Modrinth or CurseForge"),
    };
    let state = Installed {
        store: Some(req.store),
        project_id: req.project_id.clone(),
        version_id: version_id.to_string(),
        title: title.to_string(),
        version: version.to_string(),
        files: written,
        installed_at: chrono::Utc::now().timestamp_millis(),
    };
    fs.write(STATE, serde_json::to_vec_pretty(&state)?).await?;
    Ok(())
}

/// Downloads `files` (path, url) with Wings, a few at a time, counting progress.
async fn download_all(ctx: &Ctx, files: &[(String, String)]) -> anyhow::Result<()> {
    let server = ctx.uuid();
    update(server, |j| {
        j.step = "files".into();
        j.total = files.len();
    });
    let results: Vec<anyhow::Result<()>> = futures_util::stream::iter(files.to_vec())
        .map(|(path, url)| async move {
            let (dir, name) = split(&path);
            let r = pull(ctx, dir, &url, name).await;
            update(server, |j| j.done += 1);
            r
        })
        .buffer_unordered(4)
        .collect()
        .await;
    results.into_iter().collect()
}

async fn mrpack(ctx: &Ctx, pack: &str) -> anyhow::Result<Vec<String>> {
    let server = ctx.uuid();
    let fs: &dyn ServerFs = &ctx.fs;
    let index: Value = fs::read_json(fs, &fs::join(&[pack, "modrinth.index.json"])).await.ok_or_else(|| anyhow::anyhow!("the pack has no modrinth.index.json"))?;
    let mut todo: Vec<(String, String)> = Vec::new();
    let mut hashes: HashMap<String, String> = HashMap::new();
    let mut skipped = 0;
    let mut manual = Vec::new();
    for f in index["files"].as_array().cloned().unwrap_or_default() {
        if f["env"]["server"].as_str() == Some("unsupported") {
            skipped += 1;
            continue;
        }
        let Some(path) = f["path"].as_str().and_then(safe_path) else { continue };
        let url = f["downloads"].as_array().into_iter().flatten().filter_map(Value::as_str).find(|u| {
            reqwest::Url::parse(u).ok().is_some_and(|u| u.scheme() == "https" && u.host_str().is_some_and(|h| MRPACK_HOSTS.contains(&h)))
        });
        match url {
            Some(u) => {
                if let Some(sha1) = f["hashes"]["sha1"].as_str() {
                    hashes.insert(path.clone(), sha1.to_lowercase());
                }
                todo.push((path, u.to_string()));
            }
            None => manual.push((path.rsplit('/').next().unwrap_or(&path).to_string(), String::new())),
        }
    }
    update(server, |j| {
        j.skipped = skipped;
        j.manual = manual;
    });
    download_all(ctx, &todo).await?;
    // every file as the index says
    let paths: Vec<String> = todo.iter().map(|(p, _)| p.clone()).collect();
    let actual = fs.fingerprints(&paths, "sha1").await?;
    for (path, want) in &hashes {
        if actual.get(path).map(|h| h.to_lowercase()) != Some(want.clone()) {
            anyhow::bail!("{path} doesn't match the pack's checksum");
        }
    }
    update(server, |j| {
        j.step = "overrides".into();
        j.installed = todo.len();
    });
    let mut written = paths;
    for overrides in ["overrides", "server-overrides"] {
        written.extend(merge(fs, fs::join(&[pack, overrides]), String::new(), String::new()).await?);
    }
    written.sort();
    written.dedup();
    Ok(written)
}

async fn curseforge_pack(ctx: &Ctx, req: &ModpackInstall, pack: &str, file_id: &str) -> anyhow::Result<Vec<String>> {
    let server = ctx.uuid();
    let fs: &dyn ServerFs = &ctx.fs;
    let key = super::curseforge_key(ctx).await.ok_or_else(|| anyhow::anyhow!("no CurseForge API key set"))?;
    let http = super::client(ctx);
    // the author's server pack: a ready server folder
    let raw = curseforge::file_raw(http, &key, &req.project_id, file_id).await?;
    if let Some(sp) = raw["serverPackFileId"].as_u64().filter(|id| *id > 0) {
        let sp = curseforge::file_raw(http, &key, &req.project_id, &sp.to_string()).await?;
        if let Some(url) = sp["downloadUrl"].as_str() {
            let dir = fs::join(&[pack, "server"]);
            fs.create_dir(&dir).await?;
            update(server, |j| j.step = "files".into());
            pull(ctx, &dir, url, "server.zip").await?;
            unpack(ctx, &dir, "server.zip").await?;
            let _ = fs.delete(&dir, &["server.zip".to_string()]).await;
            // the content may sit in one folder inside the zip
            let mut root = dir.clone();
            let top = fs.list(&dir).await?.unwrap_or_default();
            if !top.iter().any(|e| e.directory && e.name == "mods")
                && let [only] = top.iter().filter(|e| e.directory).collect::<Vec<_>>().as_slice()
            {
                root = fs::join(&[&dir, &only.name]);
            }
            update(server, |j| j.step = "overrides".into());
            let mut written = Vec::new();
            for e in fs.list(&root).await?.unwrap_or_default() {
                if e.directory && !SERVER_PACK_SKIP.contains(&e.name.as_str()) {
                    written.extend(merge(fs, fs::join(&[&root, &e.name]), e.name.clone(), e.name.clone()).await?);
                }
            }
            let mods = written.iter().filter(|p| p.starts_with("mods/")).count();
            update(server, |j| j.installed = mods);
            return Ok(written);
        }
    }

    let manifest: Value = fs::read_json(fs, &fs::join(&[pack, "manifest.json"])).await.ok_or_else(|| anyhow::anyhow!("the pack has no manifest.json"))?;
    let ids: Vec<u64> = manifest["files"].as_array().into_iter().flatten().filter_map(|f| f["fileID"].as_u64()).collect();
    let files = curseforge::files_raw(http, &key, &ids).await?;
    let mut todo = Vec::new();
    let mut fingerprints = HashMap::new();
    let mut skipped = 0;
    let mut manual = Vec::new();
    for f in &files {
        let name = f["fileName"].as_str().unwrap_or_default();
        let tags: Vec<&str> = f["gameVersions"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let client_only = tags.contains(&"Client") && !tags.contains(&"Server");
        // jars are mods; resource packs and shaders are for clients
        if client_only || !name.to_lowercase().ends_with(".jar") {
            skipped += 1;
            continue;
        }
        let Some(path) = safe_path(&format!("mods/{name}")) else { continue };
        match f["downloadUrl"].as_str() {
            Some(url) => {
                if let Some(fp) = f["fileFingerprint"].as_u64() {
                    fingerprints.insert(path.clone(), fp.to_string());
                }
                todo.push((path, url.to_string()));
            }
            None => manual.push((
                f["displayName"].as_str().unwrap_or(name).to_string(),
                format!("https://www.curseforge.com/api/v1/mods/{}/files/{}/download", f["modId"], f["id"]),
            )),
        }
    }
    update(server, |j| {
        j.skipped = skipped;
        j.manual = manual;
    });
    download_all(ctx, &todo).await?;
    let paths: Vec<String> = todo.iter().map(|(p, _)| p.clone()).collect();
    let actual = fs.fingerprints(&paths, "curseforge").await?;
    for (path, want) in &fingerprints {
        if actual.get(path) != Some(want) {
            anyhow::bail!("{path} doesn't match CurseForge's fingerprint");
        }
    }
    update(server, |j| {
        j.step = "overrides".into();
        j.installed = todo.len();
    });
    let overrides = manifest["overrides"].as_str().and_then(safe_path).unwrap_or_else(|| "overrides".into());
    let mut written = paths;
    written.extend(merge(fs, fs::join(&[pack, &overrides]), String::new(), String::new()).await?);
    written.sort();
    written.dedup();
    Ok(written)
}

/// Removes the installed pack's files (the mods from before stay in `.mcmanager/backups`).
pub async fn remove(ctx: &Ctx) -> anyhow::Result<usize> {
    let fs: &dyn ServerFs = &ctx.fs;
    let Some(current) = installed(fs).await else { anyhow::bail!("no modpack is installed") };
    if JOBS.lock().get(&ctx.uuid()).is_some_and(|j| j.finished.is_none()) {
        anyhow::bail!("a modpack is being installed");
    }
    let mut removed = 0;
    for f in current.files.iter().filter_map(|f| safe_path(f)) {
        let (dir, name) = split(&f);
        if fs.delete(dir, &[name.to_string()]).await.is_ok() {
            removed += 1;
        }
    }
    fs.delete(".mcmanager", &["modpack.json".to_string()]).await?;
    JOBS.lock().remove(&ctx.uuid());
    Ok(removed)
}

/// The installed pack with the store's newest version for it.
pub async fn status(ctx: &Ctx) -> anyhow::Result<Value> {
    let current = installed(&ctx.fs as &dyn ServerFs).await;
    let mut latest = None;
    if let Some(c) = &current
        && let Some(store) = c.store
        && let Ok(d) = project(ctx, store, Kind::Modpack, &c.project_id).await
    {
        latest = d.recommended.and_then(|id| d.versions.into_iter().find(|v| v.version.id == id)).map(|v| json!({ "id": v.version.id, "name": v.version.name }));
    }
    Ok(json!({ "installed": current.map(|c| json!({ "store": c.store, "project_id": c.project_id, "version_id": c.version_id, "title": c.title, "version": c.version, "files": c.files.len(), "installed_at": c.installed_at })), "latest": latest, "job": job(ctx.uuid()) }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mc::fs::LocalFs;

    #[test]
    fn paths() {
        assert_eq!(safe_path("mods/a.jar").as_deref(), Some("mods/a.jar"));
        assert_eq!(safe_path("config\\x.toml").as_deref(), Some("config/x.toml"));
        assert!(safe_path("../etc/passwd").is_none());
        assert!(safe_path("/abs").is_none());
        assert!(safe_path(".mcmanager/modpack.json").is_none());
        assert!(safe_path("mods//a").is_none());
    }

    #[tokio::test]
    async fn merges_folders() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for (p, c) in [("o/config/a.toml", "new"), ("o/config/sub/b.toml", "b"), ("o/kubejs/x.js", "x"), ("config/a.toml", "old"), ("config/keep.toml", "k")] {
            std::fs::create_dir_all(root.join(p).parent().unwrap()).unwrap();
            std::fs::write(root.join(p), c).unwrap();
        }
        let fs = LocalFs(root.to_path_buf());
        let mut written = merge(&fs, "o".into(), String::new(), String::new()).await.unwrap();
        written.sort();
        assert_eq!(written, vec!["config/a.toml", "config/sub", "kubejs"]);
        assert_eq!(std::fs::read_to_string(root.join("config/a.toml")).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(root.join("config/keep.toml")).unwrap(), "k");
        assert!(root.join("kubejs/x.js").exists());
    }
}
