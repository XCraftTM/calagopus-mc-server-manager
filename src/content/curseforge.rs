//! [CurseForge](https://docs.curseforge.com/rest-api/) (needs an API key from
//! console.curseforge.com).

use super::{Dependency, Download, Hit, Kind, SearchPage, Store, VersionInfo, cached, cached_stale, http};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const API: &str = "https://api.curseforge.com/v1";
const MINECRAFT: u32 = 432;

pub fn class_id(kind: Kind) -> u32 {
    match kind {
        Kind::Plugin => 5,
        Kind::Mod => 6,
        Kind::Datapack => 6945,
        Kind::Modpack => 4471,
    }
}

fn class_path(kind: Kind) -> &'static str {
    match kind {
        Kind::Plugin => "bukkit-plugins",
        Kind::Mod => "mc-mods",
        Kind::Datapack => "data-packs",
        Kind::Modpack => "modpacks",
    }
}

/// CurseForge's mod loader type for a Modrinth-style loader name.
pub fn loader_type(loader: &str) -> Option<u32> {
    match loader {
        "forge" => Some(1),
        "fabric" => Some(4),
        "quilt" => Some(5),
        "neoforge" => Some(6),
        _ => None,
    }
}

/// Loader names CurseForge lists among a file's game versions.
fn loader_name(s: &str) -> Option<&'static str> {
    match s.to_lowercase().as_str() {
        "forge" => Some("forge"),
        "fabric" => Some("fabric"),
        "quilt" => Some("quilt"),
        "neoforge" => Some("neoforge"),
        "bukkit" => Some("bukkit"),
        _ => None,
    }
}

#[derive(Serialize, Deserialize)]
struct Raw(serde_json::Value);

fn headers(key: &str) -> Vec<(&'static str, String)> {
    vec![("x-api-key", key.to_string())]
}

fn mod_hit(m: &serde_json::Value, kind: Kind) -> Option<Hit> {
    let id = m["id"].as_u64()?.to_string();
    let slug = m["slug"].as_str().unwrap_or(&id).to_string();
    Some(Hit {
        store: Store::Curseforge,
        url: m["links"]["websiteUrl"]
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| format!("https://www.curseforge.com/minecraft/{}/{slug}", class_path(kind))),
        id,
        slug,
        title: m["name"].as_str().unwrap_or_default().to_string(),
        author: m["authors"].as_array().and_then(|a| a.first()).and_then(|a| a["name"].as_str()).map(str::to_string),
        description: m["summary"].as_str().unwrap_or_default().to_string(),
        icon_url: m["logo"]["thumbnailUrl"].as_str().map(str::to_string),
        downloads: m["downloadCount"].as_f64().unwrap_or(0.0) as u64,
        follows: m["thumbsUpCount"].as_u64(),
        updated: m["dateModified"].as_str().map(str::to_string),
        categories: m["categories"]
            .as_array()
            .map(|c| c.iter().filter_map(|c| c["name"].as_str().map(str::to_string)).collect())
            .unwrap_or_default(),
        loaders: Vec::new(),
        game_versions: m["latestFilesIndexes"]
            .as_array()
            .map(|f| {
                let mut v: Vec<String> = f.iter().filter_map(|i| i["gameVersion"].as_str().map(str::to_string)).collect();
                v.dedup();
                v
            })
            .unwrap_or_default(),
        client_side: None,
        server_side: None,
        downloadable: m["allowModDistribution"].as_bool().unwrap_or(true),
        price: None,
        installed: None,
        compatible: true,
        supports_server: None,
        newest_version: None,
    })
}

