//! [Pumpkin Market](https://market.pumpkinmc.org/): WebAssembly plugins for Pumpkin servers.
//! Free plugins download straight into `plugins/*.wasm`; paid plugins show their price and link
//! to their store page.

use super::{Download, GalleryImage, Hit, ProjectLink, ProjectPage, SearchPage, Store, VersionInfo, cached, cached_stale, http};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const SITE: &str = "https://market.pumpkinmc.org";
const API: &str = "https://market.pumpkinmc.org/api";

/// Categories offered on Pumpkin Market.
pub const CATEGORIES: &[&str] = &[
    "Admin Tools",
    "Chat",
    "Economy",
    "Fun",
    "Utilities",
    "World Management",
    "Other",
];

#[derive(Serialize, Deserialize)]
struct Raw(Value);

fn is_paid(r: &Value) -> bool {
    let kind = r["type"].as_str().unwrap_or("free");
    let price = r["price"].as_f64().unwrap_or(0.0);
    let cents = r["price_cents"].as_u64().unwrap_or(0);
    !kind.eq_ignore_ascii_case("free") || price > 0.0 || cents > 0
}

fn price_label(r: &Value) -> Option<String> {
    if !is_paid(r) {
        return None;
    }
    let price = r["price"].as_f64().filter(|p| *p > 0.0).or_else(|| {
        let cents = r["price_cents"].as_u64()?;
        (cents > 0).then_some(cents as f64 / 100.0)
    });
    Some(match price {
        Some(p) => format!("${p:.2}"),
        None => "Paid".into(),
    })
}

fn page_url(r: &Value, id: &str) -> String {
    let key = r["public_id"].as_str().filter(|s| !s.is_empty()).unwrap_or(id);
    format!("{SITE}/plugin/{key}")
}

fn icon_url(r: &Value) -> Option<String> {
    r["preview_url"]
        .as_str()
        .or_else(|| r["preview_path"].as_str())
        .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
        .map(str::to_string)
}

fn description_markdown(r: &Value) -> Option<String> {
    if let Some(map) = r["translated_descriptions"].as_object() {
        for key in ["en-US", "en", "en_US"] {
            if let Some(s) = map.get(key).and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
                return Some(s.to_string());
            }
        }
        if let Some(s) = map.values().find_map(|v| v.as_str().filter(|s| !s.trim().is_empty())) {
            return Some(s.to_string());
        }
    }
    r["description"].as_str().filter(|s| !s.trim().is_empty()).map(str::to_string)
}

/// First plain-text line of a Markdown description, or a concise fallback built from the metadata.
fn summary_of(r: &Value) -> String {
    if let Some(md) = description_markdown(r) {
        for line in md.lines() {
            let clean = line
                .trim()
                .trim_start_matches(['#', '>', '-', '*', ' '])
                .replace("**", "")
                .replace("__", "")
                .replace('`', "");
            if !clean.is_empty() && !clean.starts_with("![") && !clean.starts_with('|') {
                return clean.chars().take(180).collect();
            }
        }
    }
    let mut parts = Vec::new();
    if let Some(v) = r["version"].as_str().filter(|s| !s.is_empty()) {
        parts.push(format!("v{v}"));
    }
    if let Some(api) = r["api_version"].as_str().filter(|s| !s.is_empty()) {
        parts.push(format!("Pumpkin API {api}"));
    }
    parts.join(" · ")
}

