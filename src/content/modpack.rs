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

/// Returned when a modpack version does not match this server's Minecraft version or loader
/// (mapped to HTTP 412 so the frontend prompts before retrying with `force: true`).
#[derive(Debug)]
pub struct IncompatibleVersionError(pub String);

impl std::fmt::Display for IncompatibleVersionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for IncompatibleVersionError {}

/// Root-level server files a modpack must never overwrite.
const PROTECTED_ROOT_FILES: &[&str] = &[
    "server.properties",
    "eula.txt",
    "ops.json",
    "whitelist.json",
    "banned-players.json",
    "banned-ips.json",
    "usercache.json",
    "bukkit.yml",
    "spigot.yml",
    "velocity.toml",
    "waterfall.yml",
    "bungee.yml",
];

/// A relative path inside the server, without tricks or server-critical files.
fn safe_path(p: &str) -> Option<String> {
    let p = p.replace('\\', "/");
    if p.is_empty() || p.starts_with('/') || p.len() > 300 {
        return None;
    }
    let parts: Vec<&str> = p.split('/').collect();
    if parts.iter().any(|s| s.is_empty() || *s == "." || *s == ".." || s.contains('\0')) || parts[0] == ".mcmanager" {
        return None;
    }
    let joined = parts.join("/");
    if is_protected(&joined) {
        return None;
    }
    Some(joined)
}

fn is_protected(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    if !lower.contains('/')
        && (PROTECTED_ROOT_FILES.contains(&lower.as_str())
            || lower.ends_with(".jar")
            || lower.ends_with(".sh")
            || lower.ends_with(".bat"))
    {
        return true;
    }
    let file = lower.rsplit('/').next().unwrap_or_default();
    file.starts_with("calagopusmcmanager") && file.ends_with(".jar")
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

/// Moves files in `from` into `to`, replacing files that exist and recursing into every folder so
/// that only individual file paths are recorded (never whole folders like `config/`).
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
            if e.directory {
                if matches!(existing.get(&e.name), Some(false)) {
                    fs.delete(&to, std::slice::from_ref(&e.name)).await?;
                }
                written.extend(merge(fs, src, dst, rel_path).await?);
                continue;
            }
            if is_protected(&rel_path) {
                continue;
            }
            if existing.contains_key(&e.name) {
                fs.delete(&to, std::slice::from_ref(&e.name)).await?;
            }
            fs.rename("", &src, &dst).await?;
            written.push(rel_path);
        }
        Ok(written)
    })
}

