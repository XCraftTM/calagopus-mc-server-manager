//! [Hangar](https://hangar.papermc.io/api-docs) (PaperMC's plugin repository; Paper, Velocity and
//! Waterfall plugins).

use super::{Dependency, Download, Hit, SearchPage, Store, VersionInfo, cached, cached_stale, http};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const API: &str = "https://hangar.papermc.io/api/v1";

pub const CATEGORIES: &[&str] = &[
    "admin_tools",
    "chat",
    "dev_tools",
    "economy",
    "gameplay",
    "games",
    "protection",
    "role_playing",
    "world_management",
    "misc",
];

#[derive(Serialize, Deserialize)]
struct Raw(serde_json::Value);

fn project_hit(p: &serde_json::Value) -> Option<Hit> {
    let owner = p["namespace"]["owner"].as_str()?;
    let slug = p["namespace"]["slug"].as_str()?;
    let versions: Vec<String> = p["supportedPlatforms"]
        .as_object()
        .map(|m| m.values().filter_map(|v| v.as_array()).flatten().filter_map(|v| v.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    Some(Hit {
        store: Store::Hangar,
        id: slug.to_string(),
        slug: slug.to_string(),
        title: p["name"].as_str().unwrap_or(slug).to_string(),
        author: Some(owner.to_string()),
        description: p["description"].as_str().unwrap_or_default().to_string(),
        icon_url: p["avatarUrl"].as_str().map(str::to_string),
        downloads: p["stats"]["downloads"].as_u64().unwrap_or(0),
        follows: p["stats"]["stars"].as_u64(),
        updated: p["lastUpdated"].as_str().map(str::to_string),
        categories: p["category"].as_str().map(|c| vec![c.to_string()]).unwrap_or_default(),
        loaders: p["supportedPlatforms"].as_object().map(|m| m.keys().map(|k| k.to_lowercase()).collect()).unwrap_or_default(),
        game_versions: versions,
        client_side: None,
        server_side: None,
        url: format!("https://hangar.papermc.io/{owner}/{slug}"),
        downloadable: true,
        price: None,
        installed: None,
        compatible: true,
        supports_server: None,
        newest_version: None,
    })
}

pub struct SearchParams<'a> {
    pub query: &'a str,
    /// PAPER, VELOCITY or WATERFALL; empty = any
    pub platform: &'a str,
    /// empty = any
    pub version: &'a str,
    pub category: &'a str,
    pub sort: &'a str,
    pub offset: u64,
    pub limit: u64,
}

pub async fn search(client: &reqwest::Client, state: &shared::State, p: &SearchParams<'_>) -> anyhow::Result<SearchPage> {
    let sort = match p.sort {
        "downloads" => "-downloads",
        "follows" => "-stars",
        "newest" => "-newest",
        "updated" => "-updated",
        _ if p.query.is_empty() => "-downloads",
        _ => "",
    };
    let mut url = format!("{API}/projects?limit={}&offset={}&prioritizeExactMatch=true", p.limit.min(25), p.offset);
    if !p.query.is_empty() {
        url.push_str(&format!("&query={}", urlencoding::encode(p.query)));
    }
    if !sort.is_empty() {
        url.push_str(&format!("&sort={sort}"));
    }
    if !p.platform.is_empty() {
        url.push_str(&format!("&platform={}", p.platform));
    }
    if !p.version.is_empty() {
        url.push_str(&format!("&version={}", urlencoding::encode(p.version)));
    }
    if CATEGORIES.contains(&p.category) {
        url.push_str(&format!("&category={}", p.category));
    }
    let key = format!("dev.xcrafttm.mcmanager::hangar::search::{url}");
    let owned = client.clone();
    let raw: Raw = cached_stale(state, &key, 300, move || async move { Ok(Raw(http::get_json(&owned, &url, &[]).await?)) }).await?;
    Ok(SearchPage {
        total: raw.0["pagination"]["count"].as_u64().unwrap_or(0),
        hits: raw.0["result"].as_array().map(|r| r.iter().filter_map(project_hit).collect()).unwrap_or_default(),
    })
}

pub async fn project(client: &reqwest::Client, state: &shared::State, id: &str) -> anyhow::Result<Hit> {
    let url = format!("{API}/projects/{}", urlencoding::encode(id));
    let key = format!("dev.xcrafttm.mcmanager::hangar::project::{id}");
    let raw: Raw = cached(state, &key, 3600, false, || async { Ok(Raw(http::get_json(client, &url, &[]).await?)) }).await?;
    project_hit(&raw.0).ok_or_else(|| anyhow::anyhow!("unexpected Hangar response"))
}

/// The project's main page (Markdown with HTML) and its links.
pub async fn page(client: &reqwest::Client, state: &shared::State, id: &str) -> anyhow::Result<super::ProjectPage> {
    let url = format!("{API}/projects/{}", urlencoding::encode(id));
    let key = format!("dev.xcrafttm.mcmanager::hangar::project::{id}");
    let raw: Raw = cached(state, &key, 3600, false, || async { Ok(Raw(http::get_json(client, &url, &[]).await?)) }).await?;
    let p = &raw.0;
    let links = p["settings"]["links"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|section| section["links"].as_array().cloned().unwrap_or_default())
        .filter_map(|l| super::ProjectLink::named(l["name"].as_str().unwrap_or_default(), l["url"].as_str()))
        .collect();
    // the project itself leaves `mainPageContent` empty; the page has its own endpoint (plain text)
    let slug = p["namespace"]["slug"].as_str().unwrap_or(id).to_string();
    let page_url = format!("{API}/pages/main/{}", urlencoding::encode(&slug));
    let page_key = format!("dev.xcrafttm.mcmanager::hangar::page::{slug}");
    let body: Raw = cached(state, &page_key, 3600, false, || async {
        let bytes = http::download(client, &page_url, 2 * 1024 * 1024).await?;
        Ok(Raw(serde_json::Value::String(String::from_utf8_lossy(&bytes).into_owned())))
    })
    .await?;
    let body = body.0.as_str().or(p["mainPageContent"].as_str()).filter(|b| !b.trim().is_empty()).map(str::to_string);
    Ok(super::ProjectPage { body, body_format: "markdown", gallery: Vec::new(), links })
}

fn channel(c: &serde_json::Value) -> String {
    let name = c["name"].as_str().unwrap_or_default().to_lowercase();
    if name.contains("release") || name.contains("stable") || name == "default" {
        "release".into()
    } else if name.contains("alpha") || name.contains("snapshot") || name.contains("dev") {
        "alpha".into()
    } else {
        "beta".into()
    }
}

/// One Hangar version as one entry per platform it has a download for.
fn version_infos(v: &serde_json::Value, project: &str) -> Vec<VersionInfo> {
    let Some(downloads) = v["downloads"].as_object() else { return Vec::new() };
    downloads
        .iter()
        .map(|(platform, d)| {
            let file = &d["fileInfo"];
            let deps = v["pluginDependencies"][platform.as_str()]
                .as_array()
                .map(|deps| {
                    deps.iter()
                        .filter_map(|dep| {
                            Some(Dependency {
                                project_id: dep["projectId"].as_i64().map(|i| i.to_string()).or_else(|| dep["name"].as_str().map(str::to_string))?,
                                version_id: None,
                                name: dep["name"].as_str().map(str::to_string),
                                kind: if dep["required"].as_bool().unwrap_or(false) { "required".into() } else { "optional".into() },
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            VersionInfo {
                store: Store::Hangar,
                project_id: project.to_string(),
                // name + platform: the same version has a file per platform
                id: format!("{}|{platform}", v["name"].as_str().unwrap_or_default()),
                name: v["name"].as_str().unwrap_or_default().to_string(),
                number: v["name"].as_str().unwrap_or_default().to_string(),
                channel: channel(&v["channel"]),
                date: v["createdAt"].as_str().unwrap_or_default().to_string(),
                loaders: vec![platform.to_lowercase()],
                game_versions: v["platformDependencies"][platform.as_str()]
                    .as_array()
                    .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
                    .unwrap_or_default(),
                file_name: file["name"].as_str().map(str::to_string),
                size: file["sizeBytes"].as_u64(),
                download: d["downloadUrl"].as_str().map(|u| Download {
                    url: u.to_string(),
                    sha256: file["sha256Hash"].as_str().map(str::to_string),
                    sha512: None,
                    sha1: None,
                    fingerprint: None,
                }),
                external_url: d["externalUrl"].as_str().map(str::to_string),
                dependencies: deps,
                changelog: v["description"].as_str().map(|c| c.chars().take(20_000).collect()),
            }
        })
        .collect()
}

/// Versions of a project, newest first (`platform` PAPER/VELOCITY/WATERFALL or empty).
pub async fn versions(
    client: &reqwest::Client,
    state: &shared::State,
    project: &str,
    platform: &str,
    pages: u64,
    refresh: bool,
) -> anyhow::Result<Vec<VersionInfo>> {
    let mut out = Vec::new();
    for page in 0..pages.max(1) {
        let mut url = format!("{API}/projects/{}/versions?limit=25&offset={}", urlencoding::encode(project), page * 25);
        if !platform.is_empty() {
            url.push_str(&format!("&platform={platform}"));
        }
        let key = format!("dev.xcrafttm.mcmanager::hangar::versions::{url}");
        let raw: Raw = cached(state, &key, 900, refresh, || async { Ok(Raw(http::get_json(client, &url, &[]).await?)) }).await?;
        let list = raw.0["result"].as_array().cloned().unwrap_or_default();
        let n = list.len();
        for v in &list {
            out.extend(version_infos(v, project));
        }
        let total = raw.0["pagination"]["count"].as_u64().unwrap_or(0);
        if n < 25 || (page + 1) * 25 >= total {
            break;
        }
    }
    if !platform.is_empty() {
        let p = platform.to_lowercase();
        out.retain(|v| v.loaders.contains(&p));
    }
    Ok(out)
}

/// The Hangar project a file belongs to (by SHA-256), and which of its versions it is.
pub async fn by_hash(client: &reqwest::Client, state: &shared::State, sha256: &str) -> anyhow::Result<Option<(Hit, Option<VersionInfo>)>> {
    let key = format!("dev.xcrafttm.mcmanager::hangar::hash::{sha256}");
    let url = format!("{API}/versions/hash/{sha256}");
    let raw: Raw = cached(state, &key, 6 * 3600, false, || async {
        match http::get_json::<serde_json::Value>(client, &url, &[]).await {
            Ok(v) => Ok(Raw(v)),
            Err(e) if http::is_not_found(&e) => Ok(Raw(serde_json::Value::Null)),
            Err(e) => Err(e),
        }
    })
    .await?;
    let Some(hit) = project_hit(&raw.0) else { return Ok(None) };
    // the version: search the newest few pages for the file (again without the cache when the file
    // is newer than the cached list, e.g. right after an update)
    let find = |list: Vec<VersionInfo>| list.into_iter().find(|v| v.download.as_ref().and_then(|d| d.sha256.as_deref()) == Some(sha256));
    let mut version = find(versions(client, state, &hit.slug, "", 4, false).await.unwrap_or_default());
    // once per file: an old file beyond the newest pages would otherwise refetch on every listing
    static RETRIED: std::sync::LazyLock<parking_lot::Mutex<std::collections::HashSet<String>>> = std::sync::LazyLock::new(Default::default);
    if version.is_none() {
        let should_retry = {
            let mut set = RETRIED.lock();
            if set.len() > 10_000 {
                set.clear();
            }
            set.insert(sha256.to_string())
        };
        if should_retry {
            version = find(versions(client, state, &hit.slug, "", 4, true).await.unwrap_or_default());
        }
    }
    Ok(Some((hit, version)))
}

/// Projects by numeric id (dependencies only name them by id).
pub async fn project_by_id(client: &reqwest::Client, state: &shared::State, id: &str) -> anyhow::Result<Hit> {
    project(client, state, id).await
}

pub fn platforms_for(loaders: &[String]) -> HashMap<&'static str, ()> {
    let mut out = HashMap::new();
    for l in loaders {
        match l.as_str() {
            "paper" | "purpur" | "folia" => {
                out.insert("PAPER", ());
            }
            "velocity" => {
                out.insert("VELOCITY", ());
            }
            "waterfall" | "bungeecord" => {
                out.insert("WATERFALL", ());
            }
            _ => {}
        }
    }
    out
}
