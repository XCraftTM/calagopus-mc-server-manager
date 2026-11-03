//! Content: plugins, mods and datapacks. Search across Modrinth, Hangar, CurseForge and SpigotMC,
//! install with dependencies, and keep installed files up to date.
//!
//! Installed files are identified by their hashes (Modrinth by SHA-1, Hangar by SHA-256,
//! CurseForge by its fingerprint), so the exact variant is known: a plugin published once for
//! Paper and once for Spigot under the same version number is updated to the same variant, never
//! swapped for the other one.

pub mod curseforge;
pub mod hangar;
pub mod http;
pub mod jar;
pub mod mod_assets;
pub mod modpack;
pub mod modrinth;
pub mod registry;
pub mod settings;
pub mod spigot;

use crate::{
    ctx::Ctx,
    mc::fs::{self, ServerFs},
};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::collections::{HashMap, HashSet};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Plugin,
    Mod,
    Datapack,
    /// Modpacks (Modrinth `.mrpack`, CurseForge): their mods and configs go into the server.
    Modpack,
}

impl Kind {
    /// Kinds that are installed as a whole (not files in a folder).
    pub fn is_catalog(self) -> bool {
        matches!(self, Kind::Modpack)
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Store {
    Modrinth,
    Hangar,
    Curseforge,
    Spigot,
}

impl Store {
    pub fn as_str(self) -> &'static str {
        match self {
            Store::Modrinth => "modrinth",
            Store::Hangar => "hangar",
            Store::Curseforge => "curseforge",
            Store::Spigot => "spigot",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        match s {
            "modrinth" => Some(Store::Modrinth),
            "hangar" => Some(Store::Hangar),
            "curseforge" => Some(Store::Curseforge),
            "spigot" => Some(Store::Spigot),
            _ => None,
        }
    }
}

/// A search result / project.
#[derive(Serialize, Deserialize, Clone, Debug, utoipa::ToSchema)]
pub struct Hit {
    pub store: Store,
    pub id: String,
    pub slug: String,
    pub title: String,
    pub author: Option<String>,
    pub description: String,
    pub icon_url: Option<String>,
    pub downloads: u64,
    pub follows: Option<u64>,
    pub updated: Option<String>,
    pub categories: Vec<String>,
    /// Loaders / platforms it is published for.
    pub loaders: Vec<String>,
    pub game_versions: Vec<String>,
    pub client_side: Option<String>,
    pub server_side: Option<String>,
    pub url: String,
    /// Can be installed from the panel (not premium, not hosted elsewhere, distribution allowed).
    pub downloadable: bool,
    pub installed: Option<InstalledRef>,
    /// Published for this server's software and version.
    pub compatible: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, utoipa::ToSchema)]
pub struct InstalledRef {
    pub file: String,
    pub version: Option<String>,
    pub enabled: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, utoipa::ToSchema)]
pub struct SearchPage {
    pub hits: Vec<Hit>,
    pub total: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, utoipa::ToSchema)]
pub struct Download {
    pub url: String,
    pub sha1: Option<String>,
    pub sha512: Option<String>,
    pub sha256: Option<String>,
    /// CurseForge fingerprint
    pub fingerprint: Option<u32>,
}

#[derive(Serialize, Deserialize, Clone, Debug, utoipa::ToSchema)]
pub struct Dependency {
    pub project_id: String,
    pub version_id: Option<String>,
    pub name: Option<String>,
    /// `required`, `optional`, `incompatible` or `embedded`
    pub kind: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, utoipa::ToSchema)]
pub struct VersionInfo {
    pub store: Store,
    pub project_id: String,
    pub id: String,
    pub name: String,
    pub number: String,
    /// `release`, `beta` or `alpha`
    pub channel: String,
    /// RFC 3339
    pub date: String,
    pub loaders: Vec<String>,
    pub game_versions: Vec<String>,
    pub file_name: Option<String>,
    pub size: Option<u64>,
    #[serde(skip_serializing)]
    pub download: Option<Download>,
    /// Must be downloaded by hand from here.
    pub external_url: Option<String>,
    pub dependencies: Vec<Dependency>,
    pub changelog: Option<String>,
}

/// Cache wrapper storing JSON text (values hold `serde_json::Value`s, which the panel's binary
/// cache format can't round-trip).
pub async fn cached<T, F, Fut>(state: &shared::State, key: &str, ttl: u64, refresh: bool, f: F) -> anyhow::Result<T>
where
    T: Serialize + DeserializeOwned,
    F: FnOnce() -> Fut,
    Fut: Future<Output = anyhow::Result<T>>,
{
    if !refresh
        && let Ok(Some(s)) = state.cache.get::<String>(key).await
        && let Ok(v) = serde_json::from_str(&s)
    {
        return Ok(v);
    }
    let v = f().await?;
    if let Ok(s) = serde_json::to_string(&v) {
        let _ = state.cache.set(key, ttl, &s).await;
    }
    Ok(v)
}

// ------------------------------------------------------------------------------------------------
// what this server runs

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct KindTarget {
    pub kind: Kind,
    /// Folder the files go into.
    pub folder: String,
    /// The folder the server software reads them from by default.
    pub default_folder: String,
    /// Loaders (Modrinth names) in order of preference.
    pub loaders: Vec<String>,
    pub stores: Vec<Store>,
    /// PAPER, VELOCITY or WATERFALL
    pub hangar_platform: Option<String>,
}

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct Target {
    pub software: Option<String>,
    pub minecraft_version: Option<String>,
    pub detected_software: Option<String>,
    pub detected_version: Option<String>,
    pub software_overridden: bool,
    pub version_overridden: bool,
    pub kinds: Vec<KindTarget>,
    pub curseforge: bool,
}

impl Target {
    pub fn kind(&self, kind: Kind) -> anyhow::Result<&KindTarget> {
        self.kinds.iter().find(|k| k.kind == kind).ok_or_else(|| anyhow::anyhow!("this server can't use {kind:?}s"))
    }
}

/// Software choices for the override (upper case, like mcjars.app).
pub const SOFTWARE: &[&str] = &[
    "PAPER", "PURPUR", "FOLIA", "LEAF", "PUFFERFISH", "SPIGOT", "BUKKIT", "VELOCITY", "WATERFALL", "BUNGEECORD", "FABRIC",
    "QUILT", "FORGE", "NEOFORGE", "MOHIST", "MAGMA", "ARCLIGHT", "YOUER", "VANILLA",
];

pub fn plugin_loaders(software: &str) -> Option<Vec<&'static str>> {
    Some(match software {
        // Folia only runs plugins made for it
        "FOLIA" => vec!["folia"],
        "PURPUR" => vec!["purpur", "paper", "spigot", "bukkit"],
        "PAPER" | "PUFFERFISH" | "LEAVES" | "CANVAS" | "ASPAPER" | "DIVINEMC" | "LEAF" | "PLUTO" => vec!["paper", "spigot", "bukkit"],
        "SPIGOT" | "BUKKIT" | "CRAFTBUKKIT" | "MOHIST" | "ARCLIGHT" | "MAGMA" | "YOUER" => vec!["spigot", "bukkit"],
        "VELOCITY" | "VELOCITY_CTD" => vec!["velocity"],
        "WATERFALL" => vec!["waterfall", "bungeecord"],
        "BUNGEECORD" => vec!["bungeecord"],
        _ => return None,
    })
}

pub fn mod_loaders(software: &str) -> Option<Vec<&'static str>> {
    Some(match software {
        "FABRIC" => vec!["fabric"],
        "QUILT" => vec!["quilt", "fabric"],
        "FORGE" | "MOHIST" | "MAGMA" => vec!["forge"],
        "NEOFORGE" | "YOUER" => vec!["neoforge"],
        "ARCLIGHT" => vec!["forge", "neoforge", "fabric"],
        _ => return None,
    })
}