fn file_info(f: &serde_json::Value, project: &str) -> Option<VersionInfo> {
    let id = f["id"].as_u64()?.to_string();
    let versions: Vec<String> = f["gameVersions"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default();
    let loaders: Vec<String> = versions.iter().filter_map(|v| loader_name(v).map(str::to_string)).collect();
    let game_versions: Vec<String> = versions.iter().filter(|v| v.chars().next().is_some_and(|c| c.is_ascii_digit())).cloned().collect();
    let sha1 = f["hashes"].as_array().and_then(|h| h.iter().find(|h| h["algo"] == 1)).and_then(|h| h["value"].as_str()).map(str::to_string);
    let name = f["displayName"].as_str().unwrap_or_default().to_string();
    Some(VersionInfo {
        store: Store::Curseforge,
        project_id: project.to_string(),
        id,
        number: name.clone(),
        name,
        channel: match f["releaseType"].as_u64() {
            Some(2) => "beta".into(),
            Some(3) => "alpha".into(),
            _ => "release".into(),
        },
        date: f["fileDate"].as_str().unwrap_or_default().to_string(),
        loaders,
        game_versions,
        file_name: f["fileName"].as_str().map(str::to_string),
        size: f["fileLength"].as_u64(),
        download: f["downloadUrl"].as_str().map(|u| Download {
            url: u.to_string(),
            sha1,
            sha512: None,
            sha256: None,
            fingerprint: f["fileFingerprint"].as_u64().map(|v| v as u32),
        }),
        external_url: None,
        dependencies: f["dependencies"]
            .as_array()
            .map(|d| {
                d.iter()
                    .filter_map(|d| {
                        Some(Dependency {
                            project_id: d["modId"].as_u64()?.to_string(),
                            version_id: None,
                            name: None,
                            kind: match d["relationType"].as_u64() {
                                Some(3) => "required",
                                Some(1) => "embedded",
                                Some(5) => "incompatible",
                                _ => "optional",
                            }
                            .into(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default(),
        changelog: None,
    })
}

pub struct SearchParams<'a> {
    pub kind: Kind,
    pub query: &'a str,
    pub game_version: &'a str,
    pub loader: Option<u32>,
    pub category: Option<u64>,
    pub sort: &'a str,
    pub offset: u64,
    pub limit: u64,
}

pub async fn search(client: &reqwest::Client, state: &shared::State, key: &str, p: &SearchParams<'_>) -> anyhow::Result<SearchPage> {
    // sortField: 1 featured, 2 popularity, 3 last updated, 4 name, 6 total downloads, 11 release date
    let sort = match p.sort {
        "downloads" => 6,
        "updated" => 3,
        "newest" => 11,
        "follows" => 2,
        _ if p.query.is_empty() => 2,
        _ => 2,
    };
    let mut url = format!(
        "{API}/mods/search?gameId={MINECRAFT}&classId={}&sortField={sort}&sortOrder=desc&index={}&pageSize={}",
        class_id(p.kind),
        p.offset.min(9_950),
        p.limit.min(50)
    );
    if !p.query.is_empty() {
        url.push_str(&format!("&searchFilter={}", urlencoding::encode(p.query)));
    }
    if !p.game_version.is_empty() {
        url.push_str(&format!("&gameVersion={}", urlencoding::encode(p.game_version)));
    }
    if let Some(l) = p.loader {
        url.push_str(&format!("&modLoaderType={l}"));
    }
    if let Some(c) = p.category {
        url.push_str(&format!("&categoryId={c}"));
    }
    let cache_key = format!("dev.xcrafttm.mcmanager::cf::search::{url}");
    let (owned, headers) = (client.clone(), headers(key));
    let raw: Raw = cached_stale(state, &cache_key, 300, move || async move { Ok(Raw(http::get_json(&owned, &url, &headers).await?)) }).await?;
    Ok(SearchPage {
        total: raw.0["pagination"]["totalCount"].as_u64().unwrap_or(0).min(10_000),
        hits: raw.0["data"].as_array().map(|d| d.iter().filter_map(|m| mod_hit(m, p.kind)).collect()).unwrap_or_default(),
    })
}

pub async fn project(client: &reqwest::Client, state: &shared::State, key: &str, id: &str, kind: Kind) -> anyhow::Result<Hit> {
    let url = format!("{API}/mods/{}", urlencoding::encode(id));
    let cache_key = format!("dev.xcrafttm.mcmanager::cf::project::{id}");
    let raw: Raw = cached(state, &cache_key, 3600, false, || async { Ok(Raw(http::get_json(client, &url, &headers(key)).await?)) }).await?;
    mod_hit(&raw.0["data"], kind).ok_or_else(|| anyhow::anyhow!("unexpected CurseForge response"))
}

/// The project's description (HTML), screenshots and links.
pub async fn page(client: &reqwest::Client, state: &shared::State, key: &str, id: &str) -> anyhow::Result<super::ProjectPage> {
    use super::{GalleryImage, ProjectLink};
    if key.is_empty() {
        anyhow::bail!("no CurseForge API key set");
    }
    let url = format!("{API}/mods/{}", urlencoding::encode(id));
    let cache_key = format!("dev.xcrafttm.mcmanager::cf::project::{id}");
    let raw: Raw = cached(state, &cache_key, 3600, false, || async { Ok(Raw(http::get_json(client, &url, &headers(key)).await?)) }).await?;
    let m = &raw.0["data"];
    let desc_url = format!("{API}/mods/{}/description", urlencoding::encode(id));
    let desc_key = format!("dev.xcrafttm.mcmanager::cf::description::{id}");
    let desc: Raw = cached(state, &desc_key, 3600, false, || async { Ok(Raw(http::get_json(client, &desc_url, &headers(key)).await?)) }).await?;
    let gallery = m["screenshots"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| {
            Some(GalleryImage {
                url: s["url"].as_str()?.to_string(),
                thumbnail: s["thumbnailUrl"].as_str().map(str::to_string),
                title: s["title"].as_str().map(str::to_string),
                description: s["description"].as_str().map(str::to_string),
            })
        })
        .collect();
    let l = &m["links"];
    let links = [("source", l["sourceUrl"].as_str()), ("issues", l["issuesUrl"].as_str()), ("wiki", l["wikiUrl"].as_str())]
        .into_iter()
        .filter_map(|(k, u)| ProjectLink::new(k, u, None))
        .collect();
    Ok(super::ProjectPage { body: desc.0["data"].as_str().map(str::to_string), body_format: "html", gallery, links })
}

pub async fn projects(client: &reqwest::Client, state: &shared::State, key: &str, ids: &[String], kind: Kind) -> anyhow::Result<Vec<Hit>> {
    let ids: Vec<u64> = ids.iter().filter_map(|i| i.parse().ok()).collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let cache_key = format!("dev.xcrafttm.mcmanager::cf::projects::{ids:?}");
    let raw: Raw = cached(state, &cache_key, 3600, false, || async {
        Ok(Raw(http::post_json(client, &format!("{API}/mods"), &headers(key), &serde_json::json!({ "modIds": ids })).await?))
    })
    .await?;
    Ok(raw.0["data"].as_array().map(|d| d.iter().filter_map(|m| mod_hit(m, kind)).collect()).unwrap_or_default())
}

/// Files of a project, newest first.
pub async fn versions(
    client: &reqwest::Client,
    state: &shared::State,
    key: &str,
    project: &str,
    game_version: &str,
    loader: Option<u32>,
    refresh: bool,
) -> anyhow::Result<Vec<VersionInfo>> {
    let mut url = format!("{API}/mods/{}/files?pageSize=50", urlencoding::encode(project));
    if !game_version.is_empty() {
        url.push_str(&format!("&gameVersion={}", urlencoding::encode(game_version)));
    }
    if let Some(l) = loader {
        url.push_str(&format!("&modLoaderType={l}"));
    }
    let cache_key = format!("dev.xcrafttm.mcmanager::cf::files::{url}");
    let raw: Raw = cached(state, &cache_key, 900, refresh, || async { Ok(Raw(http::get_json(client, &url, &headers(key)).await?)) }).await?;
    let mut out: Vec<VersionInfo> = raw.0["data"].as_array().map(|d| d.iter().filter_map(|f| file_info(f, project)).collect()).unwrap_or_default();
    out.sort_by(|a, b| b.date.cmp(&a.date));
    Ok(out)
}

pub async fn file(client: &reqwest::Client, state: &shared::State, key: &str, project: &str, file: &str) -> anyhow::Result<VersionInfo> {
    let url = format!("{API}/mods/{}/files/{}", urlencoding::encode(project), urlencoding::encode(file));
    let cache_key = format!("dev.xcrafttm.mcmanager::cf::file::{project}::{file}");
    let raw: Raw = cached(state, &cache_key, 86400, false, || async { Ok(Raw(http::get_json(client, &url, &headers(key)).await?)) }).await?;
    file_info(&raw.0["data"], project).ok_or_else(|| anyhow::anyhow!("unexpected CurseForge response"))
}

/// Installed files by CurseForge fingerprint → (project id, the file).
pub async fn by_fingerprints(
    client: &reqwest::Client,
    state: &shared::State,
    key: &str,
    fingerprints: &[u32],
) -> anyhow::Result<HashMap<u32, VersionInfo>> {
    let mut out = HashMap::new();
    let mut missing = Vec::new();
    for f in fingerprints {
        let ck = format!("dev.xcrafttm.mcmanager::cf::fp::{f}");
        match state.cache.get::<String>(&ck).await {
            Ok(Some(s)) => {
                if let Ok(Some(v)) = serde_json::from_str::<Option<serde_json::Value>>(&s)
                    && let Some(info) = file_info(&v, &v["modId"].as_u64().unwrap_or(0).to_string())
                {
                    out.insert(*f, info);
                }
            }
            _ => missing.push(*f),
        }
    }
    for chunk in missing.chunks(200) {
        let raw: serde_json::Value = http::post_json(
            client,
            &format!("{API}/fingerprints/{MINECRAFT}"),
            &headers(key),
            &serde_json::json!({ "fingerprints": chunk }),
        )
        .await?;
        let mut found: HashMap<u32, serde_json::Value> = HashMap::new();
        for m in raw["data"]["exactMatches"].as_array().cloned().unwrap_or_default() {
            if let Some(fp) = m["file"]["fileFingerprint"].as_u64() {
                found.insert(fp as u32, m["file"].clone());
            }
        }
        for f in chunk {
            let v = found.get(f).cloned();
            let _ = state
                .cache
                .set(&format!("dev.xcrafttm.mcmanager::cf::fp::{f}"), 6 * 3600, &serde_json::to_string(&v).unwrap_or_default())
                .await;
            if let Some(v) = v
                && let Some(info) = file_info(&v, &v["modId"].as_u64().unwrap_or(0).to_string())
            {
                out.insert(*f, info);
            }
        }
    }
    Ok(out)
}

#[derive(Serialize, Deserialize, Clone, Debug, utoipa::ToSchema)]
pub struct Category {
    pub id: u64,
    pub name: String,
    pub icon: Option<String>,
}

pub async fn categories(client: &reqwest::Client, state: &shared::State, key: &str, kind: Kind) -> anyhow::Result<Vec<Category>> {
    let url = format!("{API}/categories?gameId={MINECRAFT}&classId={}", class_id(kind));
    let cache_key = format!("dev.xcrafttm.mcmanager::cf::categories::{url}");
    let raw: Raw = cached(state, &cache_key, 86400, false, || async { Ok(Raw(http::get_json(client, &url, &headers(key)).await?)) }).await?;
    Ok(raw.0["data"]
        .as_array()
        .map(|d| {
            d.iter()
                .filter_map(|c| {
                    Some(Category {
                        id: c["id"].as_u64()?,
                        name: c["name"].as_str()?.to_string(),
                        icon: c["iconUrl"].as_str().map(str::to_string),
                    })
                })
                .collect()
        })
        .unwrap_or_default())
}

/// A file's raw API object (for fields the panel doesn't keep, like `serverPackFileId`).
pub async fn file_raw(client: &reqwest::Client, key: &str, project: &str, file: &str) -> anyhow::Result<serde_json::Value> {
    let url = format!("{API}/mods/{}/files/{}", urlencoding::encode(project), urlencoding::encode(file));
    let v: serde_json::Value = http::get_json(client, &url, &headers(key)).await?;
    Ok(v["data"].clone())
}

/// Many files at once by id (modpack manifests), as raw API objects.
pub async fn files_raw(client: &reqwest::Client, key: &str, ids: &[u64]) -> anyhow::Result<Vec<serde_json::Value>> {
    let mut out = Vec::new();
    for chunk in ids.chunks(500) {
        let v: serde_json::Value = http::post_json(client, &format!("{API}/mods/files"), &headers(key), &serde_json::json!({ "fileIds": chunk })).await?;
        out.extend(v["data"].as_array().cloned().unwrap_or_default());
    }
    Ok(out)
}

/// A file's changelog (HTML on CurseForge).
pub async fn changelog(client: &reqwest::Client, state: &shared::State, key: &str, project: &str, file: &str) -> anyhow::Result<String> {
    let url = format!("{API}/mods/{}/files/{}/changelog", urlencoding::encode(project), urlencoding::encode(file));
    let cache_key = format!("dev.xcrafttm.mcmanager::cf::changelog::{project}::{file}");
    let raw: Raw = cached(state, &cache_key, 86400, false, || async { Ok(Raw(http::get_json(client, &url, &headers(key)).await?)) }).await?;
    Ok(raw.0["data"].as_str().unwrap_or_default().to_string())
}
