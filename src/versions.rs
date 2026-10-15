//! Server versions: every server software mcjars.app knows (Paper, Fabric, Forge, Velocity, …),
//! their versions and builds, and installing one into the server.
//!
//! An install runs as a job: the server stops (players are kicked), the build's installation steps
//! from mcjars.app run through Wings (downloads, unzips, removals; steps of one group at the same
//! time), the jar lands under the egg's jar name, the Docker image switches to the build's Java
//! version and, if an admin assigned one, the server moves to the egg for that software. Then the
//! server starts again.

use crate::{ctx::Ctx, mc::fs::ServerFs};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::HashMap, sync::LazyLock, time::Duration};

const API: &str = "https://mcjars.app";

async fn get_json(ctx: &Ctx, path: &str, ttl: u64) -> anyhow::Result<Value> {
    #[derive(Serialize, Deserialize)]
    struct Cached(Value);
    let url = format!("{API}{path}");
    let key = format!("dev.xcrafttm.mcmanager::versions::{url}");
    let client = ctx.state.client.clone();
    let v: Cached = crate::content::cached(&ctx.state, &key, ttl, false, || async move {
        let r = client.get(&url).timeout(Duration::from_secs(15)).send().await?.error_for_status()?;
        Ok(Cached(r.json().await?))
    })
    .await?;
    Ok(v.0)
}

fn valid_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 100 && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
}

/// Software types by category (`recommended`, `established`, …), without the ones an admin hid.
pub async fn types(ctx: &Ctx) -> anyhow::Result<Value> {
    let mut v = get_json(ctx, "/api/v2/types", 3600).await?;
    let hidden = &ctx.settings.version_types_hidden;
    if let Some(cats) = v["types"].as_object_mut() {
        for (_, types) in cats.iter_mut() {
            if let Some(t) = types.as_object_mut() {
                t.retain(|id, _| !hidden.iter().any(|h| h.eq_ignore_ascii_case(id)));
            }
        }
        cats.retain(|_, t| t.as_object().is_some_and(|t| !t.is_empty()));
    }
    Ok(v["types"].clone())
}

/// When each listed software last got a build: the newest build among its newest versions (the
/// first page of the version list, which the list itself then takes from the cache).
pub async fn last_updates(ctx: &Ctx) -> anyhow::Result<Value> {
    use futures_util::StreamExt;
    let types = types(ctx).await?;
    let ids: Vec<String> = types.as_object().into_iter().flat_map(|c| c.values()).filter_map(|t| t.as_object()).flat_map(|t| t.keys().cloned()).collect();
    let found: serde_json::Map<String, Value> = futures_util::stream::iter(ids)
        .map(|id| async move {
            let newest = versions(ctx, &id, 1, "", false).await.ok().and_then(|v| {
                v["data"].as_array()?.iter().filter_map(|v| v["latest"]["created"].as_str().map(str::to_string)).max()
            });
            (id, newest.map(Value::String).unwrap_or(Value::Null))
        })
        .buffer_unordered(6)
        .collect()
        .await;
    Ok(Value::Object(found))
}

pub async fn versions(ctx: &Ctx, kind: &str, page: u32, search: &str, releases_only: bool) -> anyhow::Result<Value> {
    if !valid_id(kind) || search.len() > 100 {
        anyhow::bail!("invalid type");
    }
    let url = |page: u32, per_page: u32| {
        format!("/api/v3/builds/types/{}/versions?page={}&per_page={per_page}&search={}", kind.to_uppercase(), page.max(1), urlencoding::encode(search))
    };
    if !releases_only {
        return Ok(get_json(ctx, &url(page, 24), 900).await?["versions"].clone());
    }
    // mcjars.app can't filter by type: every version (100 a page), then this page of releases
    let mut releases = Vec::new();
    for p in 1..=20 {
        let v = get_json(ctx, &url(p, 100), 900).await?;
        let data = v["versions"]["data"].as_array().cloned().unwrap_or_default();
        let total = v["versions"]["total"].as_u64().unwrap_or(0);
        let done = data.len() < 100 || u64::from(p) * 100 >= total;
        releases.extend(data.into_iter().filter(|v| v["type"].as_str() == Some("RELEASE")));
        if done {
            break;
        }
    }
    let total = releases.len();
    let start = (page.max(1) as usize - 1) * 24;
    let data: Vec<Value> = releases.into_iter().skip(start).take(24).collect();
    Ok(json!({ "total": total, "per_page": 24, "page": page.max(1), "data": data }))
}