pub fn kinds_for(software: Option<&str>, level_name: Option<&str>) -> Vec<KindTarget> {
    let sw = software.unwrap_or("VANILLA");
    let mut out = Vec::new();
    if let Some(loaders) = plugin_loaders(sw) {
        let hangar = if loaders.contains(&"velocity") {
            Some("VELOCITY")
        } else if loaders.contains(&"waterfall") || loaders.contains(&"bungeecord") {
            Some("WATERFALL")
        } else if loaders.iter().any(|l| matches!(*l, "paper" | "folia" | "purpur")) {
            Some("PAPER")
        } else {
            None
        };
        let bukkit = loaders.contains(&"spigot") || loaders.contains(&"folia");
        let mut stores = vec![Store::Modrinth];
        if hangar.is_some() {
            stores.push(Store::Hangar);
        }
        if bukkit {
            stores.push(Store::Curseforge);
            stores.push(Store::Spigot);
        }
        out.push(KindTarget {
            kind: Kind::Plugin,
            folder: "plugins".into(),
            default_folder: "plugins".into(),
            loaders: loaders.into_iter().map(str::to_string).collect(),
            stores,
            hangar_platform: hangar.map(str::to_string),
        });
    }
    if let Some(loaders) = mod_loaders(sw) {
        out.push(KindTarget {
            kind: Kind::Mod,
            folder: "mods".into(),
            default_folder: "mods".into(),
            loaders: loaders.into_iter().map(str::to_string).collect(),
            stores: vec![Store::Modrinth, Store::Curseforge],
            hangar_platform: None,
        });
    }
    if let Some(level) = level_name {
        out.push(KindTarget {
            kind: Kind::Datapack,
            folder: fs::join(&[level, "datapacks"]),
            default_folder: fs::join(&[level, "datapacks"]),
            loaders: vec!["datapack".into()],
            stores: vec![Store::Modrinth, Store::Curseforge],
            hangar_platform: None,
        });
    }
    // modpacks bring their own mods: servers with a mod loader
    if let Some(loaders) = mod_loaders(sw) {
        out.push(KindTarget {
            kind: Kind::Modpack,
            folder: crate::world_transfer::IMPORTS.into(),
            default_folder: crate::world_transfer::IMPORTS.into(),
            loaders: loaders.into_iter().map(str::to_string).collect(),
            stores: vec![Store::Modrinth, Store::Curseforge],
            hangar_platform: None,
        });
    }
    out
}

pub async fn target(ctx: &Ctx, refresh: bool) -> anyhow::Result<Target> {
    let info = ctx.info(refresh).await?;
    let server = settings::get(&ctx.state, ctx.uuid()).await.unwrap_or_default();
    let level = if info.is_proxy {
        None
    } else {
        Some(info.layout.as_ref().map(|l| l.level_name.clone()).unwrap_or_else(|| {
            info.properties.get("level-name").filter(|l| !l.is_empty()).cloned().unwrap_or_else(|| "world".into())
        }))
    };
    let mut kinds = kinds_for(info.software.as_deref(), level.as_deref());
    for k in kinds.iter_mut() {
        if let Some(folder) = server.folders.get(kind_key(k.kind)).filter(|f| safe_folder(f)) {
            k.folder = folder.clone();
        }
    }
    Ok(Target {
        kinds,
        software: info.software.clone(),
        minecraft_version: info.minecraft_version.clone(),
        detected_software: info.detected_software.clone(),
        detected_version: info.detected_minecraft_version.clone(),
        software_overridden: info.software_overridden,
        version_overridden: info.version_overridden,
        curseforge: server.curseforge_key.is_some(),
    })
}

pub fn kind_key(kind: Kind) -> &'static str {
    match kind {
        Kind::Plugin => "plugin",
        Kind::Mod => "mod",
        Kind::Datapack => "datapack",
        Kind::Modpack => "modpack",
    }
}

/// A folder inside the server: relative, no `..`, ordinary characters.
pub fn safe_folder(folder: &str) -> bool {
    let f = folder.trim_matches('/');
    !f.is_empty()
        && f.len() <= 200
        && f.split('/').all(|s| fs::safe_segment(s) && !s.starts_with('.'))
        && f.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_' | '.' | ' '))
}

async fn curseforge_key(ctx: &Ctx) -> Option<String> {
    settings::get(&ctx.state, ctx.uuid()).await.ok()?.curseforge_key
}

fn client(ctx: &Ctx) -> &reqwest::Client {
    &ctx.state.client
}

// ------------------------------------------------------------------------------------------------
// installed content

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct Installed {
    /// File (or folder) name inside the content folder.
    pub file: String,
    pub kind: Kind,
    pub enabled: bool,
    pub directory: bool,
    pub size: u64,
    pub modified: i64,
    pub sha256: Option<String>,
    pub meta: jar::Meta,
    pub project: Option<Hit>,
    /// The store version this exact file is.
    pub version: Option<VersionInfo>,
    pub update: Option<VersionInfo>,
    /// Why updates couldn't be checked.
    pub update_error: Option<String>,
}

const DISABLED: &str = ".disabled";

fn content_file(kind: Kind, name: &str, directory: bool) -> bool {
    let base = name.strip_suffix(DISABLED).unwrap_or(name).to_lowercase();
    match kind {
        Kind::Plugin | Kind::Mod => !directory && base.ends_with(".jar"),
        Kind::Datapack => directory || base.ends_with(".zip"),
        // not files in a folder
        Kind::Modpack => false,
    }
}

/// Parsed descriptors, by SHA-256 (files) on disk next to the other caches.
async fn meta_for(ctx: &Ctx, folder: &str, name: &str, directory: bool, sha256: Option<&str>) -> jar::Meta {
    let fs: &dyn ServerFs = &ctx.fs;
    if directory {
        return match fs::read_string(fs, &fs::join(&[folder, name, "pack.mcmeta"]), 256 * 1024).await {
            Ok(Some(t)) => jar::pack_mcmeta(&t).unwrap_or_default(),
            _ => jar::Meta::default(),
        };
    }
    let cache = ctx.settings.cache_dir().join("content-meta");
    if let Some(sha) = sha256
        && let Ok(bytes) = tokio::fs::read(cache.join(format!("{sha}.json"))).await
        && let Ok(m) = serde_json::from_slice::<jar::Meta>(&bytes)
    {
        return m;
    }
    // Wings won't show an archive's contents; the download endpoint serves it as it is
    let bytes = match ctx.download(&fs::join(&[folder, name]), 256 * 1024 * 1024).await {
        Ok(Some(b)) => b,
        Ok(None) => return jar::Meta::default(),
        Err(e) => {
            tracing::debug!("reading {name} failed: {e:#}");
            return jar::Meta::default();
        }
    };
    let meta = tokio::task::spawn_blocking(move || jar::read(&bytes)).await.unwrap_or_default();
    if let Some(sha) = sha256 {
        let _ = tokio::fs::create_dir_all(&cache).await;
        let _ = tokio::fs::write(cache.join(format!("{sha}.json")), serde_json::to_vec(&meta).unwrap_or_default()).await;
    }
    meta
}

