//! The server resource pack (`resource-pack` in `server.properties`): a preview of what players
//! get (icon, description, format, size, whether the declared SHA-1 matches), its settings, and
//! hosting a pack from the server's files in the panel's own storage (the admin's Assets), which
//! gives it the public URL clients download from.

use crate::{
    ctx::Ctx,
    mc::{
        assets::ZipSource,
        fs::{self, ServerFs},
    },
};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Storage folder of hosted packs: `assets/mcmanager/resourcepacks/<server>/<sha1>.zip`.
const HOSTED: &str = "assets/mcmanager/resourcepacks";
/// What this server hosts, kept with the server.
const HOSTED_FILE: &str = ".mcmanager/hosted-pack.json";

#[derive(Serialize, utoipa::ToSchema)]
pub struct PackPreview {
    pub size: u64,
    /// SHA-1 of the downloaded file.
    pub sha1: String,
    /// `None` without a declared SHA-1.
    pub sha1_matches: Option<bool>,
    /// `pack.mcmeta` `pack.description` (a text component).
    #[schema(value_type = Object)]
    pub description: Value,
    pub format: Option<i64>,
    pub has_icon: bool,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct PackFile {
    pub path: String,
    pub size: u64,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ServerPack {
    pub running: bool,
    pub url: String,
    pub sha1: String,
    pub required: bool,
    pub prompt: String,
    pub preview: Option<PackPreview>,
    /// Why there is no preview.
    pub preview_error: Option<String>,
    /// Zips in `.mcmanager/resourcepacks` (packs found in imported worlds, uploads).
    pub files: Vec<PackFile>,
    /// The URL of the pack this server hosts in the panel, if any.
    pub hosted_url: Option<String>,
    pub hosting_allowed: bool,
}

fn sha1_hex(bytes: &[u8]) -> String {
    use sha1::Digest;
    hex::encode(sha1::Sha1::digest(bytes))
}

/// Icon, description and format of a pack zip.
fn describe(zip: &ZipSource) -> (Value, Option<i64>, bool) {
    let prefix = zip.pack_prefix();
    let meta: Value = zip.read(&format!("{prefix}pack.mcmeta")).and_then(|m| serde_json::from_slice(&m).ok()).unwrap_or(Value::Null);
    let has_icon = zip.names().iter().any(|n| *n == format!("{prefix}pack.png"));
    (meta["pack"]["description"].clone(), meta["pack"]["pack_format"].as_i64(), has_icon)
}

async fn preview(ctx: &Ctx, url: &str, declared: &str) -> anyhow::Result<PackPreview> {
    if !ctx.settings.resource_packs {
        anyhow::bail!("an administrator turned off downloading server resource packs");
    }
    let manager = ctx.assets_manager();
    let sha = Some(declared).filter(|s| !s.is_empty());
    let (_, path) = manager.resource_pack_file(url, sha, ctx.settings.max_resource_pack_mb as u64).await?;
    let zip = manager.resource_pack(url, sha, ctx.settings.max_resource_pack_mb as u64).await?;
    let p = path.clone();
    let (size, sha1) = tokio::task::spawn_blocking(move || -> anyhow::Result<(u64, String)> {
        let bytes = std::fs::read(&p)?;
        Ok((bytes.len() as u64, sha1_hex(&bytes)))
    })
    .await??;
    let (description, format, has_icon) = describe(&zip);
    Ok(PackPreview {
        size,
        sha1_matches: (!declared.is_empty()).then(|| declared.eq_ignore_ascii_case(&sha1)),
        sha1,
        description,
        format,
        has_icon,
    })
}

/// Only objects owned by this server under `assets/mcmanager/resourcepacks/<server>/<sha1>.zip`
/// may be removed from panel storage, even if `.mcmanager/hosted-pack.json` was tampered with.
fn valid_storage_path(server: uuid::Uuid, path: &str) -> bool {
    let prefix = format!("{HOSTED}/{server}/");
    let Some(rest) = path.strip_prefix(&prefix) else { return false };
    let Some(stem) = rest.strip_suffix(".zip") else { return false };
    stem.len() == 40 && stem.bytes().all(|b| b.is_ascii_hexdigit())
}

async fn hosted(fs: &dyn ServerFs, server: uuid::Uuid) -> Option<(String, String)> {
    let v: Value = fs::read_json(fs, HOSTED_FILE).await?;
    let path = v["path"].as_str()?;
    if !valid_storage_path(server, path) {
        return None;
    }
    Some((path.to_string(), v["url"].as_str()?.to_string()))
}

pub async fn read(ctx: &Ctx) -> anyhow::Result<ServerPack> {
    let fs: &dyn ServerFs = &ctx.fs;
    let props = crate::mc::world::read_properties(fs).await;
    let get = |k: &str| props.get(k).cloned().unwrap_or_default();
    let url = get("resource-pack");
    let sha1 = get("resource-pack-sha1");
    let (preview, preview_error) = if url.trim().is_empty() {
        (None, None)
    } else {
        match preview(ctx, url.trim(), sha1.trim()).await {
            Ok(p) => (Some(p), None),
            Err(e) => (None, Some(format!("{e:#}"))),
        }
    };
    let files = fs
        .list(crate::world_transfer::PACKS)
        .await?
        .unwrap_or_default()
        .into_iter()
        .filter(|e| !e.directory && e.name.to_lowercase().ends_with(".zip"))
        .map(|e| PackFile { path: fs::join(&[crate::world_transfer::PACKS, &e.name]), size: e.size })
        .collect();
    Ok(ServerPack {
        running: crate::quick_settings::running(ctx).await,
        required: get("require-resource-pack") == "true",
        prompt: get("resource-pack-prompt"),
        url,
        sha1,
        preview,
        preview_error,
        files,
        hosted_url: hosted(fs, ctx.uuid()).await.map(|(_, u)| u),
        hosting_allowed: ctx.settings.pack_hosting,
    })
}

/// `pack.png` of the server's pack.
pub async fn icon(ctx: &Ctx) -> anyhow::Result<Option<Vec<u8>>> {
    let props = crate::mc::world::read_properties(&ctx.fs as &dyn ServerFs).await;
    let Some(url) = props.get("resource-pack").map(|u| u.trim().to_string()).filter(|u| !u.is_empty()) else { return Ok(None) };
    if !ctx.settings.resource_packs {
        return Ok(None);
    }
    let sha = props.get("resource-pack-sha1").map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let zip = ctx.assets_manager().resource_pack(&url, sha.as_deref(), ctx.settings.max_resource_pack_mb as u64).await?;
    Ok(zip.read(&format!("{}pack.png", zip.pack_prefix())))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct PackSettings {
    pub url: String,
    pub sha1: String,
    pub required: bool,
    pub prompt: String,
}

/// The prompt is a text component; plain text becomes a JSON string.
fn prompt_value(prompt: &str) -> String {
    let p = prompt.trim();
    if p.is_empty() || serde_json::from_str::<Value>(p).is_ok() {
        p.to_string()
    } else {
        Value::String(p.to_string()).to_string()
    }
}

pub fn validate(s: &PackSettings) -> anyhow::Result<()> {
    let url = s.url.trim();
    if !url.is_empty() && !(url.starts_with("https://") || url.starts_with("http://")) {
        anyhow::bail!("the resource pack URL must start with https:// or http://");
    }
    if url.len() > 2048 || url.contains(['\n', '\r', ' ']) {
        anyhow::bail!("invalid resource pack URL");
    }
    let sha = s.sha1.trim();
    if !sha.is_empty() && (sha.len() != 40 || !sha.chars().all(|c| c.is_ascii_hexdigit())) {
        anyhow::bail!("the SHA-1 is 40 hexadecimal characters");
    }
    if s.prompt.len() > 2048 || s.prompt.contains(['\n', '\r']) {
        anyhow::bail!("the prompt is one line of at most 2048 characters");
    }
    Ok(())
}

/// Writes the pack settings to `server.properties` (read at startup).
pub async fn write(ctx: &Ctx, s: &PackSettings) -> anyhow::Result<bool> {
    validate(s)?;
    let fs: &dyn ServerFs = &ctx.fs;
    let mut changes = IndexMap::new();
    changes.insert("resource-pack".to_string(), s.url.trim().to_string());
    changes.insert("resource-pack-sha1".to_string(), s.sha1.trim().to_lowercase());
    changes.insert("require-resource-pack".to_string(), s.required.to_string());
    changes.insert("resource-pack-prompt".to_string(), prompt_value(&s.prompt));
    crate::pumpkin::Settings::load(fs).await?.save(fs, &changes).await?;
    ctx.invalidate();
    Ok(crate::quick_settings::running(ctx).await)
}

/// Copies a pack from the server's files into the panel's storage and points the server at it.
pub async fn host(ctx: &Ctx, file: &str) -> anyhow::Result<(String, String)> {
    if !ctx.settings.pack_hosting {
        anyhow::bail!("an administrator turned off hosting resource packs in the panel");
    }
    let path = fs::join(&[file]);
    if path.is_empty() || path.contains("..") || !path.to_lowercase().ends_with(".zip") {
        anyhow::bail!("choose a .zip file of the server");
    }
    let fs: &dyn ServerFs = &ctx.fs;
    let max = ctx.settings.max_resource_pack_mb as u64 * 1024 * 1024;
    // the contents API refuses archives: through a signed download
    let bytes = ctx.download(&path, max).await?.ok_or_else(|| anyhow::anyhow!("{path} does not exist"))?;
    let (bytes, sha1) = tokio::task::spawn_blocking(move || -> anyhow::Result<(Vec<u8>, String)> {
        use std::io::Read;
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).map_err(|_| anyhow::anyhow!("not a zip file"))?;
        let names: Vec<String> = (0..zip.len()).filter_map(|i| zip.by_index(i).ok().map(|f| f.name().to_string())).collect();
        // require pack.mcmeta at the archive root (or inside one single top-level folder), not buried
        // inside a world backup's `datapacks/bukkit/pack.mcmeta`
        let mcmeta = names
            .iter()
            .find(|n| {
                if *n == "pack.mcmeta" {
                    true
                } else if let Some(prefix) = n.strip_suffix("/pack.mcmeta") {
                    !prefix.is_empty() && !prefix.contains('/')
                } else {
                    false
                }
            })
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("this zip is not a resource pack (no top-level pack.mcmeta)"))?;
        let mut meta_bytes = Vec::new();
        zip.by_name(&mcmeta)
            .map_err(|_| anyhow::anyhow!("could not read pack.mcmeta"))?
            .take(1024 * 1024 + 1)
            .read_to_end(&mut meta_bytes)?;
        let meta: Value = serde_json::from_slice(&meta_bytes).map_err(|_| anyhow::anyhow!("pack.mcmeta is not valid JSON"))?;
        if !meta.get("pack").is_some_and(Value::is_object) {
            anyhow::bail!("pack.mcmeta is missing the pack section");
        }
        let sha1 = sha1_hex(&bytes);
        Ok((bytes, sha1))
    })
    .await??;
    let storage_path = format!("{HOSTED}/{}/{sha1}.zip", ctx.uuid());
    ctx.state.storage.store(&storage_path, std::io::Cursor::new(bytes), "application/zip").await?;
    let url = ctx.state.storage.retrieve_urls().await?.get_url(&storage_path);
    // the previous pack of this server goes
    if let Some((old, _)) = hosted(fs, ctx.uuid()).await
        && old != storage_path
    {
        let _ = ctx.state.storage.remove(Some(&old)).await;
    }
    fs.create_dir(".mcmanager").await.ok();
    fs.write(HOSTED_FILE, serde_json::to_vec_pretty(&json!({ "path": storage_path, "url": url, "sha1": sha1, "source": path }))?).await?;
    let current = read_settings(fs).await?;
    write(ctx, &PackSettings { url: url.clone(), sha1: sha1.clone(), required: current.0, prompt: current.1 }).await?;
    Ok((url, sha1))
}

async fn read_settings(fs: &dyn ServerFs) -> anyhow::Result<(bool, String)> {
    let props = crate::mc::world::read_properties_strict(fs).await?;
    Ok((props.get("require-resource-pack").is_some_and(|v| v == "true"), props.get("resource-pack-prompt").cloned().unwrap_or_default()))
}

/// Removes the hosted pack (and the server's pointer to it).
pub async fn unhost(ctx: &Ctx) -> anyhow::Result<()> {
    let fs: &dyn ServerFs = &ctx.fs;
    let Some((path, url)) = hosted(fs, ctx.uuid()).await else { return Ok(()) };
    ctx.state.storage.remove(Some(&path)).await?;
    fs.delete(".mcmanager", &["hosted-pack.json".to_string()]).await?;
    let props = crate::mc::world::read_properties_strict(fs).await?;
    if props.get("resource-pack").is_some_and(|u| u.trim() == url) {
        let current = read_settings(fs).await?;
        write(ctx, &PackSettings { url: String::new(), sha1: String::new(), required: current.0, prompt: current.1 }).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompts_and_validation() {
        assert_eq!(prompt_value("Please accept"), "\"Please accept\"");
        assert_eq!(prompt_value("{\"text\":\"x\"}"), "{\"text\":\"x\"}");
        assert_eq!(prompt_value(""), "");
        let ok = PackSettings { url: "https://x/y.zip".into(), sha1: "a".repeat(40), required: true, prompt: String::new() };
        assert!(validate(&ok).is_ok());
        let bad = PackSettings { url: "ftp://x".into(), ..ok };
        assert!(validate(&bad).is_err());
    }

    #[test]
    fn storage_path_stays_within_server_prefix() {
        let s1 = uuid::Uuid::nil();
        let s2 = uuid::Uuid::from_u128(1);
        let h = "a".repeat(40);
        assert!(valid_storage_path(s1, &format!("{HOSTED}/{s1}/{h}.zip")));
        assert!(!valid_storage_path(s1, &format!("{HOSTED}/{s2}/{h}.zip")));
        assert!(!valid_storage_path(s1, &format!("{HOSTED}/{s1}/../{s2}/{h}.zip")));
        assert!(!valid_storage_path(s1, &format!("{HOSTED}/{s1}/short.zip")));
        assert!(!valid_storage_path(s1, "avatars/user.png"));
    }
}
