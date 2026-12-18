//! [Modrinth](https://docs.modrinth.com/api/) (`api.modrinth.com/v2`).

use super::{Dependency, Download, Hit, Kind, SearchPage, Store, VersionInfo, cached, cached_stale, http};
use serde::Deserialize;
use std::collections::HashMap;

const API: &str = "https://api.modrinth.com/v2";

#[derive(serde::Serialize, Deserialize, Clone, Debug)]
struct MrFile {
    url: String,
    filename: String,
    #[serde(default)]
    primary: bool,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    hashes: HashMap<String, String>,
}

#[derive(serde::Serialize, Deserialize, Clone, Debug)]
struct MrDependency {
    version_id: Option<String>,
    project_id: Option<String>,
    file_name: Option<String>,
    dependency_type: String,
}

#[derive(serde::Serialize, Deserialize, Clone, Debug)]
struct MrVersion {
    id: String,
    project_id: String,
    name: String,
    version_number: String,
    version_type: String,
    date_published: String,
    #[serde(default)]
    loaders: Vec<String>,
    #[serde(default)]
    game_versions: Vec<String>,
    #[serde(default)]
    files: Vec<MrFile>,
    #[serde(default)]
    dependencies: Vec<MrDependency>,
    #[serde(default)]
    changelog: Option<String>,
}

fn version_info(v: MrVersion) -> VersionInfo {
    let file = v.files.iter().find(|f| f.primary).or_else(|| v.files.first()).cloned();
    VersionInfo {
        store: Store::Modrinth,
        project_id: v.project_id,
        id: v.id,
        name: v.name,
        number: v.version_number,
        channel: v.version_type,
        date: v.date_published,
        loaders: v.loaders,
        game_versions: v.game_versions,
        file_name: file.as_ref().map(|f| f.filename.clone()),
        size: file.as_ref().map(|f| f.size),
        download: file.map(|f| Download {
            url: f.url,
            sha512: f.hashes.get("sha512").cloned(),
            sha1: f.hashes.get("sha1").cloned(),
            sha256: None,
            fingerprint: None,
        }),
        external_url: None,
        dependencies: v
            .dependencies
            .into_iter()
            .filter_map(|d| {
                Some(Dependency {
                    project_id: d.project_id.clone()?,
                    version_id: d.version_id,
                    name: d.file_name,
                    kind: d.dependency_type,
                })
            })
            .collect(),
        changelog: v.changelog.map(|c| c.chars().take(20_000).collect()),
    }
}

#[derive(serde::Serialize, Deserialize, Clone, Debug)]
struct MrHit {
    project_id: String,
    slug: Option<String>,
    title: String,
    author: Option<String>,
    description: String,
    icon_url: Option<String>,
    #[serde(default)]
    downloads: u64,
    #[serde(default)]
    follows: u64,
    date_modified: Option<String>,
    #[serde(default)]
    display_categories: Vec<String>,
    #[serde(default)]
    categories: Vec<String>,
    #[serde(default)]
    versions: Vec<String>,
    client_side: Option<String>,
    server_side: Option<String>,
    #[serde(default)]
    all_project_types: Vec<String>,
    project_type: Option<String>,
}

#[derive(Deserialize)]
struct MrSearch {
    hits: Vec<MrHit>,
    total_hits: u64,
}

fn project_path(kind: Kind) -> &'static str {
    match kind {
        Kind::Plugin => "plugin",
        Kind::Mod => "mod",
        Kind::Datapack => "datapack",
        Kind::Modpack => "modpack",
    }
}

pub fn project_url(kind: Kind, slug: &str) -> String {
    format!("https://modrinth.com/{}/{slug}", project_path(kind))
}

pub struct SearchParams<'a> {
    pub kind: Kind,
    pub query: &'a str,
    pub sort: &'a str,
    pub offset: u64,
    pub limit: u64,
    pub categories: &'a [String],
    pub loaders: &'a [String],
    pub game_versions: &'a [String],
    /// `client` and/or `server`
    pub environments: &'a [String],
    pub open_source: bool,
}