pub async fn installed(ctx: &Ctx, kind: Kind, check_updates: bool, refresh: bool) -> anyhow::Result<Vec<Installed>> {
    let target = target(ctx, false).await?;
    let kt = target.kind(kind)?.clone();
    let fs: &dyn ServerFs = &ctx.fs;
    let entries = fs.list(&kt.folder).await?.unwrap_or_default();
    let entries: Vec<_> = entries.into_iter().filter(|e| content_file(kind, &e.name, e.directory)).collect();
    let files: Vec<String> = entries.iter().filter(|e| !e.directory).map(|e| fs::join(&[&kt.folder, &e.name])).collect();

    let sha256 = fs.fingerprints(&files, "sha256").await.unwrap_or_default();
    let sha1 = fs.fingerprints(&files, "sha1").await.unwrap_or_default();
    let cf_key = curseforge_key(ctx).await;
    let cf = match &cf_key {
        Some(_) => fs.fingerprints(&files, "curseforge").await.unwrap_or_default(),
        None => HashMap::new(),
    };

    let mut futures = Vec::new();
    for e in &entries {
        let path = fs::join(&[&kt.folder, &e.name]);
        let sha = sha256.get(&path).cloned();
        let folder = kt.folder.clone();
        futures.push(async move {
            let meta = meta_for(ctx, &folder, &e.name, e.directory, sha.as_deref()).await;
            Installed {
                file: e.name.clone(),
                kind,
                enabled: !e.name.ends_with(DISABLED),
                directory: e.directory,
                size: e.size,
                modified: e.modified,
                sha256: sha,
                meta,
                project: None,
                version: None,
                update: None,
                update_error: None,
            }
        });
    }
    let mut items: Vec<Installed> = futures_util::stream::iter(futures).buffer_unordered(4).collect().await;
    items.sort_by_key(|i| i.meta.name.clone().unwrap_or_else(|| i.file.clone()).to_lowercase());

    let http = client(ctx);
    let state = &ctx.state;

    // 1. Modrinth by SHA-1
    let sha1_list: Vec<String> = sha1.values().cloned().collect();
    let mr = modrinth::by_hashes(http, state, &sha1_list).await.unwrap_or_default();
    // 2. what the panel installed itself (SpigotMC, and a fallback when a store is down)
    let hashes: Vec<String> = items.iter().filter_map(|i| i.sha256.clone()).collect();
    let remembered = settings::sources(state, ctx.uuid(), &hashes).await.unwrap_or_default();
    // 3. CurseForge by fingerprint
    let fps: Vec<u32> = cf.values().filter_map(|v| v.parse().ok()).collect();
    let cf_found = match &cf_key {
        Some(key) if !fps.is_empty() => curseforge::by_fingerprints(http, state, key, &fps).await.unwrap_or_default(),
        _ => HashMap::new(),
    };

    for item in items.iter_mut() {
        let path = fs::join(&[&kt.folder, &item.file]);
        let remembered = item.sha256.as_ref().and_then(|s| remembered.get(s));
        let preferred = remembered.and_then(|r| Store::parse(&r.store));
        let from_mr = sha1.get(&path).and_then(|h| mr.get(h)).cloned();
        let from_cf = cf.get(&path).and_then(|f| f.parse::<u32>().ok()).and_then(|f| cf_found.get(&f)).cloned();
        item.version = match preferred {
            Some(Store::Curseforge) => from_cf.or(from_mr),
            Some(Store::Spigot) => None,
            _ => from_mr.or(from_cf),
        };
        if item.version.is_none()
            && let Some(r) = remembered
            && let Some(store) = Store::parse(&r.store)
            && store != Store::Hangar
        {
            item.version = Some(VersionInfo {
                store,
                project_id: r.project_id.clone(),
                id: r.version_id.clone().unwrap_or_default(),
                name: r.version_name.clone().unwrap_or_default(),
                number: r.version_name.clone().unwrap_or_default(),
                channel: "release".into(),
                date: String::new(),
                loaders: kt.loaders.clone(),
                game_versions: Vec::new(),
                file_name: Some(item.file.trim_end_matches(DISABLED).to_string()),
                size: None,
                download: None,
                external_url: None,
                dependencies: Vec::new(),
                changelog: None,
            });
        }
    }

    // 4. Hangar by SHA-256 (plugins nobody else knows)
    if kt.stores.contains(&Store::Hangar) {
        let unknown: Vec<usize> = items.iter().enumerate().filter(|(_, i)| i.version.is_none() && i.sha256.is_some()).map(|(n, _)| n).collect();
        let mut futures = Vec::new();
        for n in unknown {
            let sha = items[n].sha256.clone().unwrap_or_default();
            futures.push(async move { (n, hangar::by_hash(http, state, &sha).await.ok().flatten()) });
        }
        type Found = (usize, Option<(Hit, Option<VersionInfo>)>);
        let found: Vec<Found> = futures_util::stream::iter(futures).buffer_unordered(4).collect().await;
        for (n, f) in found {
            if let Some((hit, version)) = f {
                items[n].project = Some(hit);
                items[n].version = version;
            }
        }
    }

    // project details (titles, icons, links)
    let mr_ids: Vec<String> = items.iter().filter_map(|i| i.version.as_ref()).filter(|v| v.store == Store::Modrinth).map(|v| v.project_id.clone()).collect();
    let mr_projects: HashMap<String, Hit> = modrinth::projects(http, state, &mr_ids, kind).await.unwrap_or_default().into_iter().map(|h| (h.id.clone(), h)).collect();
    let cf_ids: Vec<String> = items.iter().filter_map(|i| i.version.as_ref()).filter(|v| v.store == Store::Curseforge).map(|v| v.project_id.clone()).collect();
    let cf_projects: HashMap<String, Hit> = match &cf_key {
        Some(key) => curseforge::projects(http, state, key, &cf_ids, kind).await.unwrap_or_default().into_iter().map(|h| (h.id.clone(), h)).collect(),
        None => HashMap::new(),
    };
    for item in items.iter_mut() {
        if item.project.is_some() {
            continue;
        }
        let Some(v) = &item.version else { continue };
        item.project = match v.store {
            Store::Modrinth => mr_projects.get(&v.project_id).cloned(),
            Store::Curseforge => cf_projects.get(&v.project_id).cloned(),
            Store::Spigot => spigot::project(http, state, &v.project_id).await.ok(),
            Store::Hangar => None,
        };
    }

    if check_updates {
        let mc = target.minecraft_version.clone();
        let mut futures = Vec::new();
        for (n, v) in items.iter().enumerate().filter_map(|(n, i)| Some((n, i.version.clone()?))) {
            let kt = &kt;
            let mc = mc.as_deref();
            let key = cf_key.as_deref();
            futures.push(async move { (n, find_update(http, state, kt, mc, key, &v, refresh).await) });
        }
        let results: Vec<(usize, anyhow::Result<Option<VersionInfo>>)> = futures_util::stream::iter(futures).buffer_unordered(6).collect().await;
        for (n, r) in results {
            match r {
                Ok(u) => items[n].update = u,
                Err(e) => items[n].update_error = Some(format!("{e:#}")),
            }
        }
    }
    Ok(items)
}

/// All versions of a project this server could install, newest first.
#[allow(clippy::too_many_arguments)]
async fn candidates(
    http: &reqwest::Client,
    state: &shared::State,
    kt: &KindTarget,
    mc: Option<&str>,
    cf_key: Option<&str>,
    store: Store,
    project: &str,
    refresh: bool,
) -> anyhow::Result<Vec<VersionInfo>> {
    let versions: Vec<String> = mc.map(|m| vec![m.to_string()]).unwrap_or_default();
    let mut list = match store {
        Store::Modrinth => modrinth::versions(http, state, project, &kt.loaders, &versions, refresh).await?,
        Store::Hangar => {
            let platform = kt.hangar_platform.clone().unwrap_or_default();
            hangar::versions(http, state, project, &platform, 2, refresh).await?
        }
        Store::Curseforge => {
            let key = cf_key.ok_or_else(|| anyhow::anyhow!("no CurseForge API key set"))?;
            let loader = kt.loaders.iter().find_map(|l| curseforge::loader_type(l));
            curseforge::versions(http, state, key, project, mc.unwrap_or_default(), loader, refresh).await?
        }
        Store::Spigot => spigot::versions(http, state, project, refresh).await?,
    };
    list.retain(|v| compatible(v, kt, mc, store));
    list.sort_by(|a, b| b.date.cmp(&a.date));
    Ok(list)
}

/// Whether a version runs on this server: one of its loaders, and the Minecraft version.
fn compatible(v: &VersionInfo, kt: &KindTarget, mc: Option<&str>, store: Store) -> bool {
    let loader_ok = match store {
        // CurseForge only tags mods with loaders; Bukkit plugins and datapacks carry none
        Store::Curseforge if v.loaders.is_empty() || kt.kind != Kind::Mod => true,
        // Hangar files are per platform; SpigotMC has one file for every Bukkit server
        Store::Hangar | Store::Spigot => true,
        _ => v.loaders.iter().any(|l| kt.loaders.contains(l)),
    };
    let version_ok = match (mc, store) {
        (_, Store::Spigot) => true,
        (Some(mc), _) => v.game_versions.is_empty() || v.game_versions.iter().any(|g| g == mc),
        (None, _) => true,
    };
    loader_ok && version_ok
}

fn channel_rank(c: &str) -> u8 {
    match c {
        "release" => 0,
        "beta" => 1,
        _ => 2,
    }
}