/// Deletes recorded modpack files (never deleting directories, so legacy manifests that recorded
/// `config` as one entry cannot wipe user configs) and prunes empty parent directories afterwards.
async fn delete_recorded_files(fs: &dyn ServerFs, files: &[String]) -> usize {
    let mut by_dir: HashMap<String, Vec<String>> = HashMap::new();
    let mut dirs_to_prune: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for f in files.iter().filter_map(|f| safe_path(f)) {
        let (dir, name) = split(&f);
        by_dir.entry(dir.to_string()).or_default().push(name.to_string());
        let mut cur = dir;
        while !cur.is_empty() {
            dirs_to_prune.insert(cur.to_string());
            cur = cur.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
        }
    }
    let mut removed = 0usize;
    for (dir, names) in by_dir {
        let Ok(Some(entries)) = fs.list(&dir).await else { continue };
        let file_names: Vec<String> = names
            .into_iter()
            .filter(|n| entries.iter().any(|e| !e.directory && &e.name == n))
            .collect();
        if !file_names.is_empty() && fs.delete(&dir, &file_names).await.is_ok() {
            removed += file_names.len();
        }
    }
    // prune empty directories deepest-first
    let mut dirs: Vec<String> = dirs_to_prune.into_iter().collect();
    dirs.sort_by(|a, b| b.matches('/').count().cmp(&a.matches('/').count()).then(b.len().cmp(&a.len())));
    for dir in dirs {
        if let Ok(Some(entries)) = fs.list(&dir).await
            && entries.is_empty()
        {
            let (parent, name) = split(&dir);
            let _ = fs.delete(parent, &[name.to_string()]).await;
        }
    }
    removed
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
        return Err(IncompatibleVersionError(format!(
            "this version is made for {} {}; change the server's version first (the panel's Versions page) or install anyway",
            v.version.loaders.join("/"),
            v.version.game_versions.join(", ")
        ))
        .into());
    }
    let download = v.version.download.clone().ok_or_else(|| anyhow::anyhow!("the author only allows downloading this modpack on the store's website"))?;
    let server_uuid = ctx.uuid();
    let guard = crate::jobs::acquire(server_uuid, "modpack")?.on_abort(move |msg| {
        update(server_uuid, |j| {
            if j.finished.is_none() {
                j.finished = Some(chrono::Utc::now().timestamp_millis());
                j.step = "failed".into();
                j.error = Some(msg);
            }
        });
    });
    JOBS.lock().insert(
        server_uuid,
        ModpackJob {
            step: "downloading".into(),
            title: detail.project.title.clone(),
            version: v.version.name.clone(),
            started: chrono::Utc::now().timestamp_millis(),
            ..Default::default()
        },
    );
    let state = ctx.state.clone();
    let server = ctx.server.clone();
    let title = detail.project.title.clone();
    tokio::spawn(async move {
        let result = tokio::time::timeout(crate::jobs::JOB_TIMEOUT, async {
            let ctx = Ctx::new(&state, server).await?;
            let work = fs::join(&[WORK, &format!("modpack-{}", uuid::Uuid::new_v4().simple())]);
            let r = run(&ctx, &req, &work, &download.url, &v.version.id, &v.version.name, &title).await;
            let _ = ctx.fs.delete(WORK, &[work.rsplit('/').next().unwrap_or_default().to_string()]).await;
            r
        })
        .await
        .unwrap_or_else(|_| Err(anyhow::anyhow!("modpack installation timed out")));
        update(server_uuid, |j| {
            j.finished = Some(chrono::Utc::now().timestamp_millis());
            match result {
                Ok(()) => j.step = "done".into(),
                Err(e) => {
                    j.step = "failed".into();
                    j.error = Some(format!("{e:#}"));
                }
            }
        });
        guard.complete();
    });
    Ok(())
}

