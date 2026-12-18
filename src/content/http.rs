//! HTTP helpers for the content stores.

use serde::de::DeserializeOwned;

pub const USER_AGENT: &str = concat!(
    "XCraftTM/calagopus-mc-server-manager/",
    env!("CARGO_PKG_VERSION"),
    " (Calagopus panel extension)"
);

#[derive(Debug)]
pub struct HttpStatusError {
    pub status: reqwest::StatusCode,
    pub host: String,
    pub excerpt: String,
}

impl std::fmt::Display for HttpStatusError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} answered {}: {}", self.host, self.status.as_u16(), self.excerpt)
    }
}

impl std::error::Error for HttpStatusError {}

pub fn is_not_found(err: &anyhow::Error) -> bool {
    err.downcast_ref::<HttpStatusError>().is_some_and(|e| e.status == reqwest::StatusCode::NOT_FOUND)
}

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
    Err(HttpStatusError { status, host: host(url).to_string(), excerpt: excerpt.trim().to_string() }.into())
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

/// Whether `host` matches an allowlisted domain (exact match or `.suffix` match).
pub fn host_allowed(host: &str, allowed: &[&str]) -> bool {
    let h = host.to_ascii_lowercase();
    allowed.iter().any(|a| {
        if let Some(suffix) = a.strip_prefix('.') {
            h == suffix || h.ends_with(a)
        } else {
            h == *a
        }
    })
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

/// Downloads a file through the panel's SSRF-protected outbound client, enforcing `allowed_hosts`
/// on the initial URL (and on the final URL after redirects when `strict_final_host` is set).
pub async fn download_outbound(
    env: &std::sync::Arc<shared::env::Env>,
    url: &str,
    max: u64,
    allowed_hosts: &[&str],
    strict_final_host: bool,
) -> anyhow::Result<Vec<u8>> {
    use futures_util::StreamExt;
    let parsed = reqwest::Url::parse(url).map_err(|_| anyhow::anyhow!("invalid download URL"))?;
    if parsed.scheme() != "https" {
        anyhow::bail!("download URL must use https");
    }
    let initial_host = parsed.host_str().unwrap_or_default();
    if !allowed_hosts.is_empty() && !host_allowed(initial_host, allowed_hosts) {
        anyhow::bail!("refusing to download from unexpected host {initial_host}");
    }
    let req = shared::net::outbound_request(env, reqwest::Method::GET, parsed)?
        .header("User-Agent", USER_AGENT);
    let work = async {
        let resp = req.send().await.map_err(|e| e.without_url())?;
        if strict_final_host && !allowed_hosts.is_empty() {
            let final_host = resp.url().host_str().unwrap_or_default();
            if resp.url().scheme() != "https" || !host_allowed(final_host, allowed_hosts) {
                anyhow::bail!("download redirected to unexpected host {final_host}");
            }
        }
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
        anyhow::Ok(out)
    };
    tokio::time::timeout(std::time::Duration::from_secs(180), work)
        .await
        .map_err(|_| anyhow::anyhow!("download timed out"))?
}