/// A file name with its version number replaced, to tell variants apart
/// (`CommandAPI-12.1.0-Paper.jar` → `commandapi-{v}-paper.jar`).
fn file_pattern(file: Option<&str>, number: &str) -> Option<String> {
    let f = file?.to_lowercase();
    let n = number.to_lowercase();
    if n.is_empty() || !f.contains(&n) {
        return Some(f.chars().filter(|c| !c.is_ascii_digit()).collect());
    }
    Some(f.replace(&n, "{v}"))
}

fn sorted(v: &[String]) -> Vec<String> {
    let mut v = v.to_vec();
    v.sort();
    v
}

/// The numbers of a version (`v5.6.2-SNAPSHOT` → `[5, 6, 2]`), to compare releases whose upload
/// dates mislead (fixes for an older line published after a newer release).
fn version_key(number: &str) -> Option<Vec<u64>> {
    let start = number.find(|c: char| c.is_ascii_digit())?;
    let run: String = number[start..].chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let key: Vec<u64> = run.split('.').filter(|p| !p.is_empty()).map(|p| p.parse().ok()).collect::<Option<_>>()?;
    (!key.is_empty()).then_some(key)
}

/// Whether `a` is a newer release than `b`: by version number when both have one and they differ,
/// else by upload date.
fn newer(a: &VersionInfo, b: &VersionInfo) -> std::cmp::Ordering {
    match (version_key(&a.number), version_key(&b.number)) {
        (Some(x), Some(y)) if x != y => x.cmp(&y),
        _ => a.date.cmp(&b.date),
    }
}

/// The newest release that runs where `installed` runs (one of its loaders), on a channel at least
/// as stable, and actually newer; of that release's files the same variant as `installed` (same
/// loaders, same kind of file name). The variant only decides between files of one release: a
/// project that renames its jar (`orebfuscator-plugin-5.6.1.jar` → `orebfuscator-bukkit-5.6.2.jar`)
/// or adds a loader still gets its newest release offered.
pub fn pick_update(installed: &VersionInfo, candidates: &[VersionInfo]) -> Option<VersionInfo> {
    if installed.store == Store::Spigot {
        let latest = candidates.first()?;
        return (latest.number != installed.number && !latest.number.is_empty()).then(|| latest.clone());
    }
    let max_channel = channel_rank(&installed.channel);
    let runs_here = |c: &VersionInfo| installed.loaders.is_empty() || c.loaders.is_empty() || c.loaders.iter().any(|l| installed.loaders.contains(l));
    let pool: Vec<&VersionInfo> = candidates.iter().filter(|c| c.id != installed.id && channel_rank(&c.channel) <= max_channel && runs_here(c)).collect();
    let newest = pool.iter().copied().max_by(|a, b| newer(a, b))?;
    let release: Vec<&VersionInfo> = pool.iter().copied().filter(|c| c.number == newest.number).collect();
    let pattern = file_pattern(installed.file_name.as_deref(), &installed.number);
    let same_loaders = |c: &&VersionInfo| sorted(&c.loaders) == sorted(&installed.loaders);
    let same_pattern = |c: &&VersionInfo| file_pattern(c.file_name.as_deref(), &c.number) == pattern;
    let best = release
        .iter()
        .copied()
        .find(|c| same_loaders(c) && same_pattern(c))
        .or_else(|| release.iter().copied().find(same_loaders))
        .or_else(|| release.iter().copied().find(same_pattern))
        .unwrap_or(newest);
    if best.number == installed.number {
        return None;
    }
    match (version_key(&best.number), version_key(&installed.number)) {
        (Some(b), Some(i)) if b != i => (b > i).then(|| best.clone()),
        _ => (installed.date.is_empty() || best.date > installed.date).then(|| best.clone()),
    }
}

async fn find_update(
    http: &reqwest::Client,
    state: &shared::State,
    kt: &KindTarget,
    mc: Option<&str>,
    cf_key: Option<&str>,
    installed: &VersionInfo,
    refresh: bool,
) -> anyhow::Result<Option<VersionInfo>> {
    let list = candidates(http, state, kt, mc, cf_key, installed.store, &installed.project_id, refresh).await?;
    Ok(pick_update(installed, &list))
}

/// The version to install for a project: the newest compatible release (else pre-release), and of
/// the files published for that version the one for the most specific loader of this server.
pub fn pick_install(candidates: &[VersionInfo], kt: &KindTarget) -> Option<VersionInfo> {
    let best_channel = candidates.iter().map(|c| channel_rank(&c.channel)).min()?;
    let pool: Vec<&VersionInfo> = candidates.iter().filter(|c| channel_rank(&c.channel) == best_channel).collect();
    let newest = pool.iter().max_by(|a, b| a.date.cmp(&b.date))?;
    let rank = |v: &VersionInfo| v.loaders.iter().filter_map(|l| kt.loaders.iter().position(|k| k == l)).min().unwrap_or(usize::MAX);
    pool.iter()
        .filter(|c| c.number == newest.number)
        .min_by(|a, b| rank(a).cmp(&rank(b)).then(b.date.cmp(&a.date)))
        .map(|v| (*v).clone())
}

// ------------------------------------------------------------------------------------------------
// search

#[derive(Deserialize, Clone, Debug, utoipa::ToSchema)]
pub struct SearchQuery {
    pub store: Store,
    pub kind: Kind,
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub sort: String,
    #[serde(default)]
    pub offset: u64,
    #[serde(default = "default_limit")]
    pub limit: u64,
    /// comma separated
    #[serde(default)]
    pub categories: String,
    /// comma separated; empty = this server's loaders
    #[serde(default)]
    pub loaders: String,
    /// empty = this server's version
    #[serde(default)]
    pub version: String,
    /// comma separated `client`, `server`
    #[serde(default)]
    pub environments: String,
    #[serde(default)]
    pub open_source: bool,
    /// Don't limit to this server's loaders and version.
    #[serde(default)]
    pub show_unsupported: bool,
    #[serde(default)]
    pub hide_installed: bool,
    /// SpigotMC: search the description instead of the name
    #[serde(default)]
    pub in_description: bool,
    /// SpigotMC: only resources tested on the server's version
    #[serde(default)]
    pub tested: bool,
    /// SpigotMC: include premium resources (they can't be installed from the panel)
    #[serde(default)]
    pub premium: bool,
}

fn default_limit() -> u64 {
    20
}

fn split(s: &str) -> Vec<String> {
    s.split(',').map(str::trim).filter(|s| !s.is_empty() && s.len() <= 64).map(str::to_string).collect()
}

/// Installed projects of a kind by (store, project id), and by the ids/names in their files.
async fn installed_index(ctx: &Ctx, kind: Kind) -> (HashMap<(Store, String), InstalledRef>, HashMap<String, InstalledRef>) {
    let mut by_project = HashMap::new();
    let mut names = HashMap::new();
    if let Ok(items) = installed(ctx, kind, false, false).await {
        for i in items {
            let r = InstalledRef { file: i.file.clone(), version: i.version.as_ref().map(|v| v.number.clone()).or(i.meta.version.clone()), enabled: i.enabled };
            if let Some(v) = &i.version {
                by_project.insert((v.store, v.project_id.clone()), r.clone());
            }
            if let Some(p) = &i.project {
                by_project.insert((p.store, p.id.clone()), r.clone());
                by_project.insert((p.store, p.slug.clone()), r.clone());
            }
            for n in [&i.meta.id, &i.meta.name].into_iter().flatten() {
                names.insert(n.to_lowercase(), r.clone());
            }
        }
    }
    (by_project, names)
}