pub async fn builds(ctx: &Ctx, kind: &str, version: &str, search: &str) -> anyhow::Result<Value> {
    if !valid_id(kind) || !valid_id(version) || search.len() > 100 {
        anyhow::bail!("invalid version");
    }
    let path = format!(
        "/api/v3/builds/types/{}/versions/{}?page=1&per_page=100&search={}",
        kind.to_uppercase(),
        urlencoding::encode(version),
        urlencoding::encode(search)
    );
    Ok(get_json(ctx, &path, 600).await?["builds"].clone())
}

/// The running build and the newest one of its version (by the jar's hash).
pub async fn installed(ctx: &Ctx) -> anyhow::Result<Value> {
    let info = ctx.info(false).await?;
    let Some(hash) = info.jar_sha256.clone().filter(|h| h.len() == 64) else { return Ok(Value::Null) };
    match get_json(ctx, &format!("/api/v3/builds/{hash}"), 900).await {
        Ok(v) => Ok(json!({ "build": v["build"], "latest": v["latest"], "version": v["version"] })),
        Err(_) => Ok(Value::Null),
    }
}

// ---------------------------------------------------------------- installing

#[derive(Serialize, Clone, Debug, Default, utoipa::ToSchema)]
pub struct VersionJob {
    /// `stopping`, `cleaning`, `installing`, `configuring`, `starting`, `done` or `failed`
    pub step: String,
    pub software: String,
    pub version: String,
    pub build: String,
    pub done: usize,
    pub total: usize,
    pub error: Option<String>,
    pub started: i64,
    pub finished: Option<i64>,
    /// What changed besides the files (`image`, `egg`).
    pub changed: Vec<String>,
}

static JOBS: LazyLock<Mutex<HashMap<uuid::Uuid, VersionJob>>> = LazyLock::new(Default::default);

pub fn job(server: uuid::Uuid) -> Option<VersionJob> {
    JOBS.lock().get(&server).cloned()
}

fn update(server: uuid::Uuid, f: impl FnOnce(&mut VersionJob)) {
    if let Some(j) = JOBS.lock().get_mut(&server) {
        f(j);
    }
}

#[derive(Deserialize, Clone, Debug, utoipa::ToSchema)]
pub struct InstallRequest {
    pub build: uuid::Uuid,
    /// Delete every file of the server first (worlds too).
    #[serde(default)]
    pub wipe: bool,
    #[serde(default)]
    pub accept_eula: bool,
}

/// A path from mcjars.app's steps: relative, inside the server.
fn safe(p: &str) -> anyhow::Result<String> {
    let joined = crate::mc::fs::join(&[p]);
    if p.contains("..") || p.starts_with('/') || p.contains('\\') {
        anyhow::bail!("unsafe path in the installation steps: {p}");
    }
    Ok(joined)
}

/// The Java version an image is for (`Java 21`, `…/yolks:java_21`, `…:21-jre`).
fn image_java(name: &str, image: &str) -> Option<u32> {
    let num = |s: &str| {
        let lower = s.to_lowercase();
        let i = lower.find("java")?;
        lower[i + 4..].trim_start_matches([' ', '_', '-', ':']).split(|c: char| !c.is_ascii_digit()).next()?.parse::<u32>().ok()
    };
    num(name).or_else(|| num(image)).or_else(|| image.rsplit(':').next()?.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok())
}

/// The image for `java` among the egg's images: exactly it, else the next newer one.
fn pick_image<'a>(images: impl Iterator<Item = (&'a str, &'a str)>, java: u32) -> Option<String> {
    let mut candidates: Vec<(u32, String)> = images.filter_map(|(n, i)| image_java(n, i).map(|j| (j, i.to_string()))).filter(|(j, _)| *j >= java).collect();
    candidates.sort_by_key(|(j, _)| *j);
    candidates.into_iter().next().map(|(_, i)| i)
}

