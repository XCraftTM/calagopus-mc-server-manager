//! Worlds in and out: sizes and last played, saving before a download (the browser downloads the
//! folders through the panel's own file download), and importing an archive (an upload or a
//! download from Modrinth/CurseForge) as a new world or in place of the main world.
//!
//! An import runs as a world job: the archive is unpacked into `.mcmanager/imports/<job>`, the
//! world inside is found by its `level.dat` (singleplayer saves, server folders with `_nether` /
//! `_the_end` next to them, 26.x saves with `dimensions/`), checked against the server's version
//! and moved into the server's layout. The replaced main world goes to `.mcmanager/backups` first
//! and comes back if anything fails.

use crate::{
    ctx::Ctx,
    mc::{
        fs::{self, ServerFs},
        world::LayoutKind,
    },
    nbt::CompoundExt,
    world_ops::{self, begin_job, finish_job, set_detail, set_step},
    worlds::{self, WorldGroup},
};
use serde::{Deserialize, Serialize};
use serde_json::json;

pub const IMPORTS: &str = ".mcmanager/imports";
const BACKUPS: &str = ".mcmanager/backups";
/// World resource packs found in imports, for hosting them later.
pub const PACKS: &str = ".mcmanager/resourcepacks";
const ARCHIVE_EXTENSIONS: &[&str] = &[".zip", ".tar", ".tar.gz", ".tgz", ".tar.xz", ".tar.bz2", ".tar.zst", ".7z", ".rar"];

// ---------------------------------------------------------------- sizes, last played

#[derive(Serialize, utoipa::ToSchema)]
pub struct GroupStats {
    pub id: String,
    /// Bytes on disk of the group's folders.
    pub size: Option<u64>,
    /// Unix ms, from `level.dat`.
    pub last_played: Option<i64>,
    /// The folders a download contains.
    pub folders: Vec<String>,
}

/// The group's own folders, none inside another (a vanilla nether lives in the level folder).
fn group_folders(group: &WorldGroup, level: &str, kind: &LayoutKind) -> Vec<String> {
    let mut all: Vec<String> = match (group.main, kind) {
        (true, LayoutKind::Modern) => vec![level.to_string()],
        // 26.x extra worlds are dimension folders inside the level
        (false, LayoutKind::Modern) => group.worlds.iter().map(|w| w.folder.clone()).collect(),
        _ => group.worlds.iter().flat_map(|w| [w.world_folder.clone(), w.folder.clone()]).collect(),
    };
    all.sort();
    all.dedup();
    let copy = all.clone();
    all.retain(|f| !copy.iter().any(|other| other != f && f.starts_with(&format!("{other}/"))));
    all
}

async fn dir_size(ctx: &Ctx, folder: &str) -> Option<u64> {
    let query = wings_api::servers_server_files_directory_sizes::get::Query {
        directory: Some(folder.into()),
        depth: Some(1),
        ..Default::default()
    };
    ctx.client.get_servers_server_files_directory_sizes(ctx.uuid(), &query).await.ok().map(|d| d.size)
}

async fn last_played(fs: &dyn ServerFs, folder: &str) -> Option<i64> {
    let (root, _) = worlds::read_nbt(fs, &fs::join(&[folder, "level.dat"])).await.ok()??;
    root.get_compound("Data")?.get_i64("LastPlayed")
}