pub async fn search(ctx: &Ctx, q: &SearchQuery) -> anyhow::Result<SearchPage> {
    let target = target(ctx, false).await?;
    let kt = target.kind(q.kind)?.clone();
    if !kt.stores.contains(&q.store) {
        anyhow::bail!("{} doesn't offer these for this server", q.store.as_str());
    }
    let http = client(ctx);
    let state = &ctx.state;
    let mc = if q.version.is_empty() { target.minecraft_version.clone().unwrap_or_default() } else { q.version.clone() };
    let loaders = if q.loaders.is_empty() { kt.loaders.clone() } else { split(&q.loaders) };
    let (limit, offset) = (q.limit.clamp(1, 50), q.offset.min(10_000));
    let (index, names) = installed_index(ctx, q.kind).await;

    // hiding installed ones filters the requested page (asking for more would make pages overlap)
    let mut page = match q.store {
        Store::Modrinth => {
            let categories = split(&q.categories);
            let environments = split(&q.environments);
            let empty: Vec<String> = Vec::new();
            let versions = if mc.is_empty() { Vec::new() } else { vec![mc.clone()] };
            modrinth::search(
                http,
                state,
                &modrinth::SearchParams {
                    kind: q.kind,
                    query: &q.query,
                    sort: &q.sort,
                    offset,
                    limit,
                    categories: &categories,
                    loaders: if q.show_unsupported { &empty } else { &loaders },
                    game_versions: if q.show_unsupported { &empty } else { &versions },
                    environments: &environments,
                    open_source: q.open_source,
                },
            )
            .await?
        }
        Store::Hangar => {
            let platform = kt.hangar_platform.clone().unwrap_or_default();
            hangar::search(
                http,
                state,
                &hangar::SearchParams {
                    query: &q.query,
                    platform: if q.show_unsupported { "" } else { &platform },
                    version: if q.show_unsupported || platform != "PAPER" { "" } else { &mc },
                    category: &q.categories,
                    sort: &q.sort,
                    offset,
                    limit: limit.min(25),
                },
            )
            .await?
        }
        Store::Curseforge => {
            let key = curseforge_key(ctx).await.ok_or_else(|| anyhow::anyhow!("set a CurseForge API key in the content settings to search CurseForge"))?;
            let loader = if q.show_unsupported || !matches!(q.kind, Kind::Mod | Kind::Modpack) {
                None
            } else {
                loaders.iter().find_map(|l| curseforge::loader_type(l))
            };
            curseforge::search(
                http,
                state,
                &key,
                &curseforge::SearchParams {
                    kind: q.kind,
                    query: &q.query,
                    game_version: if q.show_unsupported { "" } else { &mc },
                    loader,
                    category: q.categories.parse().ok(),
                    sort: &q.sort,
                    offset,
                    limit,
                },
            )
            .await?
        }
        Store::Spigot => {
            spigot::search(
                http,
                state,
                &spigot::SearchParams {
                    query: &q.query,
                    in_description: q.in_description,
                    category: q.categories.parse().ok(),
                    tested: q.tested.then(|| spigot::tested_version(&mc)).filter(|v| !v.is_empty()),
                    premium: q.premium,
                    sort: &q.sort,
                    offset,
                    limit,
                },
            )
            .await?
        }
    };

    for hit in page.hits.iter_mut() {
        hit.installed = index
            .get(&(hit.store, hit.id.clone()))
            .or_else(|| index.get(&(hit.store, hit.slug.clone())))
            .cloned();
        // stores without hashes (SpigotMC): fall back to the plugin's own name
        // a file known under another store (or none, like SpigotMC): match the plugin's own name
        if hit.installed.is_none() {
            hit.installed = names.get(&hit.title.to_lowercase()).or_else(|| names.get(&hit.slug.to_lowercase())).cloned();
        }
        hit.compatible = match hit.store {
            Store::Modrinth => {
                hit.loaders.iter().any(|l| kt.loaders.contains(l)) && (mc.is_empty() || hit.game_versions.is_empty() || hit.game_versions.contains(&mc))
            }
            Store::Hangar => mc.is_empty() || hit.game_versions.is_empty() || hit.game_versions.contains(&mc),
            _ => true,
        };
    }
    if q.hide_installed {
        // the total stays the store's: pages keep their place, some just show fewer projects
        page.hits.retain(|h| h.installed.is_none());
    }
    Ok(page)
}

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct ProjectDetail {
    pub project: Hit,
    /// The project's page: description, images and links.
    pub page: ProjectPage,
    /// Every version (newest first), with `compatible` versions marked.
    pub versions: Vec<VersionView>,
    /// What "Install" picks.
    pub recommended: Option<String>,
}

#[derive(Serialize, Clone, Debug, Default, utoipa::ToSchema)]
pub struct ProjectPage {
    /// The long description: Markdown (Modrinth, Hangar; may hold HTML) or HTML (CurseForge, SpigotMC).
    pub body: Option<String>,
    /// `markdown` or `html`
    pub body_format: &'static str,
    pub gallery: Vec<GalleryImage>,
    pub links: Vec<ProjectLink>,
}

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct GalleryImage {
    pub url: String,
    /// A smaller copy, when the store has one.
    pub thumbnail: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
}

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct ProjectLink {
    /// `website`, `source`, `issues`, `wiki`, `discord`, `donate` or `other`
    pub kind: &'static str,
    pub url: String,
    /// The store's name for it (donation platforms, Hangar's own links).
    pub label: Option<String>,
}

impl ProjectLink {
    /// A link from the store, if it is a web address.
    pub fn new(kind: &'static str, url: Option<&str>, label: Option<&str>) -> Option<Self> {
        let url = url?.trim();
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            return None;
        }
        // Discord invites hide behind "Support" or "Chat" links
        let kind = if kind == "other" && (url.contains("discord.gg/") || url.contains("discord.com/invite")) { "discord" } else { kind };
        Some(Self { kind, url: url.to_string(), label: label.map(str::to_string).filter(|l| !l.is_empty()) })
    }

    /// A link by its name on the store (`Issues`, `Source code`, `Wiki`, …).
    pub fn named(name: &str, url: Option<&str>) -> Option<Self> {
        let n = name.to_lowercase();
        let kind = match () {
            _ if n.contains("issue") || n.contains("bug") => "issues",
            _ if n.contains("source") || n.contains("github") || n.contains("code") => "source",
            _ if n.contains("wiki") || n.contains("doc") => "wiki",
            _ if n.contains("discord") => "discord",
            _ if n.contains("donat") || n.contains("sponsor") || n.contains("patreon") || n.contains("ko-fi") => "donate",
            _ if n.contains("home") || n.contains("website") || n.contains("site") => "website",
            _ => "other",
        };
        Self::new(kind, url, Some(name))
    }
}

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct VersionView {
    #[serde(flatten)]
    pub version: VersionInfo,
    pub compatible: bool,
}

pub async fn project(ctx: &Ctx, store: Store, kind: Kind, id: &str) -> anyhow::Result<ProjectDetail> {
    let target = target(ctx, false).await?;
    let kt = target.kind(kind)?.clone();
    let http = client(ctx);
    let state = &ctx.state;
    let key = curseforge_key(ctx).await;
    let mc = target.minecraft_version.as_deref();
    let mut project = match store {
        Store::Modrinth => modrinth::project(http, state, id, kind).await?,
        Store::Hangar => hangar::project(http, state, id).await?,
        Store::Curseforge => curseforge::project(http, state, key.as_deref().ok_or_else(|| anyhow::anyhow!("no CurseForge API key set"))?, id, kind).await?,
        Store::Spigot => spigot::project(http, state, id).await?,
    };
    let all = match store {
        Store::Modrinth => modrinth::versions(http, state, &project.id, &[], &[], false).await?,
        Store::Hangar => hangar::versions(http, state, &project.slug, "", 2, false).await?,
        Store::Curseforge => curseforge::versions(http, state, key.as_deref().unwrap_or_default(), &project.id, "", None, false).await?,
        Store::Spigot => spigot::versions(http, state, &project.id, false).await?,
    };
    let compatible: Vec<VersionInfo> = all
        .iter()
        .filter(|v| compatible(v, &kt, mc, store) && (store != Store::Hangar || kt.hangar_platform.as_deref().is_some_and(|p| v.loaders.contains(&p.to_lowercase()))))
        .cloned()
        .collect();
    let recommended = pick_install(&compatible, &kt).map(|v| v.id);
    // the page is extra: a store that fails to deliver it still shows the versions
    let page = match store {
        Store::Modrinth => modrinth::page(http, state, id).await,
        Store::Hangar => hangar::page(http, state, id).await,
        Store::Curseforge => curseforge::page(http, state, key.as_deref().unwrap_or_default(), &project.id).await,
        Store::Spigot => spigot::page(http, state, id).await,
    }
    .unwrap_or_else(|e| {
        tracing::debug!("project page of {id}: {e:#}");
        ProjectPage::default()
    });
    let (index, names) = installed_index(ctx, kind).await;
    project.installed = index.get(&(store, project.id.clone())).or_else(|| index.get(&(store, project.slug.clone()))).cloned();
    if project.installed.is_none() {
        project.installed = names.get(&project.title.to_lowercase()).or_else(|| names.get(&project.slug.to_lowercase())).cloned();
    }
    project.compatible = !compatible.is_empty();
    let ids: HashSet<String> = compatible.iter().map(|v| v.id.clone()).collect();
    let mut versions: Vec<VersionView> = all.into_iter().map(|v| VersionView { compatible: ids.contains(&v.id), version: v }).collect();
    versions.sort_by(|a, b| b.version.date.cmp(&a.version.date));
    versions.truncate(200);
    Ok(ProjectDetail { project, page, versions, recommended })
}

