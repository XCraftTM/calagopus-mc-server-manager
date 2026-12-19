//! Server versions: every server software mcjars.app knows (Paper, Fabric, Forge, Velocity, …),
//! their versions and builds, and installing one into the server. Pumpkin isn't on mcjars.app: its
//! builds are its GitHub releases (see [`crate::pumpkin`]), in the same shapes.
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
        if !is_hidden(ctx, crate::pumpkin::SOFTWARE) {
            // without GitHub the type is still listed (its versions then say what is wrong)
            let builds = crate::pumpkin::builds(&ctx.state).await.unwrap_or_default();
            let category = cats.entry("experimental").or_insert_with(|| json!({}));
            if let Some(c) = category.as_object_mut() {
                c.insert(crate::pumpkin::SOFTWARE.into(), crate::pumpkin::type_meta(&builds));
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

fn is_hidden(ctx: &Ctx, kind: &str) -> bool {
    ctx.settings.version_types_hidden.iter().any(|h| h.eq_ignore_ascii_case(kind))
}

pub async fn versions(ctx: &Ctx, kind: &str, page: u32, search: &str, releases_only: bool) -> anyhow::Result<Value> {
    if !valid_id(kind) || search.len() > 100 {
        anyhow::bail!("invalid type");
    }
    if is_hidden(ctx, kind) {
        anyhow::bail!("this software type is disabled by the administrator");
    }
    if kind.eq_ignore_ascii_case(crate::pumpkin::SOFTWARE) {
        let all = crate::pumpkin::versions_of(&crate::pumpkin::builds(&ctx.state).await?, search);
        let total = all.len();
        let data: Vec<Value> = all.into_iter().skip((page.max(1) as usize - 1) * 24).take(24).collect();
        return Ok(json!({ "total": total, "per_page": 24, "page": page.max(1), "data": data }));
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
    if is_hidden(ctx, kind) {
        anyhow::bail!("this software type is disabled by the administrator");
    }
    if kind.eq_ignore_ascii_case(crate::pumpkin::SOFTWARE) {
        let data: Vec<Value> = crate::pumpkin::builds(&ctx.state)
            .await?
            .into_iter()
            .filter(|b| b["version_id"].as_str() == Some(version) && b["name"].as_str().is_some_and(|n| n.contains(search)))
            .collect();
        return Ok(json!({ "total": data.len(), "per_page": 100, "page": 1, "data": data }));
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
    if info.is_pumpkin() {
        return Ok(installed_pumpkin(ctx, &info).await);
    }
    let Some(hash) = info.jar_sha256.clone().filter(|h| h.len() == 64) else { return Ok(Value::Null) };
    match get_json(ctx, &format!("/api/v3/builds/{hash}"), 900).await {
        Ok(v) if v["build"].is_object() => {
            let latest = if v["latest"].is_object() { v["latest"].clone() } else { v["build"].clone() };
            Ok(json!({ "build": v["build"], "latest": latest, "version": v["version"] }))
        }
        Ok(_) | Err(_) => Ok(Value::Null),
    }
}

/// The running Pumpkin release (by the version its log names) and the newest release.
async fn installed_pumpkin(ctx: &Ctx, info: &crate::detect::ServerInfo) -> Value {
    let builds = crate::pumpkin::builds(&ctx.state).await.unwrap_or_default();
    let running = info.software_version.as_deref();
    let build = builds.iter().find(|b| b["project_version_id"].as_str() == running && running.is_some()).cloned().unwrap_or_else(|| {
        // a build that is no release (a nightly, a build of one's own)
        json!({
            "uuid": uuid::Uuid::nil(),
            "version_id": info.minecraft_version,
            "project_version_id": running,
            "type": crate::pumpkin::SOFTWARE,
            "experimental": false,
            "name": running.unwrap_or("?"),
            "java": null,
            "installation": [],
            "changes": [],
            "created": null,
        })
    });
    // only a release can be told to be older than another release
    let known = build["uuid"].as_str().is_some_and(|u| u != uuid::Uuid::nil().to_string());
    let latest = builds.iter().find(|b| known && b["experimental"].as_bool() != Some(true)).cloned().unwrap_or_else(|| build.clone());
    let version = json!({ "id": build["version_id"], "type": "RELEASE", "supported": true, "java": null });
    json!({ "build": build, "latest": latest, "version": version })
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

/// A Pumpkin release as a build to install, with the binary for this server's node.
async fn pumpkin_build(ctx: &Ctx, id: uuid::Uuid) -> anyhow::Result<Value> {
    let builds = crate::pumpkin::builds(&ctx.state).await?;
    let mut build = builds
        .into_iter()
        .find(|b| b["uuid"].as_str() == Some(id.to_string().as_str()))
        .ok_or_else(|| anyhow::anyhow!("this Pumpkin build is no longer offered (a newer nightly replaced it); reload the list"))?;
    let architecture = ctx.client.get_system().await.map(|s| s.architecture.to_string()).unwrap_or_default();
    let url = crate::pumpkin::asset_for(&build, &architecture).ok_or_else(|| anyhow::anyhow!("this Pumpkin release has no build for the node's processor ({architecture})"))?;
    build["installation"] = json!([[{ "type": "download", "url": url, "file": crate::pumpkin::BINARY }]]);
    Ok(json!({ "build": build, "version": { "java": null } }))
}

pub async fn start_install(ctx: &Ctx, req: InstallRequest, allow_image: bool, allow_command: bool) -> anyhow::Result<()> {
    let info = if crate::pumpkin::is_build(req.build) {
        pumpkin_build(ctx, req.build).await?
    } else {
        get_json(ctx, &format!("/api/v3/builds/{}", req.build), 60).await?
    };
    let build = info["build"].clone();
    let software = build["type"].as_str().unwrap_or_default().to_string();
    if software.is_empty() || build["installation"].as_array().is_none_or(|a| a.is_empty()) {
        anyhow::bail!("mcjars.app has no installation for this build");
    }
    if is_hidden(ctx, &software) {
        anyhow::bail!("this software type is disabled by the administrator");
    }
    let java = info["version"]["java"].as_u64().map(|j| j as u32);
    let planned_changes = compute_server_changes(ctx, java, &software).await?;
    if software == crate::pumpkin::SOFTWARE && planned_changes.egg.is_none() && !ctx.server.startup.contains(crate::pumpkin::BINARY) {
        anyhow::bail!(
            "this server's egg starts a Java server, not Pumpkin: an administrator has to assign the Pumpkin egg to this software in the extension's settings first"
        );
    }
    if planned_changes.egg.is_some() && !allow_command {
        anyhow::bail!("installing {software} switches the server egg and requires the startup.command permission");
    }
    if planned_changes.image.is_some() && !allow_image {
        anyhow::bail!("installing {software} switches the Docker image and requires the startup.docker-image permission");
    }
    let server_uuid = ctx.uuid();
    let guard = crate::jobs::acquire(server_uuid, "version")?.on_abort(move |msg| {
        update(server_uuid, |j| {
            if j.finished.is_none() {
                j.finished = Some(chrono::Utc::now().timestamp_millis());
                j.step = "failed".into();
                j.error = Some(msg);
            }
        });
    });
    JOBS.lock().insert(
        server_uuid,
        VersionJob {
            step: "downloading".into(),
            software: software.clone(),
            version: build["version_id"].as_str().or(build["project_version_id"].as_str()).unwrap_or_default().to_string(),
            build: build["name"].as_str().unwrap_or_default().to_string(),
            started: chrono::Utc::now().timestamp_millis(),
            ..Default::default()
        },
    );
    let state = ctx.state.clone();
    let server = ctx.server.clone();
    tokio::spawn(async move {
        let result = tokio::time::timeout(crate::jobs::JOB_TIMEOUT, async {
            let ctx = Ctx::new(&state, server).await?;
            let r = install(&ctx, &req, &build, java, &software).await;
            ctx.invalidate();
            r
        })
        .await
        .unwrap_or_else(|_| Err(anyhow::anyhow!("version installation timed out")));
        update(server_uuid, |j| {
            j.finished = Some(chrono::Utc::now().timestamp_millis());
            match result {
                Ok(()) => j.step = "done".into(),
                Err(e) => {
                    j.step = "failed".into();
                    j.error = Some(format!("{e:#}"));
                }
            }
        });
        guard.complete();
    });
    Ok(())
}

async fn install(ctx: &Ctx, req: &InstallRequest, build: &Value, java: Option<u32>, software: &str) -> anyhow::Result<()> {
    let server = ctx.uuid();
    let fs: &dyn crate::mc::fs::ServerFs = &ctx.fs;
    let groups = build["installation"].as_array().cloned().unwrap_or_default();
    let total: usize = groups.iter().map(|g| g.as_array().map_or(0, |a| a.len())).sum();
    update(server, |j| j.total = total);

    // Stage all downloads before stopping the server or deleting existing files: a failed download
    // leaves the server untouched.
    let stage_name = format!("version-{}", uuid::Uuid::new_v4().simple());
    let stage = crate::mc::fs::join(&[crate::world_transfer::IMPORTS, &stage_name]);
    fs.create_dir(&stage).await?;
    let outcome: anyhow::Result<()> = async {
        let mut staged: HashMap<(usize, usize), (String, String)> = HashMap::new();
        for (gi, group) in groups.iter().enumerate() {
            let steps = group.as_array().cloned().unwrap_or_default();
            let mut tasks = Vec::new();
            for (si, step) in steps.into_iter().enumerate() {
                if step["type"].as_str() == Some("download") {
                    let stage_dir = crate::mc::fs::join(&[&stage, &format!("g{gi}_s{si}")]);
                    let url = step["url"]
                        .as_str()
                        .filter(|u| u.starts_with("https://"))
                        .ok_or_else(|| anyhow::anyhow!("download without an https URL"))?
                        .to_string();
                    let parsed = reqwest::Url::parse(&url).map_err(|_| anyhow::anyhow!("invalid download URL"))?;
                    let _ = shared::net::outbound_request(&ctx.state.env, reqwest::Method::GET, parsed)?;
                    let file = safe(step["file"].as_str().unwrap_or("server.jar"))?;
                    let name = file.rsplit('/').next().unwrap_or(&file).to_string();
                    staged.insert((gi, si), (crate::mc::fs::join(&[&stage_dir, &name]), file));
                    tasks.push(async move {
                        ctx.fs.create_dir(&stage_dir).await.ok();
                        ctx.client
                            .post_servers_server_files_pull(
                                ctx.uuid(),
                                &wings_api::servers_server_files_pull::post::RequestBody {
                                    root: stage_dir.into(),
                                    url: url.into(),
                                    file_name: Some(name.clone().into()),
                                    use_header: false,
                                    foreground: true,
                                },
                            )
                            .await
                            .map_err(|e| anyhow::anyhow!("downloading {name}: {e:?}"))?;
                        anyhow::Ok(())
                    });
                }
            }
            futures_util::future::try_join_all(tasks).await?;
        }

        update(server, |j| j.step = "stopping".into());
        let was_running = crate::world_ops::stop_server(ctx, "The server is changing its version.").await?;

        update(server, |j| j.step = "cleaning".into());
        // old loader libraries never fit a new build
        let mut remove = vec!["libraries".to_string()];
        if req.wipe {
            // keep `.mcmanager` while wiping so the staged downloads survive the wipe
            remove = fs
                .list("")
                .await?
                .unwrap_or_default()
                .into_iter()
                .map(|e| e.name)
                .filter(|n| n != ".mcmanager")
                .collect();
        }
        if !remove.is_empty() {
            fs.delete("", &remove).await.ok();
        }

        update(server, |j| j.step = "installing".into());
        for (gi, group) in groups.iter().enumerate() {
            let steps = group.as_array().cloned().unwrap_or_default();
            let staged_ref = &staged;
            let tasks = steps.into_iter().enumerate().map(|(si, step)| async move {
                let r = if let Some((src, dst)) = staged_ref.get(&(gi, si)) {
                    place_staged(ctx, src, dst).await
                } else {
                    run_step(ctx, &step).await
                };
                update(ctx.uuid(), |j| j.done += 1);
                r
            });
            futures_util::future::try_join_all(tasks).await?;
        }

        update(server, |j| j.step = "configuring".into());
        if software == crate::pumpkin::SOFTWARE {
            configure_pumpkin(ctx).await?;
        } else {
            leave_pumpkin(ctx).await?;
        }
        if software != crate::pumpkin::SOFTWARE && req.accept_eula {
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
        let changes = compute_server_changes(ctx, java, software).await?;
        let changed = apply_server_changes(ctx, changes).await?;
        update(server, |j| j.changed = changed);

        if was_running {
            crate::world_ops::start_server(ctx).await?;
            update(server, |j| j.step = "starting".into());
        }
        Ok(())
    }
    .await;
    let _ = fs.delete(crate::world_transfer::IMPORTS, &[stage_name]).await;
    outcome
}

/// What a Pumpkin binary needs besides being there: the right to run, and settings with the
/// server's port. A `server.properties` of the software before it is put aside (its common
/// settings carry over): it would otherwise still count as this server's settings.
async fn configure_pumpkin(ctx: &Ctx) -> anyhow::Result<()> {
    let fs: &dyn ServerFs = &ctx.fs;
    ctx.client
        .post_servers_server_files_chmod(
            ctx.uuid(),
            &wings_api::servers_server_files_chmod::post::RequestBody {
                root: "/".into(),
                files: vec![wings_api::servers_server_files_chmod::post::RequestBodyFiles {
                    file: crate::pumpkin::BINARY.into(),
                    mode: "755".into(),
                    recursive: false,
                }],
            },
        )
        .await
        .map_err(|e| anyhow::anyhow!("making the Pumpkin binary executable: {e:?}"))?;
    let root = fs.list("").await?.unwrap_or_default();
    let has = |name: &str| root.iter().any(|e| !e.directory && e.name == name);
    let old = if has("server.properties") { crate::mc::world::read_properties(fs).await } else { Default::default() };
    if !has(crate::pumpkin::CONFIG) {
        let port = ctx.port().ok_or_else(|| anyhow::anyhow!("the server has no allocation to listen on"))?;
        fs.write(crate::pumpkin::CONFIG, crate::pumpkin::initial_config(port, &old).into_bytes()).await?;
    }
    if has("server.properties") {
        fs.delete("", &["server.properties.before-pumpkin".to_string()]).await.ok();
        fs.rename("", "server.properties", "server.properties.before-pumpkin").await?;
    }
    Ok(())
}

/// The other way round: a server that was Pumpkin gets a `server.properties` again (the one put
/// aside, or one with just the port), so `pumpkin.toml` stops counting as its settings.
async fn leave_pumpkin(ctx: &Ctx) -> anyhow::Result<()> {
    let fs: &dyn ServerFs = &ctx.fs;
    let root = fs.list("").await?.unwrap_or_default();
    let has = |name: &str| root.iter().any(|e| !e.directory && e.name == name);
    if !has(crate::pumpkin::CONFIG) || has("server.properties") {
        return Ok(());
    }
    if has("server.properties.before-pumpkin") {
        fs.rename("", "server.properties.before-pumpkin", "server.properties").await?;
    } else if let Some(port) = ctx.port() {
        fs.write("server.properties", format!("server-port={port}\n").into_bytes()).await?;
    }
    Ok(())
}

async fn place_staged(ctx: &Ctx, src: &str, dst: &str) -> anyhow::Result<()> {
    let (dir, name) = dst.rsplit_once('/').unwrap_or(("", dst));
    if !dir.is_empty() {
        ctx.fs.create_dir(dir).await.ok();
    }
    let _ = ctx.fs.delete(dir, &[name.to_string()]).await;
    ctx.fs.rename("", src, dst).await
}

#[derive(Default)]
struct ServerChanges {
    egg: Option<uuid::Uuid>,
    image: Option<String>,
}

async fn compute_server_changes(ctx: &Ctx, java: Option<u32>, software: &str) -> anyhow::Result<ServerChanges> {
    let mut changes = ServerChanges::default();
    if let Some(assign) = ctx.settings.version_type_eggs.iter().find(|a| a.types.iter().any(|t| t.eq_ignore_ascii_case(software)))
        && assign.egg != ctx.server.egg.uuid
    {
        changes.egg = Some(assign.egg);
    }
    if java.is_none()
        && let Some(egg) = changes.egg
        && let Some(egg) = shared::models::nest_egg::NestEgg::all(&ctx.state.database).await?.into_iter().find(|e| e.uuid == egg)
        && !egg.docker_images.values().any(|i| *i == ctx.server.image)
    {
        // software without Java (Pumpkin): the new egg's own image instead of a Java one
        changes.image = egg.docker_images.values().next().map(|i| i.to_string());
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
    Ok(changes)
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
    server.batch_sync(&ctx.state).await;
    Ok(changed)
}

async fn run_step(ctx: &Ctx, step: &Value) -> anyhow::Result<()> {
    match step["type"].as_str() {
        Some("download") => {
            let url = step["url"].as_str().filter(|u| u.starts_with("https://")).ok_or_else(|| anyhow::anyhow!("download without an https URL"))?;
            let parsed = reqwest::Url::parse(url).map_err(|_| anyhow::anyhow!("invalid download URL"))?;
            // reject IP literals in APP_BLOCKED_CIDRS before handing the URL to Wings
            let _ = shared::net::outbound_request(&ctx.state.env, reqwest::Method::GET, parsed)?;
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