/// Modrinth search. `loaders`/`game_versions` empty = any (the "show unsupported" case).
pub async fn search(client: &reqwest::Client, state: &shared::State, p: &SearchParams<'_>) -> anyhow::Result<SearchPage> {
    let mut facets: Vec<Vec<String>> = vec![vec![format!("project_type:{}", project_path(p.kind))]];
    for c in p.categories {
        facets.push(vec![format!("categories:{c}")]);
    }
    if !p.loaders.is_empty() {
        facets.push(p.loaders.iter().map(|l| format!("categories:{l}")).collect());
    }
    if !p.game_versions.is_empty() {
        facets.push(p.game_versions.iter().map(|v| format!("versions:{v}")).collect());
    }
    for env in p.environments {
        if env == "client" || env == "server" {
            facets.push(vec![format!("{env}_side:required"), format!("{env}_side:optional")]);
        }
    }
    if p.open_source {
        facets.push(vec!["open_source:true".into()]);
    }
    let index = match p.sort {
        "downloads" | "follows" | "newest" | "updated" => p.sort,
        _ => "relevance",
    };
    let facets = serde_json::to_string(&facets)?;
    let url = format!(
        "{API}/search?query={}&facets={}&index={index}&offset={}&limit={}",
        urlencoding::encode(p.query),
        urlencoding::encode(&facets),
        p.offset,
        p.limit.min(100)
    );
    let key = format!("dev.xcrafttm.mcmanager::mr::search::{url}");
    let owned = client.clone();
    let result: MrSearchCached = cached_stale(state, &key, 300, move || async move {
        let r: serde_json::Value = http::get_json(&owned, &url, &[]).await?;
        Ok(MrSearchCached(r))
    })
    .await?;
    let parsed: MrSearch = serde_json::from_value(result.0)?;
    Ok(SearchPage {
        total: parsed.total_hits,
        hits: parsed
            .hits
            .into_iter()
            .map(|h| {
                let slug = h.slug.clone().unwrap_or_else(|| h.project_id.clone());
                let kind = if h.all_project_types.iter().any(|t| t == "plugin") || h.project_type.as_deref() == Some("plugin") {
                    Kind::Plugin
                } else if h.project_type.as_deref() == Some("datapack") {
                    Kind::Datapack
                } else {
                    p.kind
                };
                Hit {
                    store: Store::Modrinth,
                    url: project_url(kind, &slug),
                    id: h.project_id,
                    slug,
                    title: h.title,
                    author: h.author,
                    description: h.description,
                    icon_url: h.icon_url.filter(|u| !u.is_empty()),
                    downloads: h.downloads,
                    follows: Some(h.follows),
                    updated: h.date_modified,
                    categories: if h.display_categories.is_empty() { h.categories.clone() } else { h.display_categories },
                    loaders: h.categories,
                    game_versions: h.versions,
                    client_side: h.client_side,
                    server_side: h.server_side,
                    downloadable: true,
        price: None,
                    installed: None,
                    compatible: true,
                    supports_server: None,
                    newest_version: None,
                }
            })
            .collect(),
    })
}

#[derive(serde::Serialize, Deserialize)]
struct MrSearchCached(serde_json::Value);

#[derive(Deserialize)]
struct MrProject {
    id: String,
    slug: String,
    title: String,
    description: String,
    icon_url: Option<String>,
    #[serde(default)]
    downloads: u64,
    #[serde(default)]
    followers: u64,
    updated: Option<String>,
    #[serde(default)]
    categories: Vec<String>,
    #[serde(default)]
    loaders: Vec<String>,
    #[serde(default)]
    game_versions: Vec<String>,
    client_side: Option<String>,
    server_side: Option<String>,
    project_type: Option<String>,
}

fn project_hit(p: MrProject, kind: Kind) -> Hit {
    let kind = match p.project_type.as_deref() {
        Some("datapack") => Kind::Datapack,
        _ if p.loaders.iter().any(|l| matches!(l.as_str(), "paper" | "spigot" | "bukkit" | "velocity" | "folia" | "purpur")) => Kind::Plugin,
        _ => kind,
    };
    Hit {
        store: Store::Modrinth,
        url: project_url(kind, &p.slug),
        id: p.id,
        slug: p.slug,
        title: p.title,
        author: None,
        description: p.description,
        icon_url: p.icon_url.filter(|u| !u.is_empty()),
        downloads: p.downloads,
        follows: Some(p.followers),
        updated: p.updated,
        categories: p.categories,
        loaders: p.loaders,
        game_versions: p.game_versions,
        client_side: p.client_side,
        server_side: p.server_side,
        downloadable: true,
        price: None,
        installed: None,
        compatible: true,
        supports_server: None,
        newest_version: None,
    }
}