// ------------------------------------------------------------------------------------------------
// changelogs

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct ChangelogEntry {
    pub id: String,
    pub name: String,
    pub date: String,
    /// Markdown (Modrinth, Hangar) or plain text (CurseForge's HTML, converted).
    pub changelog: Option<String>,
}

/// HTML as plain text: tags out, line breaks for blocks, the common entities decoded.
pub fn html_to_text(html: &str) -> String {
    let mut out = String::new();
    let mut tag = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match (in_tag, c) {
            (false, '<') => {
                in_tag = true;
                tag.clear();
            }
            (true, '>') => {
                in_tag = false;
                let name = tag.trim_start_matches('/').split([' ', '/']).next().unwrap_or("").to_lowercase();
                match name.as_str() {
                    "br" | "p" | "div" | "h1" | "h2" | "h3" | "h4" | "tr" => out.push('\n'),
                    "li" if !tag.starts_with('/') => out.push_str("\n- "),
                    _ => {}
                }
            }
            (true, c) => tag.push(c),
            (false, c) => out.push(c),
        }
    }
    let out = out
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&");
    // at most one empty line in a row
    let mut text = String::new();
    let mut blank = 0;
    for line in out.lines() {
        let line = line.trim_end();
        if line.trim().is_empty() {
            blank += 1;
            if blank > 1 {
                continue;
            }
        } else {
            blank = 0;
        }
        text.push_str(line);
        text.push('\n');
    }
    text.trim().to_string()
}

/// The versions after `from` up to `to` (the newest if not given), newest first, with their
/// changelogs (at most 15). Only versions sharing a loader and a Minecraft version with `to`
/// count (one changelog per release, not one per loader or game version build).
pub async fn changelog(ctx: &Ctx, store: Store, kind: Kind, project_id: &str, from: Option<&str>, to: Option<&str>) -> anyhow::Result<Vec<ChangelogEntry>> {
    let detail = project(ctx, store, kind, project_id).await?;
    let all: Vec<VersionInfo> = detail.versions.into_iter().map(|v| v.version).collect();
    let to_v = match to {
        Some(id) => all.iter().find(|v| v.id == id).cloned(),
        None => all.first().cloned(),
    }
    .ok_or_else(|| anyhow::anyhow!("unknown version"))?;
    let from_date = from.and_then(|id| all.iter().find(|v| v.id == id)).map(|v| v.date.clone());
    let mut picked: Vec<VersionInfo> = all
        .iter()
        .filter(|v| v.date <= to_v.date && from_date.as_ref().is_none_or(|f| v.date > *f))
        .filter(|v| to_v.loaders.is_empty() || v.loaders.is_empty() || v.loaders.iter().any(|l| to_v.loaders.contains(l)))
        // builds of the same release line (stores publish one per Minecraft version)
        .filter(|v| to_v.game_versions.is_empty() || v.game_versions.is_empty() || v.game_versions.iter().any(|g| to_v.game_versions.contains(g)))
        .cloned()
        .collect();
    picked.sort_by(|a, b| b.date.cmp(&a.date));
    picked.truncate(if from_date.is_some() { 15 } else { 5 });
    let http = client(ctx);
    let key = curseforge_key(ctx).await;
    let mut out = Vec::new();
    for v in picked {
        let text = match store {
            Store::Modrinth => modrinth::version(http, &ctx.state, &v.id).await.ok().and_then(|f| f.changelog),
            Store::Curseforge => match &key {
                Some(k) => curseforge::changelog(http, &ctx.state, k, project_id, &v.id).await.ok().map(|h| html_to_text(&h)),
                None => None,
            },
            _ => v.changelog.clone(),
        };
        out.push(ChangelogEntry { id: v.id, name: v.name, date: v.date, changelog: text.filter(|t| !t.trim().is_empty()) });
    }
    Ok(out)
}

// ------------------------------------------------------------------------------------------------
// install, update, enable/disable, remove

#[derive(Deserialize, Clone, Debug, utoipa::ToSchema)]
pub struct InstallRequest {
    pub store: Store,
    pub kind: Kind,
    pub project_id: String,
    /// A specific version (else the newest compatible one).
    pub version_id: Option<String>,
    /// Installed file this replaces (updates).
    pub replace: Option<String>,
    #[serde(default = "yes")]
    pub dependencies: bool,
    #[serde(default)]
    pub dry_run: bool,
}

fn yes() -> bool {
    true
}

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct PlanItem {
    pub store: Store,
    pub project_id: String,
    pub title: String,
    pub icon_url: Option<String>,
    pub version_id: String,
    pub version: String,
    pub file_name: String,
    pub size: Option<u64>,
    pub replaces: Option<String>,
    pub dependency: bool,
}

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct ManualItem {
    pub title: String,
    pub url: Option<String>,
    pub reason: String,
}

#[derive(Serialize, Clone, Debug, Default, utoipa::ToSchema)]
pub struct Plan {
    pub items: Vec<PlanItem>,
    /// Required dependencies the panel can't install (premium, hosted elsewhere, not found).
    pub manual: Vec<ManualItem>,
    /// Required dependencies that are already installed.
    pub satisfied: Vec<String>,
    /// Files written (after a real install).
    pub written: Vec<String>,
}

const MAX_DOWNLOAD: u64 = 256 * 1024 * 1024;

fn safe_file_name(name: &str, kind: Kind) -> anyhow::Result<String> {
    let name = name.trim();
    let ok_ext = match kind {
        Kind::Plugin | Kind::Mod => name.to_lowercase().ends_with(".jar"),
        Kind::Datapack => name.to_lowercase().ends_with(".zip") || name.to_lowercase().ends_with(".jar"),
        Kind::Modpack => false,
    };
    if !fs::safe_segment(name) || name.starts_with('.') || name.len() > 200 || !ok_ext {
        anyhow::bail!("refusing to write the file name {name:?}");
    }
    Ok(name.to_string())
}

struct Resolved {
    title: String,
    icon: Option<String>,
    version: VersionInfo,
}

async fn resolve(
    ctx: &Ctx,
    kt: &KindTarget,
    mc: Option<&str>,
    cf_key: Option<&str>,
    store: Store,
    project_id: &str,
    version_id: Option<&str>,
) -> anyhow::Result<Resolved> {
    let http = client(ctx);
    let state = &ctx.state;
    let project = match store {
        Store::Modrinth => modrinth::project(http, state, project_id, kt.kind).await?,
        Store::Hangar => hangar::project(http, state, project_id).await?,
        Store::Curseforge => curseforge::project(http, state, cf_key.ok_or_else(|| anyhow::anyhow!("no CurseForge API key set"))?, project_id, kt.kind).await?,
        Store::Spigot => spigot::project(http, state, project_id).await?,
    };
    let version = match version_id {
        Some(v) => match store {
            Store::Modrinth => modrinth::version(http, state, v).await?,
            Store::Curseforge => curseforge::file(http, state, cf_key.unwrap_or_default(), &project.id, v).await?,
            Store::Hangar => {
                // a version released since the list was cached is only in a fresh one
                let cached = hangar::versions(http, state, &project.slug, "", 4, false).await?.into_iter().find(|x| x.id == v);
                match cached {
                    Some(x) => x,
                    None => hangar::versions(http, state, &project.slug, "", 4, true)
                        .await?
                        .into_iter()
                        .find(|x| x.id == v)
                        .ok_or_else(|| anyhow::anyhow!("version not found"))?,
                }
            }
            Store::Spigot => spigot::versions(http, state, &project.id, false).await?.into_iter().next().ok_or_else(|| anyhow::anyhow!("version not found"))?,
        },
        None => {
            let list = candidates(http, state, kt, mc, cf_key, store, if store == Store::Hangar { &project.slug } else { &project.id }, false).await?;
            let list: Vec<VersionInfo> = if store == Store::Hangar {
                list.into_iter().filter(|v| mc.is_none_or(|m| v.game_versions.iter().any(|g| g == m))).collect()
            } else {
                list
            };
            pick_install(&list, kt).ok_or_else(|| {
                anyhow::anyhow!(
                    "{} has no version for {} {}",
                    project.title,
                    kt.loaders.first().map(String::as_str).unwrap_or("this server"),
                    mc.unwrap_or_default()
                )
            })?
        }
    };
    Ok(Resolved { title: project.title, icon: project.icon_url, version })
}

