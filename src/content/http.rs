//! HTTP helpers for the content stores.

use serde::de::DeserializeOwned;

pub const USER_AGENT: &str = concat!(
    "XCraftTM/calagopus-mc-server-manager/",
    env!("CARGO_PKG_VERSION"),
    " (Calagopus panel extension)"
);

fn host(url: &str) -> &str {
    url.split("://").nth(1).and_then(|r| r.split('/').next()).unwrap_or(url)
}

async fn check(resp: reqwest::Response, url: &str) -> anyhow::Result<reqwest::Response> {
    let status = resp.status();
    if status.is_success() {
        return Ok(resp);
    }
    let body = resp.text().await.unwrap_or_default();
    let excerpt: String = body.chars().take(200).collect();
    anyhow::bail!("{} answered {}: {}", host(url), status.as_u16(), excerpt.trim())
}

pub async fn get_json<T: DeserializeOwned>(client: &reqwest::Client, url: &str, headers: &[(&'static str, String)]) -> anyhow::Result<T> {
    let mut req = client.get(url).header("User-Agent", USER_AGENT).header("Accept", "application/json").timeout(std::time::Duration::from_secs(15));
    for (k, v) in headers {
        req = req.header(*k, v);
    }
    let resp = check(req.send().await?, url).await?;
    Ok(resp.json().await?)
}

/// [`get_json`] plus one response header (e.g. a total count).
pub async fn get_json_with_header<T: DeserializeOwned>(
    client: &reqwest::Client,
    url: &str,
    header: &str,
) -> anyhow::Result<(T, Option<String>)> {
    let req = client.get(url).header("User-Agent", USER_AGENT).header("Accept", "application/json").timeout(std::time::Duration::from_secs(15));
    let resp = check(req.send().await?, url).await?;
    let value = resp.headers().get(header).and_then(|v| v.to_str().ok()).map(str::to_string);
    Ok((resp.json().await?, value))
}

pub async fn post_json<T: DeserializeOwned>(
    client: &reqwest::Client,
    url: &str,
    headers: &[(&'static str, String)],
    body: &serde_json::Value,
) -> anyhow::Result<T> {
    let mut req = client
        .post(url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/json")
        .json(body)
        .timeout(std::time::Duration::from_secs(20));
    for (k, v) in headers {
        req = req.header(*k, v);
    }
    let resp = check(req.send().await?, url).await?;
    Ok(resp.json().await?)
}

/// Downloads a file (at most `max` bytes).
pub async fn download(client: &reqwest::Client, url: &str, max: u64) -> anyhow::Result<Vec<u8>> {
    use futures_util::StreamExt;
    let resp = client.get(url).header("User-Agent", USER_AGENT).timeout(std::time::Duration::from_secs(180)).send().await?;
    let resp = check(resp, url).await?;
    if resp.content_length().is_some_and(|l| l > max) {
        anyhow::bail!("the file is larger than {} MiB", max / 1024 / 1024);
    }
    let mut out = Vec::new();
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        if out.len() as u64 + chunk.len() as u64 > max {
            anyhow::bail!("the file is larger than {} MiB", max / 1024 / 1024);
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}