pub async fn project(client: &reqwest::Client, state: &shared::State, id: &str, kind: Kind) -> anyhow::Result<Hit> {
    let url = format!("{API}/project/{}", urlencoding::encode(id));
    let key = format!("dev.xcrafttm.mcmanager::mr::project::{id}");
    let v: MrSearchCached = cached(state, &key, 3600, false, || async { Ok(MrSearchCached(http::get_json(client, &url, &[]).await?)) }).await?;
    Ok(project_hit(serde_json::from_value(v.0)?, kind))
}

/// The project's description (Markdown), gallery and links.
pub async fn page(client: &reqwest::Client, state: &shared::State, id: &str) -> anyhow::Result<super::ProjectPage> {
    use super::{GalleryImage, ProjectLink};
    let url = format!("{API}/project/{}", urlencoding::encode(id));
    let key = format!("dev.xcrafttm.mcmanager::mr::project::{id}");
    let v: MrSearchCached = cached(state, &key, 3600, false, || async { Ok(MrSearchCached(http::get_json(client, &url, &[]).await?)) }).await?;
    let p = &v.0;
    let s = |k: &str| p[k].as_str();
    let mut gallery: Vec<(bool, i64, GalleryImage)> = p["gallery"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|g| {
            Some((
                g["featured"].as_bool().unwrap_or(false),
                g["ordering"].as_i64().unwrap_or(0),
                GalleryImage {
                    url: g["raw_url"].as_str().or(g["url"].as_str())?.to_string(),
                    thumbnail: g["url"].as_str().map(str::to_string),
                    title: g["title"].as_str().map(str::to_string),
                    description: g["description"].as_str().map(str::to_string),
                },
            ))
        })
        .collect();
    gallery.sort_by_key(|(featured, order, _)| (!featured, *order));
    let mut links: Vec<ProjectLink> = [("source", s("source_url")), ("issues", s("issues_url")), ("wiki", s("wiki_url")), ("discord", s("discord_url"))]
        .into_iter()
        .filter_map(|(k, u)| ProjectLink::new(k, u, None))
        .collect();
    for d in p["donation_urls"].as_array().into_iter().flatten() {
        links.extend(ProjectLink::new("donate", d["url"].as_str(), d["platform"].as_str()));
    }
    Ok(super::ProjectPage { body: s("body").map(str::to_string), body_format: "markdown", gallery: gallery.into_iter().map(|(_, _, g)| g).collect(), links })
}

/// Several projects by id (titles and icons for the installed list).
pub async fn projects(client: &reqwest::Client, state: &shared::State, ids: &[String], kind: Kind) -> anyhow::Result<Vec<Hit>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut sorted = ids.to_vec();
    sorted.sort();
    sorted.dedup();
    let mut out = Vec::new();
    for chunk in sorted.chunks(100) {
        let url = format!("{API}/projects?ids={}", urlencoding::encode(&serde_json::to_string(chunk)?));
        let key = format!("dev.xcrafttm.mcmanager::mr::projects::{}", chunk.join(","));
        let v: MrSearchCached = cached(state, &key, 3600, false, || async { Ok(MrSearchCached(http::get_json(client, &url, &[]).await?)) }).await?;
        let list: Vec<MrProject> = serde_json::from_value(v.0)?;
        out.extend(list.into_iter().map(|p| project_hit(p, kind)));
    }
    Ok(out)
}

/// Versions of a project, newest first (optionally only those for these loaders / game versions).
pub async fn versions(
    client: &reqwest::Client,
    state: &shared::State,
    project: &str,
    loaders: &[String],
    game_versions: &[String],
    refresh: bool,
) -> anyhow::Result<Vec<VersionInfo>> {
    let mut url = format!("{API}/project/{}/version?include_changelog=false", urlencoding::encode(project));
    if !loaders.is_empty() {
        url.push_str(&format!("&loaders={}", urlencoding::encode(&serde_json::to_string(loaders)?)));
    }
    if !game_versions.is_empty() {
        url.push_str(&format!("&game_versions={}", urlencoding::encode(&serde_json::to_string(game_versions)?)));
    }
    let key = format!("dev.xcrafttm.mcmanager::mr::versions::{url}");
    let v: MrSearchCached = cached(state, &key, 900, refresh, || async { Ok(MrSearchCached(http::get_json(client, &url, &[]).await?)) }).await?;
    let list: Vec<MrVersion> = serde_json::from_value(v.0)?;
    Ok(list.into_iter().map(version_info).collect())
}