pub async fn plan(ctx: &Ctx, req: &InstallRequest) -> anyhow::Result<Plan> {
    let target = target(ctx, false).await?;
    let kt = target.kind(req.kind)?.clone();
    if !kt.stores.contains(&req.store) {
        anyhow::bail!("{} doesn't offer these for this server", req.store.as_str());
    }
    let mc = target.minecraft_version.as_deref();
    let cf_key = curseforge_key(ctx).await;
    let installed = installed(ctx, req.kind, false, false).await.unwrap_or_default();
    let installed_projects: HashSet<(Store, String)> = installed
        .iter()
        .flat_map(|i| {
            let mut v = Vec::new();
            if let Some(x) = &i.version {
                v.push((x.store, x.project_id.clone()));
            }
            if let Some(p) = &i.project {
                v.push((p.store, p.id.clone()));
                v.push((p.store, p.slug.clone()));
            }
            v
        })
        .collect();
    let installed_names: HashSet<String> = installed.iter().flat_map(|i| [i.meta.id.clone(), i.meta.name.clone()]).flatten().map(|n| n.to_lowercase()).collect();

    let mut plan = Plan::default();
    let mut seen: HashSet<(Store, String)> = HashSet::new();
    // (store, project, version, depth, is dependency)
    let mut queue: Vec<(Store, String, Option<String>, u8, bool)> = vec![(req.store, req.project_id.clone(), req.version_id.clone(), 0, false)];
    while let Some((store, project, version, depth, dependency)) = queue.pop() {
        if plan.items.len() >= 25 || !seen.insert((store, project.clone())) {
            continue;
        }
        if dependency && installed_projects.contains(&(store, project.clone())) {
            plan.satisfied.push(project.clone());
            continue;
        }
        let resolved = match resolve(ctx, &kt, mc, cf_key.as_deref(), store, &project, version.as_deref()).await {
            Ok(r) => r,
            Err(e) if dependency => {
                plan.manual.push(ManualItem { title: project.clone(), url: None, reason: format!("{e:#}") });
                continue;
            }
            Err(e) => return Err(e),
        };
        if dependency && (installed_names.contains(&resolved.title.to_lowercase())) {
            plan.satisfied.push(resolved.title.clone());
            continue;
        }
        let v = &resolved.version;
        let Some(file_name) = v.file_name.clone().filter(|_| v.download.is_some()) else {
            let item = ManualItem {
                title: resolved.title.clone(),
                url: v.external_url.clone(),
                reason: "not downloadable from the panel (premium, hosted elsewhere or the author disallows it)".into(),
            };
            if dependency {
                plan.manual.push(item);
                continue;
            }
            anyhow::bail!("{}: {}", item.title, item.reason);
        };
        let file_name = safe_file_name(&file_name, req.kind)?;
        if req.dependencies && depth < 4 {
            for d in v.dependencies.iter().filter(|d| d.kind == "required") {
                // Hangar names dependencies by numeric project id or plain name
                queue.push((store, d.project_id.clone(), d.version_id.clone(), depth + 1, true));
            }
        }
        plan.items.push(PlanItem {
            store,
            project_id: v.project_id.clone(),
            title: resolved.title,
            icon_url: resolved.icon,
            version_id: v.id.clone(),
            version: v.number.clone(),
            file_name,
            size: v.size,
            replaces: if dependency { None } else { req.replace.clone() },
            dependency,
        });
    }
    // dependencies first
    plan.items.reverse();
    Ok(plan)
}

fn verify(bytes: &[u8], d: &Download) -> anyhow::Result<()> {
    use sha2::Digest;
    if let Some(h) = &d.sha512
        && !hex::encode(sha2::Sha512::digest(bytes)).eq_ignore_ascii_case(h)
    {
        anyhow::bail!("the download doesn't match its SHA-512");
    }
    if let Some(h) = &d.sha256
        && !hex::encode(sha2::Sha256::digest(bytes)).eq_ignore_ascii_case(h)
    {
        anyhow::bail!("the download doesn't match its SHA-256");
    }
    if d.sha512.is_none()
        && let Some(h) = &d.sha1
        && !hex::encode(sha1::Sha1::digest(bytes)).eq_ignore_ascii_case(h)
    {
        anyhow::bail!("the download doesn't match its SHA-1");
    }
    if let Some(f) = d.fingerprint
        && jar::curseforge_fingerprint(bytes) != f
    {
        anyhow::bail!("the download doesn't match its fingerprint");
    }
    Ok(())
}

pub async fn install(ctx: &Ctx, req: &InstallRequest) -> anyhow::Result<Plan> {
    let mut plan = plan(ctx, req).await?;
    if req.dry_run {
        return Ok(plan);
    }
    let target = target(ctx, false).await?;
    let kt = target.kind(req.kind)?.clone();
    let mc = target.minecraft_version.as_deref();
    let cf_key = curseforge_key(ctx).await;
    let fs: &dyn ServerFs = &ctx.fs;
    fs.create_dir(&kt.folder).await.ok();
    let existing: Vec<String> = fs.list(&kt.folder).await?.unwrap_or_default().into_iter().map(|e| e.name).collect();
    for item in &plan.items {
        let resolved = resolve(ctx, &kt, mc, cf_key.as_deref(), item.store, &item.project_id, Some(&item.version_id)).await?;
        let download = resolved.version.download.clone().ok_or_else(|| anyhow::anyhow!("{}: no download", item.title))?;
        let bytes = http::download(client(ctx), &download.url, MAX_DOWNLOAD).await?;
        verify(&bytes, &download).map_err(|e| anyhow::anyhow!("{}: {e}", item.title))?;
        use sha2::Digest;
        let sha256 = hex::encode(sha2::Sha256::digest(&bytes));
        // an update keeps a disabled file disabled
        let disabled = item.replaces.as_deref().is_some_and(|r| r.ends_with(DISABLED));
        let name = if disabled { format!("{}{DISABLED}", item.file_name) } else { item.file_name.clone() };
        fs.write(&fs::join(&[&kt.folder, &name]), bytes).await?;
        if let Some(old) = &item.replaces
            && old != &name
            && existing.contains(old)
            && fs::safe_segment(old)
        {
            fs.delete(&kt.folder, std::slice::from_ref(old)).await?;
        }
        settings::remember(
            &ctx.state,
            ctx.uuid(),
            &sha256,
            &settings::Source {
                store: item.store.as_str().into(),
                project_id: item.project_id.clone(),
                version_id: Some(item.version_id.clone()),
                version_name: Some(item.version.clone()),
            },
        )
        .await
        .ok();
        plan.written.push(name);
    }
    Ok(plan)
}

async fn existing(ctx: &Ctx, kind: Kind, file: &str) -> anyhow::Result<(KindTarget, fs::Entry)> {
    let target = target(ctx, false).await?;
    let kt = target.kind(kind)?.clone();
    if !fs::safe_segment(file) {
        anyhow::bail!("invalid file name");
    }
    let entry = ctx
        .fs
        .list(&kt.folder)
        .await?
        .unwrap_or_default()
        .into_iter()
        .find(|e| e.name == file && content_file(kind, &e.name, e.directory))
        .ok_or_else(|| anyhow::anyhow!("{file} not found"))?;
    Ok((kt, entry))
}

