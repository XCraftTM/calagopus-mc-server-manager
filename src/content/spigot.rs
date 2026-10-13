//! SpigotMC resources through [Spiget](https://spiget.org/documentation/) (SpigotMC has no API of
//! its own). Free resources hosted on SpigotMC can be downloaded; premium and externally hosted ones
//! link to their page.

use super::{Download, Hit, SearchPage, Store, VersionInfo, cached, http};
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
        categories: Vec::new(),
        loaders: vec!["spigot".into()],
        game_versions: r["testedVersions"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default(),
        client_side: None,
        server_side: None,
        downloadable,
        installed: None,
        compatible: true,
    })
}

const FIELDS: &str = "id,name,tag,icon,downloads,likes,updateDate,testedVersions,premium,external,file,version";

pub async fn search(client: &reqwest::Client, state: &shared::State, query: &str, sort: &str, offset: u64, limit: u64) -> anyhow::Result<SearchPage> {
    let size = limit.clamp(1, 50);
    // Spiget pages by number: offsets are always multiples of the page size here
    let page = offset / size + 1;
    let sort = match sort {
        "updated" => "-updateDate",
        "newest" => "-releaseDate",
        "follows" => "-likes",
        _ => "-downloads",
    };
    let url = if query.trim().is_empty() {
        format!("{API}/resources/free?size={size}&page={page}&sort={sort}&fields={FIELDS}")
    } else {
        format!(
            "{API}/search/resources/{}?field=name&size={size}&page={page}&sort={sort}&fields={FIELDS}",
            urlencoding::encode(query.trim())
        )
    };
    let key = format!("dev.xcrafttm.mcmanager::spigot::search2::{url}");
    let raw: Raw = cached(state, &key, 300, false, || async {
        match http::get_json_with_header::<serde_json::Value>(client, &url, "x-total").await {
            Ok((v, total)) => Ok(Raw(serde_json::json!({ "hits": v, "total": total.and_then(|t| t.parse::<u64>().ok()) }))),
            // Spiget answers a search without results with 404
            Err(e) if e.to_string().contains("404") => Ok(Raw(serde_json::json!({ "hits": [], "total": 0 }))),
            Err(e) => Err(e),
        }
    })
    .await?;
    let hits: Vec<Hit> = raw.0["hits"].as_array().map(|a| a.iter().filter_map(hit).collect()).unwrap_or_default();
    // X-Total from Spiget; without it, assume more while pages are full
    let total = raw.0["total"]
        .as_u64()
        .unwrap_or(offset + hits.len() as u64 + if hits.len() as u64 == size { size } else { 0 });
    Ok(SearchPage { hits, total })
}

pub async fn project(client: &reqwest::Client, state: &shared::State, id: &str) -> anyhow::Result<Hit> {
    let url = format!("{API}/resources/{}?fields={FIELDS}", urlencoding::encode(id));
    let key = format!("dev.xcrafttm.mcmanager::spigot::project::{id}");
    let raw: Raw = cached(state, &key, 3600, false, || async { Ok(Raw(http::get_json(client, &url, &[]).await?)) }).await?;
    hit(&raw.0).ok_or_else(|| anyhow::anyhow!("unexpected Spiget response"))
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