pub async fn start_install(ctx: &Ctx, req: InstallRequest) -> anyhow::Result<()> {
    let info = get_json(ctx, &format!("/api/v3/builds/{}", req.build), 60).await?;
    let build = info["build"].clone();
    let software = build["type"].as_str().unwrap_or_default().to_string();
    if software.is_empty() || build["installation"].as_array().is_none_or(|a| a.is_empty()) {
        anyhow::bail!("mcjars.app has no installation for this build");
    }
    {
        let mut jobs = JOBS.lock();
        if jobs.get(&ctx.uuid()).is_some_and(|j| j.finished.is_none()) {
            anyhow::bail!("a version is being installed already");
        }
        jobs.insert(
            ctx.uuid(),
            VersionJob {
                step: "stopping".into(),
                software: software.clone(),
                version: build["version_id"].as_str().or(build["project_version_id"].as_str()).unwrap_or_default().to_string(),
                build: build["name"].as_str().unwrap_or_default().to_string(),
                started: chrono::Utc::now().timestamp_millis(),
                ..Default::default()
            },
        );
    }
    let state = ctx.state.clone();
    let server = ctx.server.clone();
    tokio::spawn(async move {
        let ctx = match Ctx::new(&state, server).await {
            Ok(c) => c,
            Err(e) => return tracing::warn!("version install: {e:#}"),
        };
        let result = install(&ctx, &req, &build, info["version"]["java"].as_u64().map(|j| j as u32), &software).await;
        ctx.invalidate();
        update(ctx.uuid(), |j| {
            j.finished = Some(chrono::Utc::now().timestamp_millis());
            match result {
                Ok(()) => j.step = "done".into(),
                Err(e) => {
                    j.step = "failed".into();
                    j.error = Some(format!("{e:#}"));
                }
            }
        });
    });
    Ok(())
}

async fn install(ctx: &Ctx, req: &InstallRequest, build: &Value, java: Option<u32>, software: &str) -> anyhow::Result<()> {
    let server = ctx.uuid();
    let fs: &dyn crate::mc::fs::ServerFs = &ctx.fs;
    let was_running = crate::world_ops::stop_server(ctx, "The server is changing its version.").await?;

    update(server, |j| j.step = "cleaning".into());
    // old loader libraries never fit a new build
    let mut remove = vec!["libraries".to_string()];
    if req.wipe {
        remove = fs.list("").await?.unwrap_or_default().into_iter().map(|e| e.name).collect();
    }
    if !remove.is_empty() {
        fs.delete("", &remove).await.ok();
    }

    update(server, |j| j.step = "installing".into());
    let groups = build["installation"].as_array().cloned().unwrap_or_default();
    let total: usize = groups.iter().map(|g| g.as_array().map_or(0, |a| a.len())).sum();
    update(server, |j| j.total = total);
    for group in groups {
        let steps = group.as_array().cloned().unwrap_or_default();
        let tasks = steps.into_iter().map(|step| async move {
            let r = run_step(ctx, &step).await;
            update(ctx.uuid(), |j| j.done += 1);
            r
        });
        futures_util::future::try_join_all(tasks).await?;
    }

    update(server, |j| j.step = "configuring".into());
    if req.accept_eula {
        fs.write("eula.txt", b"eula=true\n".to_vec()).await?;
    }
    // the egg starts the jar under its own name
    let jar = ctx.variables().await.into_iter().find(|(k, _)| k == "SERVER_JARFILE").map(|(_, v)| v).filter(|v| !v.is_empty() && v != "server.jar");
    if let Some(jar) = jar
        && crate::mc::fs::safe_segment(&jar)
        && fs.list("").await?.unwrap_or_default().iter().any(|e| e.name == "server.jar")
    {
        fs.delete("", std::slice::from_ref(&jar)).await.ok();
        fs.rename("", "server.jar", &jar).await?;
    }
    let mut changes = ServerChanges::default();
    if let Some(assign) = ctx.settings.version_type_eggs.iter().find(|a| a.types.iter().any(|t| t.eq_ignore_ascii_case(software)))
        && assign.egg != ctx.server.egg.uuid
    {
        changes.egg = Some(assign.egg);
    }
    if let Some(java) = java {
        // the egg that serves after the install decides the images
        let images: Vec<(String, String)> = match changes.egg {
            Some(egg) => shared::models::nest_egg::NestEgg::all(&ctx.state.database)
                .await?
                .into_iter()
                .find(|e| e.uuid == egg)
                .map(|e| e.docker_images.into_iter().map(|(n, i)| (n.to_string(), i.to_string())).collect())
                .unwrap_or_default(),
            None => ctx.server.egg.docker_images.iter().map(|(n, i)| (n.to_string(), i.to_string())).collect(),
        };
        if let Some(image) = pick_image(images.iter().map(|(n, i)| (n.as_str(), i.as_str())), java)
            && image != ctx.server.image.as_str()
        {
            changes.image = Some(image);
        }
    }
    let changed = apply_server_changes(ctx, changes).await?;
    update(server, |j| j.changed = changed);

    if was_running {
        crate::world_ops::start_server(ctx).await?;
        update(server, |j| j.step = "starting".into());
    }
    Ok(())
}

#[derive(Default)]
struct ServerChanges {
    egg: Option<uuid::Uuid>,
    image: Option<String>,
}