pub async fn version(client: &reqwest::Client, state: &shared::State, id: &str) -> anyhow::Result<VersionInfo> {
    let url = format!("{API}/version/{}", urlencoding::encode(id));
    let key = format!("dev.xcrafttm.mcmanager::mr::version::{id}");
    let v: MrSearchCached = cached(state, &key, 86400, false, || async { Ok(MrSearchCached(http::get_json(client, &url, &[]).await?)) }).await?;
    Ok(version_info(serde_json::from_value(v.0)?))
}

/// Installed files by SHA-1 → the Modrinth version they are.
pub async fn by_hashes(client: &reqwest::Client, state: &shared::State, sha1s: &[String]) -> anyhow::Result<HashMap<String, VersionInfo>> {
    let mut out = HashMap::new();
    let mut missing = Vec::new();
    for h in sha1s {
        let key = format!("dev.xcrafttm.mcmanager::mr::hash::{h}");
        match state.cache.get::<String>(&key).await {
            Ok(Some(s)) => {
                if let Ok(Some(v)) = serde_json::from_str::<Option<MrVersion>>(&s) {
                    out.insert(h.clone(), version_info(v));
                }
            }
            _ => missing.push(h.clone()),
        }
    }
    for chunk in missing.chunks(200) {
        let body = serde_json::json!({ "hashes": chunk, "algorithm": "sha1" });
        let found: HashMap<String, MrVersion> = http::post_json(client, &format!("{API}/version_files"), &[], &body).await?;
        for h in chunk {
            let v = found.get(h).cloned();
            let _ = state
                .cache
                .set(&format!("dev.xcrafttm.mcmanager::mr::hash::{h}"), 6 * 3600, &serde_json::to_string(&v).unwrap_or_default())
                .await;
            if let Some(v) = v {
                out.insert(h.clone(), version_info(v));
            }
        }
    }
    Ok(out)
}

#[derive(serde::Serialize, Deserialize, Clone, Debug, utoipa::ToSchema)]
pub struct Tag {
    pub name: String,
    pub icon: Option<String>,
    pub header: Option<String>,
}

#[derive(serde::Serialize, Deserialize, Clone, Debug, Default, utoipa::ToSchema)]
pub struct Filters {
    pub categories: Vec<Tag>,
    pub loaders: Vec<String>,
    /// Release versions, newest first.
    pub game_versions: Vec<String>,
}

/// Categories, loaders and game versions for a project type (for the filter panel).
pub async fn filters(client: &reqwest::Client, state: &shared::State, kind: Kind) -> anyhow::Result<Filters> {
    let key = format!("dev.xcrafttm.mcmanager::mr::filters::{}", project_path(kind));
    cached(state, &key, 86400, false, || async {
        let cats: Vec<serde_json::Value> = http::get_json(client, &format!("{API}/tag/category"), &[]).await?;
        let loaders: Vec<serde_json::Value> = http::get_json(client, &format!("{API}/tag/loader"), &[]).await?;
        let versions: Vec<serde_json::Value> = http::get_json(client, &format!("{API}/tag/game_version"), &[]).await?;
        let pt = project_path(kind);
        Ok::<_, anyhow::Error>(Filters {
            categories: cats
                .iter()
                .filter(|c| c["project_type"] == pt || (kind == Kind::Plugin && c["project_type"] == "mod"))
                .filter(|c| c["header"] == "categories" || c["header"] == "features" || c["header"] == "resolutions" || c["header"] == "performance impact")
                .filter_map(|c| {
                    Some(Tag {
                        name: c["name"].as_str()?.to_string(),
                        icon: c["icon"].as_str().map(str::to_string),
                        header: c["header"].as_str().map(str::to_string),
                    })
                })
                .fold(Vec::<Tag>::new(), |mut acc, t| {
                    if !acc.iter().any(|a| a.name == t.name) {
                        acc.push(t);
                    }
                    acc
                }),
            loaders: loaders
                .iter()
                .filter(|l| l["supported_project_types"].as_array().is_some_and(|a| a.iter().any(|t| t == pt)))
                .filter_map(|l| l["name"].as_str().map(str::to_string))
                .collect(),
            game_versions: versions
                .iter()
                .filter(|v| v["version_type"] == "release")
                .filter_map(|v| v["version"].as_str().map(str::to_string))
                .collect(),
        })
    })
    .await
}