/// Removes the previous pack's files (or backs up pre-existing `mods/` on first pack install).
/// Only called after all downloads and checksum verifications have succeeded in staging.
async fn clear_previous(fs: &dyn ServerFs) -> anyhow::Result<()> {
    let previous = installed(fs).await;
    if let Some(p) = &previous {
        delete_recorded_files(fs, &p.files).await;
    } else if fs.list("mods").await?.is_some_and(|l| !l.is_empty()) {
        let backup = fs::join(&[".mcmanager/backups", &format!("mods-{}", chrono::Local::now().format("%Y-%m-%d_%H-%M-%S"))]);
        fs.create_dir(".mcmanager/backups").await.ok();
        fs.rename("", "mods", &backup).await?;
    }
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

    let stage_dir = fs::join(&[work, "stage"]);
    let written = match req.store {
        Store::Modrinth => mrpack(ctx, &pack_dir, &stage_dir).await?,
        Store::Curseforge => curseforge_pack(ctx, req, &pack_dir, &stage_dir, version_id).await?,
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

/// Downloads `files` (path, url) into `stage_root` with Wings, a few at a time, counting progress.
async fn download_all(ctx: &Ctx, stage_root: &str, files: &[(String, String)]) -> anyhow::Result<()> {
    let server = ctx.uuid();
    update(server, |j| {
        j.step = "files".into();
        j.total = files.len();
    });
    let results: Vec<anyhow::Result<()>> = futures_util::stream::iter(files.to_vec())
        .map(|(path, url)| async move {
            let staged = fs::join(&[stage_root, &path]);
            let (dir, name) = split(&staged);
            let r = pull(ctx, dir, &url, name).await;
            update(server, |j| j.done += 1);
            r
        })
        .buffer_unordered(4)
        .collect()
        .await;
    results.into_iter().collect()
}

async fn mrpack(ctx: &Ctx, pack: &str, stage: &str) -> anyhow::Result<Vec<String>> {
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
                    hashes.insert(fs::join(&[stage, &path]), sha1.to_lowercase());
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
    fs.create_dir(stage).await?;
    download_all(ctx, stage, &todo).await?;
    // verify every staged file before touching the live server
    let staged_paths: Vec<String> = todo.iter().map(|(p, _)| fs::join(&[stage, p])).collect();
    let actual = fs.fingerprints(&staged_paths, "sha1").await?;
    for (staged_path, want) in &hashes {
        if actual.get(staged_path).map(|h| h.to_lowercase()) != Some(want.clone()) {
            let rel = staged_path.strip_prefix(&format!("{stage}/")).unwrap_or(staged_path);
            anyhow::bail!("{rel} doesn't match the pack's checksum");
        }
    }
    clear_previous(fs).await?;
    update(server, |j| {
        j.step = "overrides".into();
        j.installed = todo.len();
    });
    let mut written = merge(fs, stage.to_string(), String::new(), String::new()).await?;
    for overrides in ["overrides", "server-overrides"] {
        written.extend(merge(fs, fs::join(&[pack, overrides]), String::new(), String::new()).await?);
    }
    written.sort();
    written.dedup();
    Ok(written)
}

async fn curseforge_pack(ctx: &Ctx, req: &ModpackInstall, pack: &str, stage: &str, file_id: &str) -> anyhow::Result<Vec<String>> {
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
            clear_previous(fs).await?;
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
                    fingerprints.insert(fs::join(&[stage, &path]), fp.to_string());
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
    fs.create_dir(stage).await?;
    download_all(ctx, stage, &todo).await?;
    let staged_paths: Vec<String> = todo.iter().map(|(p, _)| fs::join(&[stage, p])).collect();
    let actual = fs.fingerprints(&staged_paths, "curseforge").await?;
    for (staged_path, want) in &fingerprints {
        if actual.get(staged_path) != Some(want) {
            let rel = staged_path.strip_prefix(&format!("{stage}/")).unwrap_or(staged_path);
            anyhow::bail!("{rel} doesn't match CurseForge's fingerprint");
        }
    }
    clear_previous(fs).await?;
    update(server, |j| {
        j.step = "overrides".into();
        j.installed = todo.len();
    });
    let overrides = manifest["overrides"].as_str().and_then(safe_path).unwrap_or_else(|| "overrides".into());
    let mut written = merge(fs, stage.to_string(), String::new(), String::new()).await?;
    written.extend(merge(fs, fs::join(&[pack, &overrides]), String::new(), String::new()).await?);
    written.sort();
    written.dedup();
    Ok(written)
}

/// Removes the installed pack's files (the mods from before stay in `.mcmanager/backups`).
pub async fn remove(ctx: &Ctx) -> anyhow::Result<usize> {
    let fs: &dyn ServerFs = &ctx.fs;
    let Some(current) = installed(fs).await else { anyhow::bail!("no modpack is installed") };
    let guard = crate::jobs::acquire(ctx.uuid(), "modpack")?;
    let removed = delete_recorded_files(fs, &current.files).await;
    fs.delete(".mcmanager", &["modpack.json".to_string()]).await?;
    JOBS.lock().remove(&ctx.uuid());
    guard.complete();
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
        // S4: root config/permission/executable files and helper jars are protected
        for bad in ["server.properties", "ops.json", "whitelist.json", "server.jar", "start.sh", "mods/CalagopusMcManager-fabric.jar", "plugins/CalagopusMcManager.jar"] {
            assert!(safe_path(bad).is_none(), "{bad}");
        }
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
        assert_eq!(written, vec!["config/a.toml", "config/sub/b.toml", "kubejs/x.js"]);
        assert_eq!(std::fs::read_to_string(root.join("config/a.toml")).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(root.join("config/keep.toml")).unwrap(), "k");
        assert!(root.join("kubejs/x.js").exists());
        // removing the recorded files leaves untouched config/keep.toml intact and prunes empty folders
        let removed = delete_recorded_files(&fs, &written).await;
        assert_eq!(removed, 3);
        assert!(root.join("config/keep.toml").exists());
        assert!(!root.join("config/sub").exists());
        assert!(!root.join("kubejs").exists());
    }
}