pub async fn stats(ctx: &Ctx) -> anyhow::Result<Vec<GroupStats>> {
    let (worlds, _, layout) = worlds::discover_with_layout(ctx).await?;
    let fs: &dyn ServerFs = &ctx.fs;
    let mut out = Vec::new();
    for g in &worlds.groups {
        let folders = group_folders(g, &worlds.level, &layout.kind);
        let mut size = Some(0u64);
        for f in &folders {
            size = match (size, dir_size(ctx, f).await) {
                (Some(a), Some(b)) => Some(a + b),
                _ => None,
            };
        }
        let level_folder = g.worlds.first().map(|w| w.world_folder.clone()).unwrap_or_else(|| worlds.level.clone());
        out.push(GroupStats { id: g.id.clone(), size, last_played: last_played(fs, &level_folder).await, folders });
    }
    // a 26.x level folder also holds the extra worlds: they count for themselves only
    if layout.kind == LayoutKind::Modern {
        let extra: u64 = out.iter().zip(&worlds.groups).filter(|(_, g)| !g.main).filter_map(|(s, _)| s.size).sum();
        if let Some(main) = out.iter_mut().zip(&worlds.groups).find(|(_, g)| g.main).map(|(s, _)| s) {
            main.size = main.size.map(|s| s.saturating_sub(extra));
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------- download

/// Saves the worlds (so the files are complete) and names the folders to download.
pub async fn prepare_download(ctx: &Ctx, group_id: &str) -> anyhow::Result<Vec<String>> {
    let (worlds, _, layout) = worlds::discover_with_layout(ctx).await?;
    let group = worlds.groups.iter().find(|g| g.id == group_id).ok_or_else(|| anyhow::anyhow!("unknown world {group_id}"))?;
    if worlds.running {
        save_all(ctx).await;
    }
    Ok(group_folders(group, &worlds.level, &layout.kind))
}

/// Writes every loaded world to disk: through the helper, else `save-all flush` on the console.
pub async fn save_all(ctx: &Ctx) {
    match ctx.bridge_optional("server.save", json!({})).await {
        Ok(Some(_)) => {}
        _ => {
            let legacy = ctx.info(false).await.ok().and_then(|i| i.data_version).is_some_and(|dv| dv < 1519);
            let _ = ctx.console(vec![if legacy { "save-all".into() } else { "save-all flush".into() }]).await;
            // the console doesn't answer; give the save a moment
            tokio::time::sleep(std::time::Duration::from_secs(3)).await;
        }
    }
}

// ---------------------------------------------------------------- import

#[derive(Deserialize, Clone, Debug, utoipa::ToSchema)]
pub struct ImportRequest {
    /// An archive uploaded into `.mcmanager/imports`.
    pub file: String,
    /// `new` (an extra world, Spigot/Paper with the helper) or `replace` (the main world).
    pub mode: String,
    /// The new world's name.
    #[serde(default)]
    pub name: Option<String>,
    /// Keep the replaced world in `.mcmanager/backups`.
    #[serde(default = "yes")]
    pub keep_backup: bool,
    /// New worlds: also add the archive's nether and end as `<name>_nether` and `<name>_the_end`.
    #[serde(default = "yes")]
    pub dimensions: bool,
}

fn yes() -> bool {
    true
}

pub fn valid_archive_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    !name.is_empty()
        && name.len() <= 200
        && !name.contains(['/', '\\', '\0'])
        && !name.starts_with('.')
        && ARCHIVE_EXTENSIONS.iter().any(|e| lower.ends_with(e))
}

fn valid_world_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 32 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// What an archive holds.
#[derive(Serialize, Clone, Debug, Default)]
struct Source {
    /// The folder with `level.dat`.
    folder: String,
    modern: bool,
    overworld: Option<String>,
    nether: Option<String>,
    end: Option<String>,
    level_name: Option<String>,
    version: Option<String>,
    data_version: Option<i64>,
    seed: Option<i64>,
    /// `level.dat`'s spawn point (x, y, z).
    spawn: Option<(i32, i32, i32)>,
    resource_pack: Option<String>,
    datapacks: bool,
}

async fn is_dir(fs: &dyn ServerFs, path: &str) -> bool {
    fs::exists_dir(fs, path).await
}

/// Finds the world in an unpacked archive: the shallowest folder with a `level.dat` that isn't a
/// server's `_nether`/`_the_end` world.
async fn scan(fs: &dyn ServerFs, work: &str) -> anyhow::Result<Source> {
    let mut queue = vec![(work.to_string(), 0)];
    let mut listed = 0;
    let mut found: Vec<String> = Vec::new();
    while let Some((dir, depth)) = queue.pop() {
        listed += 1;
        if listed > 400 {
            break;
        }
        let Some(entries) = fs.list(&dir).await? else { continue };
        if entries.iter().any(|e| !e.directory && e.name == "level.dat") {
            found.push(dir.clone());
        }
        if depth < 4 {
            for e in entries.iter().filter(|e| e.directory) {
                // chunk folders hold thousands of files and never a level.dat
                if ["region", "entities", "poi", "data", "playerdata", "stats", "advancements", "DIM-1", "DIM1", "dimensions", "datapacks", "__MACOSX"]
                    .contains(&e.name.as_str())
                {
                    continue;
                }
                queue.push((fs::join(&[&dir, &e.name]), depth + 1));
            }
        }
    }
    let folder = found
        .iter()
        .filter(|f| !f.ends_with("_nether") && !f.ends_with("_the_end"))
        .min_by_key(|f| (f.matches('/').count(), f.len()))
        .or_else(|| found.first())
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("the archive holds no Minecraft world (no level.dat)"))?;

    let mut src = Source { folder: folder.clone(), ..Default::default() };
    if let Ok(Some((root, _))) = worlds::read_nbt(fs, &fs::join(&[&folder, "level.dat"])).await
        && let Some(data) = root.get_compound("Data")
    {
        src.level_name = data.get_str("LevelName").map(str::to_string);
        src.data_version = data.get_i64("DataVersion");
        src.version = data.get_compound("Version").and_then(|v| v.get_str("Name")).map(str::to_string);
        src.seed = worlds::seed_of(&root);
        src.spawn = crate::world_settings::spawn_from_level(data).map(|s| (s.x, s.y, s.z));
    }
    let dims = fs::join(&[&folder, "dimensions/minecraft"]);
    src.modern = is_dir(fs, &fs::join(&[&dims, "overworld"])).await;
    if src.modern {
        for (slot, name) in [(&mut src.overworld, "overworld"), (&mut src.nether, "the_nether"), (&mut src.end, "the_end")] {
            let p = fs::join(&[&dims, name]);
            if is_dir(fs, &p).await {
                *slot = Some(p);
            }
        }
    } else {
        src.overworld = Some(folder.clone());
        let parent = folder.rsplit_once('/').map(|(p, _)| p.to_string()).unwrap_or_default();
        let base = folder.rsplit('/').next().unwrap_or(&folder).to_string();
        for (slot, inner, sibling) in [(&mut src.nether, "DIM-1", "_nether"), (&mut src.end, "DIM1", "_the_end")] {
            let own = fs::join(&[&folder, inner]);
            let split = fs::join(&[&parent, &format!("{base}{sibling}"), inner]);
            if is_dir(fs, &own).await {
                *slot = Some(own);
            } else if is_dir(fs, &split).await {
                *slot = Some(split);
            }
        }
    }
    let pack = fs::join(&[&folder, "resources.zip"]);
    if fs.list(&folder).await?.unwrap_or_default().iter().any(|e| !e.directory && e.name == "resources.zip") {
        src.resource_pack = Some(pack);
    }
    src.datapacks = is_dir(fs, &fs::join(&[&folder, "datapacks"])).await;
    Ok(src)
}

/// Moves `from` to `to` (both from the server root), creating `to`'s parent.
async fn mv(fs: &dyn ServerFs, from: &str, to: &str) -> anyhow::Result<()> {
    if let Some((parent, _)) = to.rsplit_once('/') {
        fs.create_dir(parent).await.ok();
    }
    fs.rename("", from, to).await.map_err(|e| anyhow::anyhow!("moving {from} to {to}: {e:#}"))
}

async fn remove(fs: &dyn ServerFs, path: &str) {
    let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
    let _ = fs.delete(dir, &[name.to_string()]).await;
}

async fn exists(fs: &dyn ServerFs, path: &str) -> bool {
    let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
    fs.list(dir).await.ok().flatten().is_some_and(|l| l.iter().any(|e| e.name == name))
}

/// Unpacks the uploaded archive into its own work folder.
async fn unpack(ctx: &Ctx, file: &str, work: &str) -> anyhow::Result<()> {
    let fs: &dyn ServerFs = &ctx.fs;
    fs.create_dir(work).await?;
    mv(fs, &fs::join(&[IMPORTS, file]), &fs::join(&[work, file])).await?;
    ctx.client
        .post_servers_server_files_decompress(
            ctx.uuid(),
            &wings_api::servers_server_files_decompress::post::RequestBody { root: work.into(), file: file.into(), foreground: true },
        )
        .await
        .map_err(|e| anyhow::anyhow!("unpacking the archive: {e:?}"))?;
    remove(fs, &fs::join(&[work, file])).await;
    Ok(())
}

/// `bukkit.yml` `settings.world-container`: where Bukkit keeps worlds (the server folder by default).
async fn world_container(fs: &dyn ServerFs) -> String {
    let text = fs::read_string(fs, "bukkit.yml", 256 * 1024).await.ok().flatten().unwrap_or_default();
    let doc: serde_norway::Value = serde_norway::from_str(&text).unwrap_or(serde_norway::Value::Null);
    doc.get("settings")
        .and_then(|s| s.get("world-container"))
        .and_then(|v| v.as_str())
        .filter(|c| !c.contains("..") && !c.starts_with('/'))
        .map(|c| fs::join(&[c]))
        .unwrap_or_default()
}

/// Imports `req.file` in a background job; `job` reports progress and the result.
pub async fn start_import(ctx: &Ctx, req: ImportRequest) -> anyhow::Result<()> {
    start(ctx, req, None).await
}

/// Downloads an archive (a world from CurseForge) into the imports folder, then imports it.
pub async fn start_import_url(ctx: &Ctx, url: &str, req: ImportRequest) -> anyhow::Result<()> {
    if !url.starts_with("https://") {
        anyhow::bail!("downloads must use https");
    }
    start(ctx, req, Some(url.to_string())).await
}

async fn start(ctx: &Ctx, req: ImportRequest, download: Option<String>) -> anyhow::Result<()> {
    if !valid_archive_name(&req.file) {
        anyhow::bail!("unsupported archive name");
    }
    if !["new", "replace"].contains(&req.mode.as_str()) {
        anyhow::bail!("mode: new or replace");
    }
    let name = req.name.as_deref().map(|n| n.trim().to_lowercase());
    if req.mode == "new" && !name.as_deref().is_some_and(valid_world_name) {
        anyhow::bail!("world names: a-z, 0-9, _ and -, up to 32 characters");
    }
    let info = ctx.info(false).await?;
    if info.is_proxy {
        anyhow::bail!("a proxy has no worlds");
    }
    if download.is_none() && !exists(&ctx.fs, &fs::join(&[IMPORTS, &req.file])).await {
        anyhow::bail!("the uploaded archive is missing");
    }
    // what can be checked before unpacking (the archive is gone once a job ran)
    if let Some(n) = name.as_deref()
        && req.mode == "new"
    {
        let (worlds, bukkit) = worlds::discover(ctx).await?;
        if !bukkit || !worlds.running || ctx.hello().await.is_err() {
            anyhow::bail!("new worlds need a running Spigot or Paper server with the helper plugin");
        }
        let taken = worlds.groups.iter().flat_map(|g| &g.worlds).any(|w| {
            let own = w.name.as_deref().or_else(|| w.folder.rsplit('/').next());
            [n.to_string(), format!("{n}_nether"), format!("{n}_the_end")].iter().any(|x| own == Some(x.as_str()))
        });
        if taken {
            anyhow::bail!("a world named {n} exists already");
        }
    }
    let label = name.clone().unwrap_or_else(|| "main world".into());
    begin_job(ctx.uuid(), "import", &label)?;
    let state = ctx.state.clone();
    let server = ctx.server.clone();
    tokio::spawn(async move {
        let ctx = match Ctx::new(&state, server).await {
            Ok(c) => c,
            Err(e) => return tracing::warn!("world import: {e:#}"),
        };
        let work = fs::join(&[IMPORTS, &format!("job-{}", uuid::Uuid::new_v4().simple())]);
        let result = async {
            if let Some(url) = &download {
                set_step(ctx.uuid(), "downloading");
                ctx.fs.create_dir(IMPORTS).await.ok();
                remove(&ctx.fs, &fs::join(&[IMPORTS, &req.file])).await;
                ctx.client
                    .post_servers_server_files_pull(
                        ctx.uuid(),
                        &wings_api::servers_server_files_pull::post::RequestBody {
                            root: IMPORTS.into(),
                            url: url.as_str().into(),
                            file_name: Some(req.file.as_str().into()),
                            use_header: false,
                            foreground: true,
                        },
                    )
                    .await
                    .map_err(|e| anyhow::anyhow!("downloading the world: {e:?}"))?;
            }
            import(&ctx, &req, name.as_deref(), &work).await
        }
        .await;
        remove(&ctx.fs, &work).await;
        ctx.info(true).await.ok();
        finish_job(ctx.uuid(), result);
    });
    Ok(())
}

async fn import(ctx: &Ctx, req: &ImportRequest, name: Option<&str>, work: &str) -> anyhow::Result<()> {
    let server = ctx.uuid();
    let fs: &dyn ServerFs = &ctx.fs;
    set_step(server, "extracting");
    unpack(ctx, &req.file, work).await?;
    set_step(server, "inspecting");
    let src = scan(fs, work).await?;
    let server_dv = ctx.info(false).await.ok().and_then(|i| i.data_version);
    if let (Some(world), Some(server_dv)) = (src.data_version, server_dv)
        && world > server_dv as i64
    {
        anyhow::bail!(
            "the world was saved by a newer Minecraft version ({}) than the server runs",
            src.version.clone().unwrap_or_else(|| format!("data version {world}"))
        );
    }
    // a world resource pack (singleplayer `resources.zip`) is kept for hosting
    let mut pack = None;
    if let Some(p) = &src.resource_pack {
        let file = format!("{}.zip", name.unwrap_or("main-world"));
        let target = fs::join(&[PACKS, &file]);
        remove(fs, &target).await;
        if mv(fs, p, &target).await.is_ok() {
            pack = Some(target);
        }
    }
    set_detail(
        server,
        json!({
            "level_name": src.level_name,
            "version": src.version,
            "nether": src.nether.is_some(),
            "end": src.end.is_some(),
            "resource_pack": pack,
            "datapacks": src.datapacks,
        }),
    );
    match req.mode.as_str() {
        "new" => import_new(ctx, &src, name.unwrap_or_default(), req.dimensions).await,
        _ => replace_main(ctx, &src, work, req.keep_backup).await,
    }
}

/// A new world on a running Spigot/Paper server: the files go where Bukkit looks for a world of
/// that name, then the helper loads it (and remembers it for the next start).
async fn import_new(ctx: &Ctx, src: &Source, name: &str, dimensions: bool) -> anyhow::Result<()> {
    let fs: &dyn ServerFs = &ctx.fs;
    let (worlds, bukkit, layout) = worlds::discover_with_layout(ctx).await?;
    if !bukkit || !worlds.running {
        anyhow::bail!("new worlds need a running Spigot or Paper server with the helper plugin");
    }
    let taken = |n: &str| worlds.groups.iter().flat_map(|g| &g.worlds).any(|w| w.name.as_deref() == Some(n) || w.folder.rsplit('/').next() == Some(n));
    let modern = layout.kind == LayoutKind::Modern;
    let container = world_container(fs).await;
    let target = |n: &str| if modern { fs::join(&[&worlds.level, "dimensions/minecraft", n]) } else { fs::join(&[&container, n]) };

    let mut todo: Vec<(String, &str, String)> = Vec::new();
    for (dim, env, suffix) in [(&src.nether, "nether", "_nether"), (&src.end, "the_end", "_the_end")] {
        if let Some(d) = dim
            && dimensions
        {
            todo.push((format!("{name}{suffix}"), env, d.clone()));
        }
    }
    let overworld = src.overworld.clone().ok_or_else(|| anyhow::anyhow!("the archive has no overworld"))?;
    todo.push((name.to_string(), "normal", overworld));
    for (n, _, _) in &todo {
        if taken(n) || exists(fs, &target(n)).await {
            anyhow::bail!("a world or folder named {n} exists already");
        }
    }

    set_step(ctx.uuid(), "placing");
    let level_dat = fs.read(&fs::join(&[&src.folder, "level.dat"]), 16 * 1024 * 1024).await?;
    // nether and end first: in singleplayer saves they live inside the overworld's folder
    for (n, env, from) in &todo {
        let to = target(n);
        if modern {
            if src.modern || *env != "normal" {
                mv(fs, from, &to).await?;
            } else {
                // a pre-26 overworld: its chunk folders, without the level's other files
                fs.create_dir(&to).await?;
                for sub in ["region", "entities", "poi", "data"] {
                    let p = fs::join(&[from, sub]);
                    if is_dir(fs, &p).await {
                        mv(fs, &p, &fs::join(&[&to, sub])).await?;
                    }
                }
            }
        } else if *env == "normal" {
            mv(fs, from, &to).await?;
            for f in ["uid.dat", "session.lock"] {
                remove(fs, &fs::join(&[&to, f])).await;
            }
        } else {
            // old Bukkit keeps a nether's chunks in <world>/DIM-1, an end's in <world>/DIM1
            let inner = if *env == "nether" { "DIM-1" } else { "DIM1" };
            fs.create_dir(&to).await?;
            mv(fs, from, &fs::join(&[&to, inner])).await?;
            if let Some(bytes) = &level_dat {
                fs.write(&fs::join(&[&to, "level.dat"]), bytes.clone()).await?;
            }
        }
    }

    set_step(ctx.uuid(), "loading");
    // the overworld last: its nether and end are ready by then
    for (n, env, _) in todo.iter().rev() {
        let mut spec = json!({ "type": "normal", "structures": true, "environment": env });
        if let Some(seed) = src.seed {
            spec["seed"] = json!(seed);
        }
        ctx.bridge("world.create", json!({ "name": n, "spec": spec })).await.map_err(|e| anyhow::anyhow!("loading {n}: {e}"))?;
    }
    // 26.x dimensions have no level.dat of their own: the map's spawn point goes over by hand
    if modern
        && let Some((x, y, z)) = src.spawn
    {
        let action = json!({ "action": "spawn", "x": x, "y": y, "z": z });
        let _ = ctx.bridge("world.settings", json!({ "dimension": format!("minecraft:{name}"), "action": action })).await;
    }
    Ok(())
}

/// Replaces the main world: stop, move the old folders to a backup, put the new world in the
/// server's layout, start. The backup comes back when something fails.
async fn replace_main(ctx: &Ctx, src: &Source, work: &str, keep_backup: bool) -> anyhow::Result<()> {
    let fs: &dyn ServerFs = &ctx.fs;
    let (worlds, bukkit, layout) = worlds::discover_with_layout(ctx).await?;
    let main = worlds.groups.iter().find(|g| g.main).ok_or_else(|| anyhow::anyhow!("the server has no main world yet"))?;
    let level = worlds.level.clone();
    let modern = layout.kind == LayoutKind::Modern;
    if src.modern && !modern {
        anyhow::bail!("the world uses the Minecraft 26 folder layout, newer than the server");
    }
    let old = group_folders(main, &level, &layout.kind);
    // extra worlds that live inside the level folder (Paper 26.x) move along to the new one
    let inside: Vec<String> = worlds
        .groups
        .iter()
        .filter(|g| !g.main)
        .flat_map(|g| g.worlds.iter().map(|w| w.folder.clone()))
        .filter(|f| f.starts_with(&format!("{level}/")))
        .collect();

    let was_running = world_ops::stop_server(ctx, "The world is being replaced.").await?;
    let stamp = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S").to_string();
    let backup = fs::join(&[BACKUPS, &stamp]);
    set_step(ctx.uuid(), "backup");
    fs.create_dir(&backup).await?;
    let mut moved: Vec<(String, String)> = Vec::new();
    let result: anyhow::Result<()> = async {
        for (i, f) in old.iter().enumerate() {
            if !exists(fs, f).await {
                continue;
            }
            let to = fs::join(&[&backup, &format!("{i}-{}", f.replace('/', "_"))]);
            mv(fs, f, &to).await?;
            moved.push((f.clone(), to));
        }
        set_step(ctx.uuid(), "placing");
        place_main(fs, src, work, &level, bukkit && !modern).await?;
        for f in &inside {
            let from = moved.iter().find(|(o, _)| f.starts_with(&format!("{o}/"))).map(|(o, b)| format!("{b}{}", &f[o.len()..]));
            if let Some(from) = from
                && is_dir(fs, &from).await
            {
                mv(fs, &from, f).await?;
            }
        }
        Ok(())
    }
    .await;
    if let Err(e) = result {
        // put the old world back
        for (orig, bak) in &moved {
            if exists(fs, orig).await {
                let failed = fs::join(&[work, "failed", &orig.replace('/', "_")]);
                let _ = mv(fs, orig, &failed).await;
            }
            let _ = mv(fs, bak, orig).await;
        }
        remove(fs, &backup).await;
        if was_running {
            let _ = world_ops::start_server(ctx).await;
        }
        return Err(e);
    }
    if !keep_backup {
        remove(fs, &backup).await;
    }
    if was_running {
        world_ops::start_server(ctx).await?;
    }
    Ok(())
}

/// The archive's world as `level` (and `<level>_nether` / `<level>_the_end` on old Bukkit).
async fn place_main(fs: &dyn ServerFs, src: &Source, _work: &str, level: &str, split: bool) -> anyhow::Result<()> {
    let level_dat = fs.read(&fs::join(&[&src.folder, "level.dat"]), 16 * 1024 * 1024).await?;
    for (dim, inner, suffix) in [(&src.nether, "DIM-1", "_nether"), (&src.end, "DIM1", "_the_end")] {
        let Some(d) = dim else { continue };
        let own = fs::join(&[&src.folder, inner]);
        if split {
            let world = format!("{level}{suffix}");
            fs.create_dir(&world).await?;
            mv(fs, d, &fs::join(&[&world, inner])).await?;
            if let Some(bytes) = &level_dat {
                fs.write(&fs::join(&[&world, "level.dat"]), bytes.clone()).await?;
            }
        } else if *d != own && !src.modern {
            // a server's split world into one vanilla folder
            mv(fs, d, &own).await?;
        }
    }
    mv(fs, &src.folder, level).await?;
    for f in ["session.lock", "uid.dat"] {
        remove(fs, &fs::join(&[level, f])).await;
        if split {
            remove(fs, &fs::join(&[&format!("{level}_nether"), f])).await;
            remove(fs, &fs::join(&[&format!("{level}_the_end"), f])).await;
        }
    }
    Ok(())
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::mc::fs::LocalFs;

    #[test]
    fn archive_names() {
        assert!(valid_archive_name("My World.zip"));
        assert!(valid_archive_name("map.tar.gz"));
        assert!(!valid_archive_name("../x.zip"));
        assert!(!valid_archive_name("x.exe"));
        assert!(!valid_archive_name(".hidden.zip"));
    }

    fn touch(root: &std::path::Path, path: &str) {
        let p = root.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b"x").unwrap();
    }

    #[tokio::test]
    async fn finds_singleplayer_and_split_worlds() {
        let dir = tempfile::tempdir().unwrap();
        let fs = LocalFs(dir.path().to_path_buf());
        // a singleplayer save inside a folder, with a resource pack
        touch(dir.path(), "a/My Map/level.dat");
        touch(dir.path(), "a/My Map/region/r.0.0.mca");
        touch(dir.path(), "a/My Map/DIM-1/region/r.0.0.mca");
        touch(dir.path(), "a/My Map/resources.zip");
        let s = scan(&fs, "a").await.unwrap();
        assert_eq!(s.folder, "a/My Map");
        assert_eq!(s.nether.as_deref(), Some("a/My Map/DIM-1"));
        assert_eq!(s.end, None);
        assert_eq!(s.resource_pack.as_deref(), Some("a/My Map/resources.zip"));

        // a Bukkit server's folders
        touch(dir.path(), "b/world/level.dat");
        touch(dir.path(), "b/world/region/r.0.0.mca");
        touch(dir.path(), "b/world_nether/level.dat");
        touch(dir.path(), "b/world_nether/DIM-1/region/r.0.0.mca");
        touch(dir.path(), "b/world_the_end/level.dat");
        touch(dir.path(), "b/world_the_end/DIM1/region/r.0.0.mca");
        let s = scan(&fs, "b").await.unwrap();
        assert_eq!(s.folder, "b/world");
        assert_eq!(s.nether.as_deref(), Some("b/world_nether/DIM-1"));
        assert_eq!(s.end.as_deref(), Some("b/world_the_end/DIM1"));

        // a 26.x save
        touch(dir.path(), "c/level.dat");
        touch(dir.path(), "c/dimensions/minecraft/overworld/region/r.0.0.mca");
        touch(dir.path(), "c/dimensions/minecraft/the_end/region/r.0.0.mca");
        let s = scan(&fs, "c").await.unwrap();
        assert!(s.modern);
        assert_eq!(s.overworld.as_deref(), Some("c/dimensions/minecraft/overworld"));
        assert_eq!(s.end.as_deref(), Some("c/dimensions/minecraft/the_end"));
        assert_eq!(s.nether, None);

        assert!(scan(&fs, "a/My Map/region").await.is_err());
    }

    #[test]
    fn download_folders() {
        use crate::worlds::{WorldEntry, WorldGroup};
        let w = |folder: &str, world_folder: &str| WorldEntry::test(folder, world_folder);
        let g = WorldGroup::test("world", true, vec![w("world", "world"), w("world/DIM-1", "world"), w("world_nether/DIM-1", "world_nether")]);
        assert_eq!(group_folders(&g, "world", &LayoutKind::Legacy), vec!["world", "world_nether"]);
        assert_eq!(group_folders(&g, "world", &LayoutKind::Modern), vec!["world"]);
    }
}