/// Enables or disables a file by adding or removing `.disabled`. Returns the new name.
pub async fn set_enabled(ctx: &Ctx, kind: Kind, file: &str, enabled: bool) -> anyhow::Result<String> {
    let (kt, entry) = existing(ctx, kind, file).await?;
    let is_enabled = !entry.name.ends_with(DISABLED);
    if is_enabled == enabled {
        return Ok(entry.name);
    }
    let to = if enabled { entry.name.trim_end_matches(DISABLED).to_string() } else { format!("{}{DISABLED}", entry.name) };
    ctx.fs.rename(&kt.folder, &entry.name, &to).await?;
    Ok(to)
}

pub async fn remove(ctx: &Ctx, kind: Kind, file: &str) -> anyhow::Result<()> {
    let (kt, entry) = existing(ctx, kind, file).await?;
    ctx.fs.delete(&kt.folder, &[entry.name]).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(id: &str, number: &str, loaders: &[&str], file: &str, date: &str, channel: &str) -> VersionInfo {
        VersionInfo {
            store: Store::Modrinth,
            project_id: "p".into(),
            id: id.into(),
            name: number.into(),
            number: number.into(),
            channel: channel.into(),
            date: date.into(),
            loaders: loaders.iter().map(|s| s.to_string()).collect(),
            game_versions: vec!["26.3".into()],
            file_name: Some(file.into()),
            size: None,
            download: None,
            external_url: None,
            dependencies: Vec::new(),
            changelog: None,
        }
    }

    fn commandapi() -> Vec<VersionInfo> {
        vec![
            v("a3", "12.1.0", &["velocity"], "CommandAPI-12.1.0-Velocity.jar", "2026-09-26T10:00:03Z", "release"),
            v("b3", "12.1.0", &["spigot"], "CommandAPI-12.1.0-Spigot.jar", "2026-09-26T10:00:02Z", "release"),
            v("c3", "12.1.0", &["folia", "paper"], "CommandAPI-12.1.0-Paper.jar", "2026-09-26T10:00:01Z", "release"),
            v("a2", "12.0.0", &["velocity"], "CommandAPI-12.0.0-Velocity.jar", "2026-07-28T10:00:03Z", "release"),
            v("b2", "12.0.0", &["spigot"], "CommandAPI-12.0.0-Spigot.jar", "2026-07-28T10:00:02Z", "release"),
            v("c2", "12.0.0", &["folia", "paper"], "CommandAPI-12.0.0-Paper.jar", "2026-07-28T10:00:01Z", "release"),
        ]
    }

    fn paper() -> KindTarget {
        kinds_for(Some("PAPER"), Some("world")).into_iter().next().unwrap()
    }

    #[test]
    fn update_keeps_the_variant() {
        let list = commandapi();
        // installed: the Paper build of 12.0.0
        let installed = list[5].clone();
        let up = pick_update(&installed, &list).unwrap();
        assert_eq!(up.id, "c3");
        // the newest Paper build installed: no update, even though the Spigot/Velocity files of the
        // same version are newer uploads
        let current = list[2].clone();
        assert!(pick_update(&current, &list).is_none());
        let spigot = list[1].clone();
        assert!(pick_update(&spigot, &list).is_none());
    }

    /// Orebfuscator on Modrinth: 5.6.2 renamed its jar and 5.6.0 added Purpur.
    fn orebfuscator() -> Vec<VersionInfo> {
        let all = ["bukkit", "folia", "paper", "purpur", "spigot"];
        vec![
            v("o562", "5.6.2", &all, "orebfuscator-bukkit-5.6.2.jar", "2026-09-19T17:48:24Z", "release"),
            v("o561", "5.6.1", &all, "orebfuscator-plugin-5.6.1.jar", "2026-06-16T23:05:58Z", "release"),
            v("o560", "5.6.0", &all, "orebfuscator-plugin-5.6.0.jar", "2026-04-06T11:24:08Z", "release"),
            v("o557", "5.5.7", &["bukkit", "folia", "paper", "spigot"], "orebfuscator-plugin-5.5.7.jar", "2025-12-12T20:59:39Z", "release"),
        ]
    }

    #[test]
    fn update_follows_a_renamed_jar() {
        let list = orebfuscator();
        // 5.6.0 and 5.6.1 installed: the renamed 5.6.2 is the update, not the old-named 5.6.1
        assert_eq!(pick_update(&list[2], &list).unwrap().id, "o562");
        assert_eq!(pick_update(&list[1], &list).unwrap().id, "o562");
        assert!(pick_update(&list[0], &list).is_none());
    }

    #[test]
    fn update_follows_an_added_loader() {
        // 5.5.7 lists no Purpur; 5.6.x does
        let list = orebfuscator();
        assert_eq!(pick_update(&list[3], &list).unwrap().id, "o562");
    }

    #[test]
    fn update_never_goes_back() {
        // a fix for the old line, uploaded after the new release
        let list = vec![
            v("n", "6.0.0", &["paper"], "x-6.0.0.jar", "2026-03-01T00:00:00Z", "release"),
            v("o", "5.9.9", &["paper"], "x-5.9.9.jar", "2026-04-01T00:00:00Z", "release"),
            v("m", "5.9.8", &["paper"], "x-5.9.8.jar", "2026-02-01T00:00:00Z", "release"),
        ];
        assert!(pick_update(&list[0], &list).is_none());
        assert_eq!(pick_update(&list[2], &list).unwrap().id, "n");
        assert_eq!(version_key("v5.6.2-SNAPSHOT"), Some(vec![5, 6, 2]));
        assert_eq!(version_key("build"), None);
    }

    #[test]
    fn install_prefers_the_servers_own_loader() {
        let list: Vec<VersionInfo> = commandapi().into_iter().filter(|x| compatible(x, &paper(), Some("26.3"), Store::Modrinth)).collect();
        assert_eq!(pick_install(&list, &paper()).unwrap().id, "c3");
        let spigot = kinds_for(Some("SPIGOT"), None).into_iter().next().unwrap();
        let list: Vec<VersionInfo> = commandapi().into_iter().filter(|x| compatible(x, &spigot, Some("26.3"), Store::Modrinth)).collect();
        assert_eq!(pick_install(&list, &spigot).unwrap().id, "b3");
    }

    #[test]
    fn betas_only_replace_betas() {
        let list = vec![
            v("r1", "1.0", &["paper"], "x-1.0.jar", "2026-01-01T00:00:00Z", "release"),
            v("b1", "1.1-beta", &["paper"], "x-1.1-beta.jar", "2026-02-01T00:00:00Z", "beta"),
        ];
        assert!(pick_update(&list[0], &list).is_none());
        assert_eq!(pick_install(&list, &paper()).unwrap().id, "r1");
    }

    #[test]
    fn folders() {
        assert!(safe_folder("plugins"));
        assert!(safe_folder("world/datapacks"));
        assert!(safe_folder("/custom/plugins/"));
        assert!(!safe_folder("../etc"));
        assert!(!safe_folder("a/../b"));
        assert!(!safe_folder(".hidden"));
        assert!(!safe_folder(""));
        assert!(!safe_folder("a\\b"));
    }

    #[test]
    fn changelog_html() {
        assert_eq!(html_to_text("<p>Fixed <b>crash</b> &amp; lag</p><ul><li>one</li><li>two</li></ul>"), "Fixed crash & lag\n\n- one\n- two");
        assert_eq!(html_to_text("<script>x</script>a"), "xa");
    }

    #[test]
    fn hybrids_get_plugins_and_mods() {
        let kinds: Vec<Kind> = kinds_for(Some("MAGMA"), Some("world")).iter().map(|k| k.kind).collect();
        assert_eq!(kinds, vec![Kind::Plugin, Kind::Mod, Kind::Datapack, Kind::Modpack]);
    }

    #[test]
    fn folia_is_strict() {
        let folia = kinds_for(Some("FOLIA"), Some("world")).into_iter().next().unwrap();
        assert_eq!(folia.loaders, vec!["folia"]);
        assert!(!compatible(&commandapi()[1], &folia, Some("26.3"), Store::Modrinth));
    }
}