fn hit(r: &Value) -> Option<Hit> {
    let id = r["id"].as_u64()?.to_string();
    let slug = r["public_id"].as_str().filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| id.clone());
    let paid = is_paid(r);
    let mut categories = Vec::new();
    if let Some(c) = r["category"].as_str().filter(|s| !s.is_empty()) {
        categories.push(c.to_string());
    }
    if let Some(api) = r["api_version"].as_str().filter(|s| !s.is_empty()) {
        categories.push(format!("API {api}"));
    }
    Some(Hit {
        store: Store::Pumpkin,
        url: page_url(r, &id),
        slug,
        id,
        title: r["name"].as_str().unwrap_or_default().to_string(),
        author: r["dev_name"].as_str().filter(|s| !s.is_empty()).map(str::to_string),
        description: summary_of(r),
        icon_url: icon_url(r),
        downloads: r["downloads"].as_u64().unwrap_or(0),
        follows: None,
        updated: r["updated_at"].as_str().or_else(|| r["created_at"].as_str()).map(str::to_string),
        categories,
        loaders: vec!["pumpkin".into()],
        // Pumpkin plugins target Pumpkin's plugin API version (0.2.0, ...), not a MC version string
        game_versions: Vec::new(),
        client_side: None,
        server_side: Some("required".into()),
        downloadable: !paid,
        price: price_label(r),
        installed: None,
        compatible: true,
        supports_server: None,
        newest_version: None,
    })
}

/// Fetches the public Pumpkin Market catalog (cached for 5 minutes) so search, sorting, category
/// filtering and exact totals work smoothly without extra round trips.
async fn catalog(client: &reqwest::Client, state: &shared::State) -> anyhow::Result<Vec<Value>> {
    let key = "dev.xcrafttm.mcmanager::pumpkin_market::catalog1";
    let owned = client.clone();
    let raw: Raw = cached_stale(state, key, 300, move || async move {
        let mut all: Vec<Value> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for page in 1..=6u32 {
            let url = format!("{API}/v1/rest/plugins?page={page}&limit=100");
            let list: Value = http::get_json(&owned, &url, &[]).await?;
            let items = list.as_array().cloned().unwrap_or_default();
            let count = items.len();
            for item in items {
                if let Some(id) = item["id"].as_u64()
                    && seen.insert(id)
                {
                    all.push(item);
                }
            }
            if count < 100 {
                break;
            }
        }
        Ok(Raw(Value::Array(all)))
    })
    .await?;
    Ok(raw.0.as_array().cloned().unwrap_or_default())
}

pub struct SearchParams<'a> {
    pub query: &'a str,
    pub category: &'a str,
    pub include_paid: bool,
    pub sort: &'a str,
    pub offset: u64,
    pub limit: u64,
}

pub async fn search(client: &reqwest::Client, state: &shared::State, p: &SearchParams<'_>) -> anyhow::Result<SearchPage> {
    let all = catalog(client, state).await?;
    let q = p.query.trim().to_lowercase();
    let cat = p.category.trim();
    let mut matched: Vec<Value> = all
        .into_iter()
        .filter(|r| p.include_paid || !is_paid(r))
        .filter(|r| cat.is_empty() || r["category"].as_str().is_some_and(|c| c.eq_ignore_ascii_case(cat)))
        .filter(|r| {
            if q.is_empty() {
                return true;
            }
            let name = r["name"].as_str().unwrap_or_default().to_lowercase();
            let dev = r["dev_name"].as_str().unwrap_or_default().to_lowercase();
            let category = r["category"].as_str().unwrap_or_default().to_lowercase();
            name.contains(&q) || dev.contains(&q) || category.contains(&q)
        })
        .collect();

    match p.sort {
        "updated" => matched.sort_by(|a, b| b["updated_at"].as_str().cmp(&a["updated_at"].as_str())),
        "newest" => matched.sort_by(|a, b| b["created_at"].as_str().cmp(&a["created_at"].as_str())),
        "downloads" => matched.sort_by(|a, b| {
            b["downloads"]
                .as_u64()
                .unwrap_or(0)
                .cmp(&a["downloads"].as_u64().unwrap_or(0))
                .then_with(|| b["updated_at"].as_str().cmp(&a["updated_at"].as_str()))
        }),
        _ => {
            if q.is_empty() {
                matched.sort_by(|a, b| {
                    b["downloads"]
                        .as_u64()
                        .unwrap_or(0)
                        .cmp(&a["downloads"].as_u64().unwrap_or(0))
                        .then_with(|| b["updated_at"].as_str().cmp(&a["updated_at"].as_str()))
                });
            } else {
                // exact/prefix name matches first, then downloads
                matched.sort_by_key(|r| {
                    let name = r["name"].as_str().unwrap_or_default().to_lowercase();
                    let rank = if name == q {
                        0u8
                    } else if name.starts_with(&q) {
                        1
                    } else if name.contains(&q) {
                        2
                    } else {
                        3
                    };
                    (rank, std::cmp::Reverse(r["downloads"].as_u64().unwrap_or(0)))
                });
            }
        }
    }

    let total = matched.len() as u64;
    let start = (p.offset as usize).min(matched.len());
    let limit = p.limit.clamp(1, 50) as usize;
    let hits = matched.into_iter().skip(start).take(limit).filter_map(|r| hit(&r)).collect();
    Ok(SearchPage { hits, total })
}