/// Moves the server to another egg (with its default start command) and/or Docker image, like
/// the panel's own startup page, and syncs Wings.
async fn apply_server_changes(ctx: &Ctx, changes: ServerChanges) -> anyhow::Result<Vec<String>> {
    let mut changed = Vec::new();
    let mut options = shared::models::server::UpdateServerOptions::default();
    if let Some(egg_uuid) = changes.egg
        && let Some(egg) = shared::models::nest_egg::NestEgg::all(&ctx.state.database).await?.into_iter().find(|e| e.uuid == egg_uuid)
    {
        options.egg_uuid = Some(egg.uuid);
        options.startup = egg.startup_commands.get("Default").or_else(|| egg.startup_commands.values().next()).cloned();
        changed.push(format!("egg:{}", egg.name));
    }
    if let Some(image) = changes.image {
        // a custom image stays unless the panel allows replacing it (like the startup page)
        let custom = !ctx.server.egg.docker_images.values().any(|i| *i == ctx.server.image);
        let allowed = ctx.state.settings.get().await.map(|s| s.server.allow_overwriting_custom_docker_image).unwrap_or(false);
        if !custom || allowed || options.egg_uuid.is_some() {
            changed.push(format!("image:{image}"));
            options.image = Some(image.into());
        }
    }
    if changed.is_empty() {
        return Ok(changed);
    }
    use shared::models::UpdatableModel;
    let mut server = ctx.server.clone();
    server.update(&ctx.state, options).await?;
    server.batch_sync(&ctx.state.database).await;
    Ok(changed)
}

async fn run_step(ctx: &Ctx, step: &Value) -> anyhow::Result<()> {
    match step["type"].as_str() {
        Some("download") => {
            let url = step["url"].as_str().filter(|u| u.starts_with("https://")).ok_or_else(|| anyhow::anyhow!("download without an https URL"))?;
            let file = safe(step["file"].as_str().unwrap_or("server.jar"))?;
            let (dir, name) = file.rsplit_once('/').unwrap_or(("", &file));
            if !dir.is_empty() {
                ctx.fs.create_dir(dir).await.ok();
            }
            ctx.client
                .post_servers_server_files_pull(
                    ctx.uuid(),
                    &wings_api::servers_server_files_pull::post::RequestBody {
                        root: if dir.is_empty() { "/".into() } else { dir.into() },
                        url: url.into(),
                        file_name: Some(name.into()),
                        use_header: false,
                        foreground: true,
                    },
                )
                .await
                .map_err(|e| anyhow::anyhow!("downloading {name}: {e:?}"))?;
        }
        Some("unzip") => {
            let file = safe(step["file"].as_str().unwrap_or_default())?;
            let location = safe(step["location"].as_str().unwrap_or("."))?;
            ctx.client
                .post_servers_server_files_decompress(
                    ctx.uuid(),
                    &wings_api::servers_server_files_decompress::post::RequestBody {
                        root: if location.is_empty() { "/".into() } else { location.into() },
                        file: file.into(),
                        foreground: true,
                    },
                )
                .await
                .map_err(|e| anyhow::anyhow!("unpacking: {e:?}"))?;
        }
        Some("remove") => {
            let location = safe(step["location"].as_str().unwrap_or_default())?;
            if location.is_empty() {
                anyhow::bail!("refusing to remove the server folder");
            }
            let (dir, name) = location.rsplit_once('/').unwrap_or(("", &location));
            ctx.fs.delete(dir, &[name.to_string()]).await.ok();
        }
        other => anyhow::bail!("unknown installation step {other:?}"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_by_java() {
        let images = [
            ("Java 8", "ghcr.io/pterodactyl/yolks:java_8"),
            ("Java 17", "ghcr.io/pterodactyl/yolks:java_17"),
            ("Java 21", "ghcr.io/pterodactyl/yolks:java_21"),
            ("Java 25", "ghcr.io/pterodactyl/yolks:java_25"),
        ];
        assert_eq!(pick_image(images.iter().copied(), 21).as_deref(), Some("ghcr.io/pterodactyl/yolks:java_21"));
        assert_eq!(pick_image(images.iter().copied(), 16).as_deref(), Some("ghcr.io/pterodactyl/yolks:java_17"));
        assert_eq!(pick_image(images.iter().copied(), 26), None);
        assert_eq!(image_java("Default", "eclipse-temurin:21-jre"), Some(21));
        assert!(safe("../x").is_err());
        assert_eq!(safe("./libraries").unwrap(), "libraries");
    }
}
