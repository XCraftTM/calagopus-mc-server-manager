//! SpigotMC resources through [Spiget](https://spiget.org/documentation/) (SpigotMC has no API of
//! its own). Free resources hosted on SpigotMC can be downloaded; premium and externally hosted ones
//! link to their page.

use super::{Download, Hit, SearchPage, Store, VersionInfo, cached, cached_stale, http};
use serde::{Deserialize, Serialize};

const API: &str = "https://api.spiget.org/v2";

#[derive(Serialize, Deserialize)]
struct Raw(serde_json::Value);

fn hit(r: &serde_json::Value) -> Option<Hit> {
    let id = r["id"].as_u64()?.to_string();
    let file_type = r["file"]["type"].as_str().unwrap_or_default();
    let downloadable = !r["premium"].as_bool().unwrap_or(false) && !r["external"].as_bool().unwrap_or(false) && file_type == ".jar";
    let icon = r["icon"]["url"]
        .as_str()
        .filter(|u| !u.is_empty())
        .map(|u| format!("https://www.spigotmc.org/{u}"));
    Some(Hit {
        store: Store::Spigot,
        url: format!("https://www.spigotmc.org/resources/{id}/"),
        slug: id.clone(),
        id,
        title: r["name"].as_str().unwrap_or_default().to_string(),
        author: None,
        description: r["tag"].as_str().unwrap_or_default().to_string(),
        icon_url: icon,
        downloads: r["downloads"].as_u64().unwrap_or(0),
        follows: r["likes"].as_u64(),
        updated: r["updateDate"].as_i64().and_then(|t| chrono::DateTime::from_timestamp(t, 0)).map(|d| d.to_rfc3339()),
        categories: r["category"]["id"].as_u64().and_then(category_name).map(|c| vec![c.to_string()]).unwrap_or_default(),
        loaders: vec!["spigot".into()],
        game_versions: r["testedVersions"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default(),
        client_side: None,
        server_side: None,
        downloadable,
        price: None,
        installed: None,
        compatible: true,
        supports_server: None,
        newest_version: None,
    })
}

const FIELDS: &str = "id,name,tag,icon,downloads,likes,updateDate,testedVersions,premium,external,file,version,category,rating";

/// A resource type: id, name and its categories (id, name).
pub type CategoryGroup = (u64, &'static str, &'static [(u64, &'static str)]);

/// SpigotMC's resource types and their categories (Spiget lists them without the tree).
pub const CATEGORIES: &[CategoryGroup] = &[
    (
        4,
        "Spigot",
        &[
            (14, "Chat"),
            (15, "Tools and Utilities"),
            (16, "Misc"),
            (17, "Fun"),
            (18, "World Management"),
            (22, "Mechanics"),
            (23, "Economy"),
            (24, "Game Mode"),
            (25, "Skript"),
            (26, "Libraries / APIs"),
            (28, "No Rating"),
        ],
    ),
    (2, "Bungee - Spigot", &[(5, "Transportation"), (6, "Chat"), (7, "Tools and Utilities"), (8, "Misc")]),
    (3, "Bungee - Proxy", &[(9, "Libraries / APIs"), (10, "Transportation"), (11, "Chat"), (12, "Tools and Utilities"), (13, "Misc")]),
    (19, "Standalone", &[]),
    (21, "Universal", &[]),
    (29, "Data Pack", &[]),
    (27, "Web", &[]),
    (20, "Premium", &[]),
];

fn category_name(id: u64) -> Option<&'static str> {
    CATEGORIES.iter().find_map(|(pid, pname, children)| {
        if *pid == id {
            Some(*pname)
        } else {
            children.iter().find(|(cid, _)| *cid == id).map(|(_, n)| *n)
        }
    })
}

pub struct SearchParams<'a> {
    pub query: &'a str,
    /// search the description (`tag`) instead of the name
    pub in_description: bool,
    pub category: Option<u64>,
    /// only resources tested on this version (`1.21`, `26.1`)
    pub tested: Option<String>,
    pub premium: bool,
    pub sort: &'a str,
    pub offset: u64,
    pub limit: u64,
}

/// `26.1.2` → `26.1`, `1.21.11` → `1.21` (how SpigotMC names tested versions).
pub fn tested_version(mc: &str) -> String {
    mc.split('.').take(2).collect::<Vec<_>>().join(".")
}

/// Spiget offers one filter per request (search, tested version, category, free); the request uses
/// the most specific one and the rest are applied to the page it returns.
pub async fn search(client: &reqwest::Client, state: &shared::State, p: &SearchParams<'_>) -> anyhow::Result<SearchPage> {
    let size = p.limit.clamp(1, 50);
    // Spiget pages by number: offsets are always multiples of the page size here
    let page = p.offset / size + 1;
    let sort = match p.sort {
        "updated" => "-updateDate",
        "newest" => "-releaseDate",
        "follows" => "-likes",
        "rating" => "-rating.average",
        _ => "-downloads",
    };
    let query = p.query.trim();
    let paging = format!("size={size}&page={page}&sort={sort}&fields={FIELDS}");
    // (url, what the request already filters)
    let (url, by_category, by_tested) = if !query.is_empty() {
        let field = if p.in_description { "tag" } else { "name" };
        (format!("{API}/search/resources/{}?field={field}&{paging}", urlencoding::encode(query)), false, false)
    } else if let Some(v) = &p.tested {
        (format!("{API}/resources/for/{}?method=any&{paging}", urlencoding::encode(v)), false, true)
    } else if let Some(c) = p.category {
        (format!("{API}/categories/{c}/resources?{paging}"), true, false)
    } else if p.premium {
        (format!("{API}/resources?{paging}"), false, false)
    } else {
        (format!("{API}/resources/free?{paging}"), false, false)
    };
    let key = format!("dev.xcrafttm.mcmanager::spigot::search3::{url}");
    let owned = client.clone();
    let raw: Raw = cached_stale(state, &key, 300, move || async move {
        match http::get_json_with_header::<serde_json::Value>(&owned, &url, "x-total").await {
            Ok((v, total)) => {
                // /resources/for wraps the list
                let hits = if v.is_array() { v } else { v["match"].clone() };
                Ok(Raw(serde_json::json!({ "hits": hits, "total": total.and_then(|t| t.parse::<u64>().ok()) })))
            }
            // Spiget answers a search without results with 404
            Err(e) if http::is_not_found(&e) => Ok(Raw(serde_json::json!({ "hits": [], "total": 0 }))),
            Err(e) => Err(e),
        }
    })
    .await?;
    let mut raw_hits = raw.0["hits"].as_array().cloned().unwrap_or_default();
    // /resources/for only returns ids and names: load the details (cached for an hour)
    if by_tested {
        use futures_util::StreamExt;
        let mut futures = Vec::new();
        for r in &raw_hits {
            let id = r["id"].as_u64().unwrap_or(0).to_string();
            futures.push(async move { details(client, state, &id).await.ok() });
        }
        let detailed: Vec<Option<serde_json::Value>> = futures_util::stream::iter(futures).buffered(5).collect().await;
        raw_hits = detailed.into_iter().flatten().collect();
    }
    let fetched = raw_hits.len() as u64;
    let hits: Vec<Hit> = raw_hits
        .iter()
        .filter(|r| p.premium || !r["premium"].as_bool().unwrap_or(false))
        .filter(|r| by_category || p.category.is_none_or(|c| r["category"]["id"].as_u64() == Some(c)))
        .filter(|r| {
            by_tested
                || p.tested.as_deref().is_none_or(|v| {
                    r["testedVersions"].as_array().is_some_and(|t| t.iter().any(|x| x.as_str() == Some(v)))
                })
        })
        .filter_map(hit)
        .collect();
    // X-Total from Spiget; without it, assume more while pages are full
    let total = raw.0["total"].as_u64().unwrap_or(p.offset + fetched + if fetched == size { size } else { 0 });
    Ok(SearchPage { hits, total })
}

async fn details(client: &reqwest::Client, state: &shared::State, id: &str) -> anyhow::Result<serde_json::Value> {
    let url = format!("{API}/resources/{}?fields={FIELDS}", urlencoding::encode(id));
    let key = format!("dev.xcrafttm.mcmanager::spigot::project2::{id}");
    let raw: Raw = cached(state, &key, 3600, false, || async { Ok(Raw(http::get_json(client, &url, &[]).await?)) }).await?;
    Ok(raw.0)
}

/// The resource's description (HTML, from SpigotMC's BBCode) and links.
pub async fn page(client: &reqwest::Client, state: &shared::State, id: &str) -> anyhow::Result<super::ProjectPage> {
    use base64::Engine;
    use super::ProjectLink;
    let url = format!("{API}/resources/{}?fields=description,sourceCodeLink,donationLink,links", urlencoding::encode(id));
    let key = format!("dev.xcrafttm.mcmanager::spigot::page::{id}");
    let raw: Raw = cached(state, &key, 3600, false, || async { Ok(Raw(http::get_json(client, &url, &[]).await?)) }).await?;
    let p = &raw.0;
    let b64 = |s: &str| base64::engine::general_purpose::STANDARD.decode(s).ok().and_then(|b| String::from_utf8(b).ok());
    let body = p["description"].as_str().and_then(b64);
    let mut links: Vec<ProjectLink> = Vec::new();
    links.extend(ProjectLink::new("source", p["sourceCodeLink"].as_str(), None));
    links.extend(ProjectLink::new("donate", p["donationLink"].as_str(), None));
    // `links` holds every link of the description (the key is its text, base64 encoded): only the
    // website (`additionalInformation`) and Discord invites become buttons
    for (name, u) in p["links"].as_object().into_iter().flatten() {
        let link = if name == "additionalInformation" {
            ProjectLink::new("website", u.as_str(), None)
        } else {
            ProjectLink::named(&b64(name).unwrap_or_default(), u.as_str()).filter(|l| l.kind == "discord")
        };
        links.extend(link.filter(|l| !links.iter().any(|x| x.url == l.url || x.kind == l.kind)));
    }
    Ok(super::ProjectPage { body, body_format: "html", gallery: Vec::new(), links })
}

pub async fn project(client: &reqwest::Client, state: &shared::State, id: &str) -> anyhow::Result<Hit> {
    hit(&details(client, state, id).await?).ok_or_else(|| anyhow::anyhow!("unexpected Spiget response"))
}

/// Spiget only serves the latest file, so there is one installable version.
pub async fn versions(client: &reqwest::Client, state: &shared::State, id: &str, refresh: bool) -> anyhow::Result<Vec<VersionInfo>> {
    let project = project(client, state, id).await?;
    let url = format!("{API}/resources/{}/versions/latest", urlencoding::encode(id));
    let key = format!("dev.xcrafttm.mcmanager::spigot::latest::{id}");
    let raw: Raw = cached(state, &key, 900, refresh, || async { Ok(Raw(http::get_json(client, &url, &[]).await?)) }).await?;
    let name = raw.0["name"].as_str().unwrap_or_default().to_string();
    let date = raw.0["releaseDate"].as_i64().and_then(|t| chrono::DateTime::from_timestamp(t, 0)).map(|d| d.to_rfc3339()).unwrap_or_default();
    let file_name = format!(
        "{}-{}.jar",
        project.title.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').take(48).collect::<String>(),
        name.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')).take(32).collect::<String>()
    );
    Ok(vec![VersionInfo {
        store: Store::Spigot,
        project_id: id.to_string(),
        id: raw.0["id"].as_u64().map(|v| v.to_string()).unwrap_or_else(|| name.clone()),
        number: name.clone(),
        name,
        channel: "release".into(),
        date,
        loaders: vec!["spigot".into()],
        game_versions: project.game_versions.clone(),
        file_name: Some(file_name),
        size: None,
        download: project.downloadable.then(|| Download {
            url: format!("{API}/resources/{id}/download"),
            sha1: None,
            sha512: None,
            sha256: None,
            fingerprint: None,
        }),
        external_url: (!project.downloadable).then(|| project.url.clone()),
        dependencies: Vec::new(),
        changelog: None,
    }])
}