async fn details(client: &reqwest::Client, state: &shared::State, id: &str, refresh: bool) -> anyhow::Result<Value> {
    let key = format!("dev.xcrafttm.mcmanager::pumpkin_market::detail1::{id}");
    let raw: Raw = cached(state, &key, 600, refresh, || async {
        let rich_url = format!("{API}/plugins/{}", urlencoding::encode(id));
        match http::get_json::<Value>(client, &rich_url, &[]).await {
            Ok(v) if v["id"].as_u64().is_some() => Ok(Raw(v)),
            _ => {
                let rest_url = format!("{API}/v1/rest/plugins/{}", urlencoding::encode(id));
                Ok(Raw(http::get_json(client, &rest_url, &[]).await?))
            }
        }
    })
    .await?;
    Ok(raw.0)
}

pub async fn project(client: &reqwest::Client, state: &shared::State, id: &str) -> anyhow::Result<Hit> {
    hit(&details(client, state, id, false).await?).ok_or_else(|| anyhow::anyhow!("unexpected Pumpkin Market response"))
}

pub async fn page(client: &reqwest::Client, state: &shared::State, id: &str) -> anyhow::Result<ProjectPage> {
    let p = details(client, state, id, false).await?;
    let body = description_markdown(&p);
    let mut links = Vec::new();
    links.extend(ProjectLink::new("source", p["source_link"].as_str(), None));
    if let Some(yt) = p["youtube_video_url"].as_str().filter(|s| !s.trim().is_empty()) {
        links.extend(ProjectLink::new("website", Some(yt), Some("Video")));
    }
    let gallery = p["screenshots"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|s| {
                    let url = s.as_str().or_else(|| s["url"].as_str())?;
                    if !url.starts_with("https://") && !url.starts_with("http://") {
                        return None;
                    }
                    Some(GalleryImage {
                        url: url.to_string(),
                        thumbnail: None,
                        title: s["title"].as_str().map(str::to_string),
                        description: s["description"].as_str().map(str::to_string),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(ProjectPage { body, body_format: "markdown", gallery, links })
}

fn wasm_file_name(name: &str) -> String {
    let stem: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .take(48)
        .collect();
    if stem.is_empty() {
        "plugin.wasm".into()
    } else {
        format!("{stem}.wasm")
    }
}

pub async fn versions(client: &reqwest::Client, state: &shared::State, id: &str, refresh: bool) -> anyhow::Result<Vec<VersionInfo>> {
    let p = details(client, state, id, refresh).await?;
    let proj = hit(&p).ok_or_else(|| anyhow::anyhow!("unexpected Pumpkin Market response"))?;
    let numeric_id = proj.id.clone();
    let current_ver = p["version"].as_str().unwrap_or_default().to_string();
    let file_size = p["file_size"].as_u64();
    let file_name = wasm_file_name(&proj.title);
    let download_url = format!("{API}/v1/rest/plugins/{}/download", urlencoding::encode(&numeric_id));

    let make_download = |latest: bool| {
        (latest && proj.downloadable).then(|| Download {
            url: download_url.clone(),
            sha1: None,
            sha512: None,
            // Downloads are signed on the fly by Pumpkin Market (custom wasm_signature section),
            // so the served bytes differ from `wasm_security.sha256` of the unsigned upload.
            sha256: None,
            fingerprint: None,
        })
    };

    let mut out = Vec::new();
    if let Some(list) = p["versions"].as_array()
        && !list.is_empty()
    {
        for (idx, v) in list.iter().enumerate() {
            let number = v["version"].as_str().unwrap_or_default().to_string();
            if number.is_empty() {
                continue;
            }
            let is_latest = idx == 0 || number == current_ver;
            let channel = match v["track"].as_str().unwrap_or("stable").to_lowercase().as_str() {
                "beta" => "beta",
                "alpha" | "canary" | "nightly" => "alpha",
                _ => "release",
            };
            let vid = v["id"].as_u64().map(|n| n.to_string()).unwrap_or_else(|| number.clone());
            out.push(VersionInfo {
                store: Store::Pumpkin,
                project_id: numeric_id.clone(),
                id: vid,
                name: format!("{} {}", proj.title, number),
                number,
                channel: channel.into(),
                date: v["created_at"].as_str().unwrap_or_default().to_string(),
                loaders: vec!["pumpkin".into()],
                game_versions: Vec::new(),
                file_name: Some(file_name.clone()),
                size: is_latest.then_some(file_size).flatten(),
                download: make_download(is_latest),
                external_url: (!is_latest || !proj.downloadable).then(|| proj.url.clone()),
                dependencies: Vec::new(),
                changelog: v["release_notes"].as_str().filter(|s| !s.trim().is_empty()).map(str::to_string),
            });
        }
    }

    if out.is_empty() && !current_ver.is_empty() {
        out.push(VersionInfo {
            store: Store::Pumpkin,
            project_id: numeric_id,
            id: current_ver.clone(),
            name: format!("{} {}", proj.title, current_ver),
            number: current_ver,
            channel: "release".into(),
            date: p["updated_at"].as_str().or_else(|| p["created_at"].as_str()).unwrap_or_default().to_string(),
            loaders: vec!["pumpkin".into()],
            game_versions: Vec::new(),
            file_name: Some(file_name),
            size: file_size,
            download: make_download(true),
            external_url: (!proj.downloadable).then(|| proj.url.clone()),
            dependencies: Vec::new(),
            changelog: None,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn maps_free_and_paid_plugins() {
        let free = json!({
            "id": 185,
            "name": "Multiversion",
            "version": "0.8.0",
            "api_version": "0.2.0",
            "category": "Utilities",
            "type": "free",
            "price": 0.0,
            "downloads": 466,
            "dev_name": "Xathr",
            "preview_url": "https://assets.pumpkinmc.org/icons/a.webp",
            "public_id": "s7e5Nz2f",
            "updated_at": "2026-12-15T17:54:17Z"
        });
        let h = hit(&free).unwrap();
        assert_eq!(h.store, Store::Pumpkin);
        assert!(h.downloadable);
        assert_eq!(h.price, None);
        assert_eq!(h.url, "https://market.pumpkinmc.org/plugin/s7e5Nz2f");

        let paid = json!({
            "id": 203,
            "name": "Jobs",
            "version": "1.1.0",
            "api_version": "0.1.0",
            "category": "Economy",
            "type": "paid",
            "price": 1.49,
            "downloads": 1,
            "dev_name": "Dev",
            "public_id": "gJeyR3mC"
        });
        let p = hit(&paid).unwrap();
        assert!(!p.downloadable);
        assert_eq!(p.price.as_deref(), Some("$1.49"));
        assert_eq!(wasm_file_name("WorldEdit | A Replica"), "WorldEditAReplica.wasm");
    }
}
