//! `/api/client/servers/{server}/extensions/dev.xcrafttm.mcmanager/...`

use crate::{
    ctx::Ctx,
    mc::{item, models, player::{InventoryOp, PlayerPatch}},
    chat, content, media, notes, players,
    players::PlayerAction,
    plugin_jar, quick_settings, snapshots, templates, world_settings,
};
use utoipa_axum::router::OpenApiRouter;
use axum::{
    extract::{Path, Query},
    routing::{delete, get, post, put},
};
use crate::nbt::CompoundExt;
use serde::Deserialize;
use serde_json::json;
use shared::{
    GetState, State,
    models::{
        server::{GetServer, GetServerActivityLogger},
        user::{GetPermissionManager, GetUser},
    },
    response::{ApiResponse, ApiResponseResult},
};

pub const P_READ: &str = "mc-manager.players-read";
pub const P_EDIT: &str = "mc-manager.players-edit";
pub const P_INVENTORY: &str = "mc-manager.players-inventory";
pub const P_MODERATE: &str = "mc-manager.players-moderate";
pub const P_NOTES: &str = "mc-manager.players-notes";
pub const P_MAP: &str = "mc-manager.map";
pub const P_PLUGIN: &str = "mc-manager.plugin";
pub const P_CHAT: &str = "mc-manager.chat";
pub const P_SETTINGS: &str = "mc-manager.settings";
pub const P_WORLDS: &str = "mc-manager.worlds";
pub const P_VERSIONS: &str = "mc-manager.versions";
pub const P_CONTENT: &str = "mc-manager.content";
pub const P_CONFIGS: &str = "mc-manager.configs";

fn bad(e: impl std::fmt::Display) -> ApiResponse {
    ApiResponse::error(e.to_string())
}

fn parse_player(s: &str) -> Result<uuid::Uuid, ApiResponse> {
    uuid::Uuid::parse_str(s).map_err(|_| ApiResponse::error("invalid player uuid"))
}

async fn ctx(state: &State, server: GetServer) -> Result<Ctx, ApiResponse> {
    Ctx::new(state, server.0).await.map_err(|e| bad(format!("{e:#}")))
}

fn json(v: impl serde::Serialize) -> ApiResponseResult {
    ApiResponse::new_serialized(v).ok()
}

/// Refuses a module an admin switched off (for checks the route layer can't make by path).
fn module(ctx: &Ctx, name: &str) -> Result<(), ApiResponse> {
    if crate::modules::enabled(&ctx.settings, name) {
        Ok(())
    } else {
        Err(ApiResponse::error(format!("the {name} module is switched off")).with_status(axum::http::StatusCode::FORBIDDEN))
    }
}

/// Whether the extension serves this server and which modules are on (for every user of the server).
async fn features(state: GetState, server: GetServer) -> ApiResponseResult {
    let settings = crate::settings::get(&state).await;
    json(crate::modules::features(&settings, &server.0))
}

#[derive(Deserialize)]
struct RefreshQuery {
    #[serde(default)]
    refresh: bool,
}

async fn overview(state: GetState, permissions: GetPermissionManager, server: GetServer, Query(q): Query<RefreshQuery>) -> ApiResponseResult {
    let any = [P_READ, P_MAP, P_PLUGIN, P_SETTINGS, P_WORLDS, P_VERSIONS, P_CHAT, P_CONTENT, P_CONFIGS]
        .iter()
        .any(|p| permissions.has_server_permission(p).is_ok());
    if !any {
        permissions.has_server_permission(P_READ)?;
    }
    let ctx = ctx(&state, server).await?;
    if q.refresh {
        crate::bridge::forget(ctx.uuid());
    }
    let info = ctx.info(q.refresh).await.map_err(bad)?;
    let bundled = plugin_jar::bundled_for(&info);
    let running = info.plugin.as_ref().and_then(|p| p.jar_sha256.clone());
    // only needed while the running helper differs from the bundled one
    let file = match (&bundled, &running) {
        (Some((_, _, sha)), Some(r)) if r != sha => plugin_jar::installed_sha256(&ctx, &info).await,
        _ => None,
    };
    json(json!({
        "plugin_bundled_version": plugin_jar::VERSION,
        "plugin_bundled_sha256": bundled.as_ref().map(|(_, _, sha)| sha.clone()),
        "plugin_available": bundled.is_some(),
        "plugin_file_sha256": file,
        "info": info,
    }))
}

/// Just the helper plugin's state (a fresh connection), for pages waiting for it to come up.
async fn plugin_status(state: GetState, permissions: GetPermissionManager, server: GetServer) -> ApiResponseResult {
    let any = [P_READ, P_MAP, P_PLUGIN, P_SETTINGS, P_WORLDS, P_VERSIONS, P_CHAT, P_CONTENT, P_CONFIGS]
        .iter()
        .any(|p| permissions.has_server_permission(p).is_ok());
    if !any {
        permissions.has_server_permission(P_READ)?;
    }
    let ctx = ctx(&state, server).await?;
    // a cached connection may belong to a plugin that has been replaced or stopped
    crate::bridge::forget(ctx.uuid());
    let plugin = ctx.hello().await.ok();
    let mut installed = false;
    // plugins/ on Bukkit and Velocity, mods/ for the helper mod
    for dir in ["plugins", "mods"] {
        installed |= crate::mc::fs::ServerFs::list(&ctx.fs, dir)
            .await
            .ok()
            .flatten()
            .is_some_and(|p| p.iter().any(|e| e.name.starts_with("CalagopusMcManager") && e.name.ends_with(".jar")));
    }
    json(json!({ "plugin": plugin, "plugin_installed": installed }))
}

async fn install_plugin(state: GetState, permissions: GetPermissionManager, server: GetServer, logger: GetServerActivityLogger) -> ApiResponseResult {
    permissions.has_server_permission(P_PLUGIN)?;
    let ctx = ctx(&state, server).await?;
    let info = ctx.info(true).await.map_err(bad)?;
    let file = plugin_jar::install(&ctx, &info).await.map_err(bad)?;
    ctx.invalidate();
    logger.log("server:mcmanager.plugin-install", json!({ "file": file, "version": plugin_jar::VERSION })).await;
    json(json!({ "file": file }))
}

async fn list_players(state: GetState, permissions: GetPermissionManager, server: GetServer) -> ApiResponseResult {
    permissions.has_server_permission(P_READ)?;
    let ctx = ctx(&state, server).await?;
    json(players::list(&ctx).await.map_err(bad)?)
}

async fn get_player(state: GetState, permissions: GetPermissionManager, server: GetServer, Path((_, player)): Path<(String, String)>) -> ApiResponseResult {
    permissions.has_server_permission(P_READ)?;
    let uuid = parse_player(&player)?;
    let ctx = ctx(&state, server).await?;
    let mut detail = players::detail(&ctx, uuid).await.map_err(bad)?;
    // hide the IP unless the user may moderate
    if permissions.has_server_permission(P_MODERATE).is_err() {
        for live in [detail.live.as_mut(), detail.last_live.as_mut()].into_iter().flatten() {
            if let Some(o) = live.as_object_mut() {
                o.remove("ip");
            }
        }
    }
    json(detail)
}

#[derive(Deserialize)]
struct StreamQuery {
    topics: String,
}

/// Live updates (player list, open players, the main world) as Server-Sent Events (see `stream`).
async fn live_stream(state: GetState, permissions: GetPermissionManager, server: GetServer, Query(q): Query<StreamQuery>) -> ApiResponseResult {
    use crate::stream::Topic;
    let ctx = ctx(&state, server).await?;
    // every topic as its GET route allows it; topics this user may not see are left out
    let allowed = |t: &Topic| match t {
        Topic::Players | Topic::Player(_) => permissions.has_server_permission(P_READ).is_ok() && crate::modules::enabled(&ctx.settings, "players"),
        Topic::World => permissions.has_server_permission(P_SETTINGS).is_ok() && crate::modules::enabled(&ctx.settings, "quick_settings"),
        Topic::Positions => {
            [P_MAP, P_READ].iter().any(|p| permissions.has_server_permission(p).is_ok()) && crate::modules::enabled(&ctx.settings, "map")
        }
    };
    let mut topics: Vec<Topic> = Vec::new();
    for t in q.topics.split(',').filter_map(Topic::parse) {
        if !topics.contains(&t) && allowed(&t) {
            topics.push(t);
        }
    }
    if topics.is_empty() {
        permissions.has_server_permission(P_READ)?;
        return Err(bad("no topic to follow: players, player:<uuid>, world, positions"));
    }
    if topics.len() > 6 {
        return Err(bad("at most 6 topics"));
    }
    // like GET /players/{uuid}: the IP only for those who may moderate
    let moderate = permissions.has_server_permission(P_MODERATE).is_ok();
    let body = crate::stream::open(&state, &ctx.server, topics, move |topic, v| {
        let mut v = v.clone();
        if !moderate && matches!(topic, Topic::Player(_)) {
            for key in ["live", "last_live"] {
                if let Some(live) = v.get_mut(key).and_then(|l| l.as_object_mut()) {
                    live.remove("ip");
                }
            }
        }
        v
    })
    .map_err(|e| ApiResponse::error(e).with_status(axum::http::StatusCode::TOO_MANY_REQUESTS))?;
    ApiResponse::new(body)
        .with_header("Content-Type", "text/event-stream")
        .with_header("Cache-Control", "no-cache, no-transform")
        .with_header("X-Accel-Buffering", "no")
        .ok()
}

#[derive(Deserialize)]
struct WhitelistPayload {
    name: String,
}

/// Whitelists a player by name (also someone who never joined).
async fn whitelist_name(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    logger: GetServerActivityLogger,
    shared::Payload(data): shared::Payload<WhitelistPayload>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_MODERATE)?;
    let ctx = ctx(&state, server).await?;
    module(&ctx, "moderation")?;
    let (uuid, result) = players::whitelist_by_name(&ctx, data.name.trim()).await.map_err(|e| bad(format!("{e:#}")))?;
    logger
        .log("server:mcmanager.player-action", json!({ "player": uuid, "name": data.name.trim(), "channel": result.channel, "action": { "action": "whitelist_add" } }))
        .await;
    json(json!({ "uuid": uuid, "channel": result.channel }))
}

#[derive(Deserialize)]
struct NameQuery {
    name: Option<String>,
}

async fn patch_player(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    logger: GetServerActivityLogger,
    Path((_, player)): Path<(String, String)>,
    Query(q): Query<NameQuery>,
    shared::Payload(patch): shared::Payload<PlayerPatch>,
) -> ApiResponseResult {
    let errors = patch.validate();
    if !errors.is_empty() {
        return ApiResponse::errors(errors).ok();
    }
    permissions.has_server_permission(P_EDIT)?;
    let uuid = parse_player(&player)?;
    let ctx = ctx(&state, server).await?;
    let result = players::update(&ctx, uuid, q.name.as_deref(), &patch).await.map_err(bad)?;
    logger
        .log("server:mcmanager.player-update", json!({ "player": uuid, "name": q.name, "channel": result.channel, "patch": patch }))
        .await;
    json(json!({ "channel": result.channel }))
}

#[derive(Deserialize)]
struct InventoryPayload {
    ops: Vec<InventoryOp>,
    #[serde(default)]
    expect: Option<std::collections::HashMap<String, String>>,
}

#[allow(clippy::too_many_arguments)] // axum extractors
async fn inventory(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    user: GetUser,
    logger: GetServerActivityLogger,
    Path((_, player)): Path<(String, String)>,
    Query(q): Query<NameQuery>,
    shared::Payload(data): shared::Payload<InventoryPayload>,
) -> ApiResponseResult {
    if data.ops.is_empty() || data.ops.len() > 128 {
        return ApiResponse::error("ops: between 1 and 128 operations").ok();
    }
    permissions.has_server_permission(P_INVENTORY)?;
    let uuid = parse_player(&player)?;
    let ctx = ctx(&state, server).await?;
    // verify preconditions once before taking a snapshot so stale requests fail cleanly with 409
    let pre_storage = players::storage(&ctx, uuid).await.ok().flatten();
    if let (Some(exp), Some((view, _))) = (&data.expect, &pre_storage)
        && !exp.is_empty()
        && let Err(e) = players::check_expect(view, exp)
    {
        return if e.downcast_ref::<players::ConflictError>().is_some() {
            ApiResponse::error(format!("{e:#}")).with_status(axum::http::StatusCode::CONFLICT).ok()
        } else {
            Err(bad(format!("{e:#}")))
        };
    }
    if let Some((view, source)) = &pre_storage {
        snapshots::save_view(&ctx, uuid, &snapshots::Author { uuid: user.uuid, name: &user.username }, "inventory", source, view).await;
    }
    let result = match players::inventory(&ctx, uuid, q.name.as_deref(), &data.ops, data.expect.as_ref()).await {
        Ok(r) => r,
        Err(e) if e.downcast_ref::<players::ConflictError>().is_some() => {
            return ApiResponse::error(format!("{e:#}")).with_status(axum::http::StatusCode::CONFLICT).ok();
        }
        Err(e) => return Err(bad(format!("{e:#}"))),
    };
    let summary: Vec<String> = data
        .ops
        .iter()
        .map(|o| match o {
            InventoryOp::Set { slot, item: Some(i) } => format!("set {slot} {}", if i.raw.is_some() { "raw".into() } else { item::normalize_id(&i.id) }),
            InventoryOp::Set { slot, item: None } => format!("clear {slot}"),
            InventoryOp::Move { from, to } => format!("move {from} {to}"),
            InventoryOp::Clear { target } => format!("clear {target}"),
        })
        .collect();
    logger
        .log("server:mcmanager.player-inventory", json!({ "player": uuid, "name": q.name, "channel": result.channel, "ops": summary }))
        .await;
    json(json!({ "channel": result.channel }))
}

async fn list_snapshots(state: GetState, permissions: GetPermissionManager, server: GetServer, Path((_, player)): Path<(String, String)>) -> ApiResponseResult {
    permissions.has_server_permission(P_INVENTORY)?;
    let uuid = parse_player(&player)?;
    let ctx = ctx(&state, server).await?;
    json(json!({ "snapshots": snapshots::list(&ctx, uuid).await.map_err(bad)?, "keep": snapshots::KEEP }))
}

async fn get_snapshot(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    Path((_, player, id)): Path<(String, String, String)>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_INVENTORY)?;
    let uuid = parse_player(&player)?;
    let id = uuid::Uuid::parse_str(&id).map_err(|_| ApiResponse::error("invalid snapshot uuid"))?;
    let ctx = ctx(&state, server).await?;
    let Some((snapshot, items)) = snapshots::get(&ctx, uuid, id).await.map_err(bad)? else {
        return ApiResponse::error("snapshot not found").with_status(axum::http::StatusCode::NOT_FOUND).ok();
    };
    let dv = match snapshot.data_version {
        Some(dv) => dv,
        None => ctx.info(false).await.ok().and_then(|i| i.data_version).unwrap_or(item::DV_NBT_TEXT),
    };
    let items: Vec<serde_json::Value> = snapshots::views(&items, dv).into_iter().map(|(slot, item)| json!({ "slot": slot, "item": item })).collect();
    json(json!({ "snapshot": snapshot, "items": items }))
}

/// Puts a snapshot back (a snapshot of the current state comes first, so this can be undone too).
async fn restore_snapshot(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    user: GetUser,
    logger: GetServerActivityLogger,
    Path((_, player, id)): Path<(String, String, String)>,
    Query(q): Query<NameQuery>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_INVENTORY)?;
    let uuid = parse_player(&player)?;
    let id = uuid::Uuid::parse_str(&id).map_err(|_| ApiResponse::error("invalid snapshot uuid"))?;
    let ctx = ctx(&state, server).await?;
    let Some((snapshot, items)) = snapshots::get(&ctx, uuid, id).await.map_err(bad)? else {
        return ApiResponse::error("snapshot not found").with_status(axum::http::StatusCode::NOT_FOUND).ok();
    };
    // without what the player carries now there is nothing to undo the restore with: refuse
    let Some(current) = snapshots::before_change(&ctx, uuid, &snapshots::Author { uuid: user.uuid, name: &user.username }, "restore").await else {
        return ApiResponse::error("can't keep what the player carries now as a snapshot (no player data, or the helper didn't answer), so the restore couldn't be undone; nothing was changed").ok();
    };
    let ops = snapshots::restore_ops(&items, Some(&current));
    if ops.is_empty() {
        return json(json!({ "channel": "none", "changed": 0 }));
    }
    let result = players::inventory(&ctx, uuid, q.name.as_deref(), &ops, None).await.map_err(bad)?;
    logger
        .log(
            "server:mcmanager.player-inventory-restore",
            json!({ "player": uuid, "name": q.name, "channel": result.channel, "snapshot": snapshot.uuid, "taken": snapshot.created, "slots": ops.len() }),
        )
        .await;
    json(json!({ "channel": result.channel, "changed": ops.len() }))
}

#[allow(clippy::too_many_arguments)] // axum extractors
async fn action(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    user: GetUser,
    logger: GetServerActivityLogger,
    Path((_, player)): Path<(String, String)>,
    Query(q): Query<NameQuery>,
    shared::Payload(action): shared::Payload<PlayerAction>,
) -> ApiResponseResult {
    let errors = action.validate();
    if !errors.is_empty() {
        return ApiResponse::errors(errors).ok();
    }
    permissions.has_server_permission(if action.is_moderation() { P_MODERATE } else { P_EDIT })?;
    let uuid = parse_player(&player)?;
    let ctx = ctx(&state, server).await?;
    if action.is_moderation() {
        module(&ctx, "moderation")?;
    }
    // the player drops everything (unless keepInventory): a snapshot to give it back
    if matches!(action, PlayerAction::Kill) && crate::modules::enabled(&ctx.settings, "inventory") {
        snapshots::before_change(&ctx, uuid, &snapshots::Author { uuid: user.uuid, name: &user.username }, "kill").await;
    }
    let result = players::action(&ctx, uuid, q.name.as_deref(), &action).await.map_err(bad)?;
    logger
        .log("server:mcmanager.player-action", json!({ "player": uuid, "name": q.name, "channel": result.channel, "action": action }))
        .await;
    json(json!({ "channel": result.channel }))
}

#[derive(Deserialize)]
struct BulkTarget {
    uuid: String,
    #[serde(default)]
    name: Option<String>,
}

#[derive(Deserialize)]
struct BulkPayload {
    players: Vec<BulkTarget>,
    action: PlayerAction,
}

/// One action on many players; each player's result is reported, a failure doesn't stop the rest.
async fn bulk_action(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    user: GetUser,
    logger: GetServerActivityLogger,
    shared::Payload(data): shared::Payload<BulkPayload>,
) -> ApiResponseResult {
    let errors = data.action.validate();
    if !errors.is_empty() {
        return ApiResponse::errors(errors).ok();
    }
    if data.players.is_empty() || data.players.len() > 1000 {
        return Err(bad("select between 1 and 1000 players"));
    }
    if matches!(data.action, PlayerAction::TeleportToPlayer { .. } | PlayerAction::SendToServer { .. }) {
        return Err(bad("this action works on one player at a time"));
    }
    permissions.has_server_permission(if data.action.is_moderation() { P_MODERATE } else { P_EDIT })?;
    let mut targets = Vec::with_capacity(data.players.len());
    for t in &data.players {
        targets.push((parse_player(&t.uuid)?, t.name.clone()));
    }
    let ctx = ctx(&state, server).await?;
    if data.action.is_moderation() {
        module(&ctx, "moderation")?;
    }
    let snapshot_kill = matches!(data.action, PlayerAction::Kill) && crate::modules::enabled(&ctx.settings, "inventory");
    let author_uuid = user.uuid;
    let author_name = user.username.clone();
    let ctx = &ctx;
    let action = &data.action;
    use futures_util::StreamExt;
    let results: Vec<_> = futures_util::stream::iter(targets.clone())
        .map(|(uuid, name)| {
            let author_name = author_name.clone();
            async move {
                if snapshot_kill {
                    snapshots::before_change(ctx, uuid, &snapshots::Author { uuid: author_uuid, name: &author_name }, "kill").await;
                }
                match players::action(ctx, uuid, name.as_deref(), action).await {
                    Ok(r) => json!({ "uuid": uuid, "ok": true, "channel": r.channel }),
                    Err(e) => json!({ "uuid": uuid, "ok": false, "error": format!("{e:#}") }),
                }
            }
        })
        .buffered(8)
        .collect()
        .await;
    let ok = results.iter().filter(|r| r["ok"] == true).count();
    logger
        .log(
            "server:mcmanager.player-bulk-action",
            json!({ "players": targets.iter().map(|(u, n)| json!({ "uuid": u, "name": n })).collect::<Vec<_>>(), "action": data.action, "succeeded": ok }),
        )
        .await;
    json(json!({ "results": results, "succeeded": ok, "failed": results.len() - ok }))
}

#[derive(Deserialize)]
struct BulkWhitelistPayload {
    names: Vec<String>,
}

/// Whitelists several names at once, also players who never joined.
async fn bulk_whitelist(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    logger: GetServerActivityLogger,
    shared::Payload(data): shared::Payload<BulkWhitelistPayload>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_MODERATE)?;
    let mut names: Vec<String> = data.names.iter().map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup_by_key(|n| n.to_lowercase());
    if names.is_empty() || names.len() > 200 {
        return Err(bad("enter between 1 and 200 names"));
    }
    let ctx = ctx(&state, server).await?;
    module(&ctx, "moderation")?;
    let mut results = Vec::new();
    // one at a time: Mojang rate-limits name lookups
    for name in &names {
        results.push(match players::whitelist_by_name(&ctx, name).await {
            Ok((uuid, r)) => json!({ "name": name, "uuid": uuid, "ok": true, "channel": r.channel }),
            Err(e) => json!({ "name": name, "ok": false, "error": format!("{e:#}") }),
        });
    }
    let ok = results.iter().filter(|r| r["ok"] == true).count();
    logger.log("server:mcmanager.player-bulk-whitelist", json!({ "names": names, "succeeded": ok })).await;
    json(json!({ "results": results, "succeeded": ok, "failed": results.len() - ok }))
}

async fn stats(state: GetState, permissions: GetPermissionManager, server: GetServer, Path((_, player)): Path<(String, String)>) -> ApiResponseResult {
    permissions.has_server_permission(P_READ)?;
    let uuid = parse_player(&player)?;
    let ctx = ctx(&state, server).await?;
    json(players::stats(&ctx, uuid).await.map_err(bad)?)
}

async fn advancements(state: GetState, permissions: GetPermissionManager, server: GetServer, Path((_, player)): Path<(String, String)>) -> ApiResponseResult {
    permissions.has_server_permission(P_READ)?;
    let uuid = parse_player(&player)?;
    let ctx = ctx(&state, server).await?;
    json(players::advancements(&ctx, uuid).await.map_err(bad)?)
}

async fn history(state: GetState, permissions: GetPermissionManager, server: GetServer, Path((_, player)): Path<(String, String)>) -> ApiResponseResult {
    permissions.has_server_permission(P_READ)?;
    let uuid = parse_player(&player)?;
    let ctx = ctx(&state, server).await?;
    let mut events = players::history(&ctx, uuid, 1000).await.map_err(bad)?;
    if permissions.has_server_permission(P_MODERATE).is_err() {
        for e in events.iter_mut() {
            if let Some(o) = e.as_object_mut() {
                o.remove("ip");
            }
        }
    }
    json(json!({ "events": events }))
}

#[derive(Deserialize)]
struct SkinQuery {
    name: Option<String>,
    texture: Option<String>,
}

fn png(bytes: Vec<u8>, max_age: u32) -> ApiResponseResult {
    ApiResponse::new(axum::body::Body::from(bytes))
        .with_header("Content-Type", "image/png")
        .with_header("Cache-Control", format!("private, max-age={max_age}"))
        .with_header("X-Content-Type-Options", "nosniff")
        .ok()
}

async fn skin(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    Path((_, player)): Path<(String, String)>,
    Query(q): Query<SkinQuery>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_READ)?;
    let uuid = parse_player(&player)?;
    let ctx = ctx(&state, server).await?;
    match media::skin(&ctx, uuid, q.name.as_deref(), q.texture.as_deref()).await {
        Ok(Some(bytes)) => png(bytes, 3600),
        Ok(None) => ApiResponse::error("no skin").with_status(axum::http::StatusCode::NOT_FOUND).ok(),
        Err(e) => Err(bad(e)),
    }
}

async fn map_index(state: GetState, permissions: GetPermissionManager, server: GetServer) -> ApiResponseResult {
    permissions.has_server_permission(P_MAP)?;
    let ctx = ctx(&state, server).await?;
    let dimensions = media::map_index(&ctx).await.map_err(bad)?;
    let spawn = ctx.bridge("info", json!({})).await.ok().and_then(|i| i.get("worlds").cloned());
    let saved = if permissions.has_server_permission(P_READ).is_ok() {
        media::saved_positions(&ctx, 200).await.unwrap_or_default()
    } else {
        Vec::new()
    };
    json(json!({ "dimensions": dimensions, "worlds": spawn, "enabled": ctx.settings.maps, "saved_positions": saved }))
}

#[derive(Deserialize)]
struct TileQuery {
    dimension: String,
    x: i32,
    z: i32,
    /// the region's mtime from the map index
    v: Option<i64>,
    #[serde(default = "one")]
    scale: u32,
}

fn one() -> u32 {
    1
}

async fn map_tile(state: GetState, permissions: GetPermissionManager, server: GetServer, Query(q): Query<TileQuery>) -> ApiResponseResult {
    permissions.has_server_permission(P_MAP)?;
    let ctx = ctx(&state, server).await?;
    match media::map_tile(&ctx, &q.dimension, q.x, q.z, q.v, q.scale).await {
        // the URL carries the region's mtime, so a cached copy is valid until the region changes
        Ok(Some(bytes)) => png(bytes, if q.v.is_some() { 86400 } else { 30 }),
        Ok(None) => ApiResponse::error("region not found").with_status(axum::http::StatusCode::NOT_FOUND).ok(),
        Err(e) => Err(bad(format!("{e:#}"))),
    }
}

#[derive(Deserialize)]
struct AssetQuery {
    path: String,
    /// Only the game's own assets (no texture or resource packs).
    #[serde(default)]
    vanilla: bool,
}

async fn asset(state: GetState, permissions: GetPermissionManager, server: GetServer, user: GetUser, Query(q): Query<AssetQuery>) -> ApiResponseResult {
    if [P_READ, P_MAP].iter().all(|p| permissions.has_server_permission(p).is_err()) {
        permissions.has_server_permission(P_READ)?;
    }
    if !crate::mc::assets::is_servable(&q.path) {
        return ApiResponse::error("asset not allowed").ok();
    }
    let ctx = ctx(&state, server).await?;
    let stack = if q.vanilla { ctx.vanilla_assets().await } else { ctx.assets_for(user.uuid).await }.map_err(|e| bad(format!("{e:#}")))?;
    let path = q.path.clone();
    let bytes = tokio::task::spawn_blocking(move || stack.read(&path)).await.map_err(bad)?;
    match bytes {
        Some(b) => ApiResponse::new(axum::body::Body::from(b))
            .with_header("Content-Type", crate::mc::assets::content_type(&q.path))
            .with_header("Cache-Control", "private, max-age=86400")
            .with_header("X-Content-Type-Options", "nosniff")
            .ok(),
        None => ApiResponse::error("asset not found").with_status(axum::http::StatusCode::NOT_FOUND).ok(),
    }
}

#[derive(Deserialize)]
struct FontQuery {
    #[serde(default)]
    vanilla: bool,
}

/// The game font's providers with every `reference` followed (one request instead of a chain).
async fn font(state: GetState, permissions: GetPermissionManager, server: GetServer, user: GetUser, Query(q): Query<FontQuery>) -> ApiResponseResult {
    if [P_READ, P_MAP].iter().all(|p| permissions.has_server_permission(p).is_err()) {
        permissions.has_server_permission(P_READ)?;
    }
    let ctx = ctx(&state, server).await?;
    let stack = if q.vanilla { ctx.vanilla_assets().await } else { ctx.assets_for(user.uuid).await }.map_err(|e| bad(format!("{e:#}")))?;
    let providers = tokio::task::spawn_blocking(move || {
        const MAX_FILES: usize = 64;
        const MAX_PROVIDERS: usize = 512;
        fn collect(
            stack: &crate::mc::assets::AssetStack,
            path: &str,
            depth: usize,
            visited: &mut std::collections::HashSet<String>,
            out: &mut Vec<serde_json::Value>,
        ) {
            if depth > 4 || out.len() >= MAX_PROVIDERS || visited.len() >= MAX_FILES {
                return;
            }
            if !crate::mc::assets::is_servable(path) || !visited.insert(path.to_string()) {
                return;
            }
            let Some(json) = stack.read_json(path) else { return };
            for p in json.get("providers").and_then(|p| p.as_array()).into_iter().flatten() {
                if out.len() >= MAX_PROVIDERS {
                    return;
                }
                let kind = p.get("type").and_then(|t| t.as_str()).unwrap_or("").trim_start_matches("minecraft:");
                match (kind, p.get("id").and_then(|i| i.as_str())) {
                    ("reference", Some(id)) => {
                        let (ns, name) = id.split_once(':').unwrap_or(("minecraft", id));
                        collect(stack, &format!("assets/{ns}/font/{name}.json"), depth + 1, visited, out);
                    }
                    _ => out.push(p.clone()),
                }
            }
        }
        let mut visited = std::collections::HashSet::new();
        let mut out = Vec::new();
        collect(&stack, "assets/minecraft/font/default.json", 0, &mut visited, &mut out);
        out
    })
    .await
    .map_err(bad)?;
    ApiResponse::new(axum::body::Body::from(serde_json::to_vec(&json!({ "providers": providers })).map_err(bad)?))
        .with_header("Content-Type", "application/json")
        .with_header("Cache-Control", "private, max-age=300")
        .ok()
}

#[derive(Deserialize)]
struct AssetsPayload {
    paths: Vec<String>,
}

/// Many textures in one request (base64, `null` when missing): item grids need hundreds, and one
/// request per texture runs into the panel's rate limit.
async fn assets_batch(state: GetState, permissions: GetPermissionManager, server: GetServer, user: GetUser, shared::Payload(data): shared::Payload<AssetsPayload>) -> ApiResponseResult {
    if [P_READ, P_MAP].iter().all(|p| permissions.has_server_permission(p).is_err()) {
        permissions.has_server_permission(P_READ)?;
    }
    if data.paths.len() > 256 {
        return ApiResponse::error("at most 256 assets per request").ok();
    }
    let paths: Vec<String> = data.paths.into_iter().filter(|p| crate::mc::assets::is_servable(p)).collect();
    let ctx = ctx(&state, server).await?;
    let stack = ctx.assets_for(user.uuid).await.map_err(|e| bad(format!("{e:#}")))?;
    let files = tokio::task::spawn_blocking(move || {
        use base64::Engine;
        let mut out = serde_json::Map::new();
        let mut total = 0usize;
        for p in paths {
            // keep responses bounded; the browser asks again for what is left out
            let v = match stack.read(&p) {
                Some(b) if total + b.len() <= 16 * 1024 * 1024 => {
                    total += b.len();
                    serde_json::Value::String(base64::engine::general_purpose::STANDARD.encode(b))
                }
                Some(_) => continue,
                None => serde_json::Value::Null,
            };
            out.insert(p, v);
        }
        out
    })
    .await
    .map_err(bad)?;
    json(json!({ "files": files }))
}

#[derive(Deserialize)]
struct ModelRequest {
    /// The model to show (the item's id or its `item_model`).
    id: String,
    trim: Option<String>,
    #[serde(default)]
    components: Vec<String>,
    /// The stack's state for model selection, and the key the client files the answer under.
    #[serde(default)]
    state: Option<crate::mc::model_state::ModelState>,
    #[serde(default)]
    key: Option<String>,
    /// The item's own id when `id` is an `item_model` (vanilla durability defaults).
    #[serde(default)]
    item: Option<String>,
    /// The player holding it (compass, clock, dimension, selected slot).
    #[serde(default)]
    holder: Option<crate::mc::model_state::Holder>,
    /// Where it is shown: `gui` (default), `thirdperson_righthand`, `thirdperson_lefthand`, `head`.
    #[serde(default)]
    context: Option<String>,
}

#[derive(Deserialize)]
struct ModelsPayload {
    items: Vec<ModelRequest>,
    /// Textures the client has already (left out of the answer).
    #[serde(default)]
    have: Vec<String>,
}

async fn item_models(state: GetState, permissions: GetPermissionManager, server: GetServer, user: GetUser, shared::Payload(data): shared::Payload<ModelsPayload>) -> ApiResponseResult {
    if data.items.len() > 512 {
        return ApiResponse::error("at most 512 items per request").ok();
    }
    permissions.has_server_permission(P_READ)?;
    let ctx = ctx(&state, server).await?;
    let stack = ctx.assets_for(user.uuid).await.map_err(|e| bad(format!("{e:#}")))?;
    let models = tokio::task::spawn_blocking(move || {
        let models = data
            .items
            .iter()
            .filter(|r| r.id.len() <= 128)
            .map(|r| {
                let key = r.key.clone().filter(|k| k.len() <= 4096).unwrap_or_else(|| match &r.trim {
                    Some(t) => format!("{}|{t}", r.id),
                    None => r.id.clone(),
                });
                let mut state = r.state.clone().unwrap_or_default();
                for c in &r.components {
                    let c = crate::mc::model_state::ns(c);
                    if !state.components.contains(&c) {
                        state.components.push(c);
                    }
                }
                let ctx = models::Context {
                    trim_material: r.trim.clone(),
                    state,
                    id: r.item.clone().unwrap_or_default(),
                    holder: r.holder.clone(),
                    display: r.context.clone().filter(|c| {
                        ["gui", "thirdperson_righthand", "thirdperson_lefthand", "firstperson_righthand", "firstperson_lefthand", "head", "ground", "fixed"].contains(&c.as_str())
                    }),
                    ..Default::default()
                };
                (key, models::resolve(&stack, &r.id, &ctx))
            })
            .collect::<indexmap::IndexMap<_, _>>();
        // the textures the models use come along, so drawing them needs no second round trip
        // (unless the client says it has them already)
        let have: std::collections::HashSet<&String> = data.have.iter().collect();
        let mut files = serde_json::Map::new();
        let mut total = 0usize;
        for path in models.values().flat_map(crate::mc::models::textures_of) {
            if files.contains_key(&path) || have.contains(&path) || !crate::mc::assets::is_servable(&path) {
                continue;
            }
            use base64::Engine;
            let v = match stack.read(&path) {
                Some(b) if total + b.len() <= 4 * 1024 * 1024 => {
                    total += b.len();
                    serde_json::Value::String(base64::engine::general_purpose::STANDARD.encode(b))
                }
                Some(_) => continue,
                None => serde_json::Value::Null,
            };
            files.insert(path, v);
        }
        (models, files)
    })
    .await
    .map_err(bad)?;
    json(json!({ "models": models.0, "files": models.1 }))
}

/// The game's English strings with every mod's and pack's own (item, block, enchantment names).
async fn lang(state: GetState, permissions: GetPermissionManager, server: GetServer, user: GetUser) -> ApiResponseResult {
    if [P_READ, P_MAP].iter().all(|p| permissions.has_server_permission(p).is_err()) {
        permissions.has_server_permission(P_READ)?;
    }
    let ctx = ctx(&state, server).await?;
    let stack = ctx.assets_for(user.uuid).await.map_err(|e| bad(format!("{e:#}")))?;
    let map = tokio::task::spawn_blocking(move || stack.lang()).await.map_err(bad)?;
    let body = serde_json::to_vec(&map).map_err(bad)?;
    ApiResponse::new(axum::body::Body::from(body))
        .with_header("Content-Type", "application/json")
        .with_header("Cache-Control", "private, max-age=300")
        .ok()
}

/// Enchantments of datapacks, plugins and mods (vanilla ones come from the game's strings).
async fn enchantments(state: GetState, permissions: GetPermissionManager, server: GetServer) -> ApiResponseResult {
    permissions.has_server_permission(P_READ)?;
    let ctx = ctx(&state, server).await?;
    json(json!({ "enchantments": content::registry::enchantments(&ctx).await }))
}

async fn item_ids(state: GetState, permissions: GetPermissionManager, server: GetServer, user: GetUser) -> ApiResponseResult {
    permissions.has_server_permission(P_READ)?;
    let ctx = ctx(&state, server).await?;
    let stack = ctx.assets_for(user.uuid).await.map_err(|e| bad(format!("{e:#}")))?;
    let mut ids = tokio::task::spawn_blocking(move || models::item_ids(&stack)).await.map_err(bad)?;
    // before 1.13 the assets are 1.13.2's: only what the old server has
    if ctx.info(false).await.ok().and_then(|i| i.data_version).is_some_and(|dv| dv < crate::mc::legacy::DV_FLATTENING) {
        ids.retain(|id| crate::mc::legacy::has_item(id));
    }
    json(json!({ "items": ids }))
}

async fn list_notes(state: GetState, permissions: GetPermissionManager, server: GetServer, Path((_, player)): Path<(String, String)>) -> ApiResponseResult {
    permissions.has_server_permission(P_NOTES)?;
    let uuid = parse_player(&player)?;
    json(json!({ "notes": notes::list(&state, server.0.uuid, uuid).await.map_err(bad)? }))
}

#[derive(Deserialize)]
struct NotePayload {
    content: String,
}

async fn item_templates(state: GetState, permissions: GetPermissionManager, server: GetServer, user: GetUser) -> ApiResponseResult {
    permissions.has_server_permission(P_READ)?;
    let dv = ctx(&state, server)
        .await
        .ok()
        .map(|c| async move { c.info(false).await.ok().and_then(|i| i.data_version) });
    let dv = match dv {
        Some(fut) => fut.await.unwrap_or(item::DV_NBT_TEXT),
        None => item::DV_NBT_TEXT,
    };
    let rows = templates::list(&state, user.uuid).await.map_err(bad)?;
    let items: Vec<serde_json::Value> = rows
        .into_iter()
        .filter_map(|(slot, snbt)| {
            let c = crate::nbt::snbt::parse_compound(&snbt).ok()?;
            let item_dv = c.get_i64("DataVersion").map(|n| n as i32).unwrap_or(dv);
            Some(json!({ "slot": slot, "item": crate::mc::item::view(&c, Some(slot as i32), item_dv) }))
        })
        .collect();
    json(json!({ "templates": items, "slots": templates::SLOTS }))
}

#[derive(Deserialize)]
struct TemplatePayload {
    /// SNBT of the item; null clears the slot
    raw: Option<String>,
}

async fn set_item_template(
    state: GetState,
    permissions: GetPermissionManager,
    user: GetUser,
    Path((_, slot)): Path<(String, i16)>,
    shared::Payload(data): shared::Payload<TemplatePayload>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_INVENTORY)?;
    if !(0..templates::SLOTS).contains(&slot) {
        return ApiResponse::error("invalid template slot").ok();
    }
    let raw = match data.raw.as_deref().map(str::trim) {
        Some(raw) if !raw.is_empty() => {
            if raw.len() > templates::MAX_SNBT {
                return ApiResponse::error("item is too large").ok();
            }
            let c = crate::nbt::snbt::parse_compound(raw).map_err(|e| bad(format!("item: {e}")))?;
            if c.get_str("id").is_none() {
                return ApiResponse::error("item: missing id").ok();
            }
            // normalized, so the stored text always parses back the same
            Some(crate::nbt::snbt::compound_to_snbt(&c))
        }
        _ => None,
    };
    templates::set(&state, user.uuid, slot, raw.as_deref()).await.map_err(bad)?;
    json(json!({}))
}

/// The view of an item given as SNBT (pasting from the clipboard).
#[derive(Deserialize)]
struct ParsePayload {
    raw: String,
}

async fn parse_item(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    shared::Payload(data): shared::Payload<ParsePayload>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_READ)?;
    if data.raw.len() > templates::MAX_SNBT {
        return ApiResponse::error("item is too large").ok();
    }
    let c = crate::nbt::snbt::parse_compound(data.raw.trim()).map_err(|e| bad(format!("item: {e}")))?;
    if c.get_str("id").is_none() {
        return ApiResponse::error("item: missing id").ok();
    }
    let dv = match ctx(&state, server).await {
        Ok(c) => c.info(false).await.ok().and_then(|i| i.data_version).unwrap_or(item::DV_NBT_TEXT),
        Err(_) => item::DV_NBT_TEXT,
    };
    let item_dv = c.get_i64("DataVersion").map(|n| n as i32).unwrap_or(dv);
    json(json!({ "item": crate::mc::item::view(&c, None, item_dv) }))
}

async fn add_note(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    user: GetUser,
    logger: GetServerActivityLogger,
    Path((_, player)): Path<(String, String)>,
    shared::Payload(data): shared::Payload<NotePayload>,
) -> ApiResponseResult {
    let content = data.content.trim();
    if content.is_empty() || content.chars().count() > 4000 {
        return ApiResponse::error("content: between 1 and 4000 characters").ok();
    }
    permissions.has_server_permission(P_NOTES)?;
    let uuid = parse_player(&player)?;
    let note = notes::add(&state, server.0.uuid, uuid, user.uuid, &user.username, content).await.map_err(bad)?;
    logger.log("server:mcmanager.player-note-create", json!({ "player": uuid })).await;
    json(json!({ "note": note }))
}

async fn delete_note(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    logger: GetServerActivityLogger,
    Path((_, player, note)): Path<(String, String, String)>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_NOTES)?;
    let uuid = parse_player(&player)?;
    let note = uuid::Uuid::parse_str(&note).map_err(|_| ApiResponse::error("invalid note id"))?;
    notes::delete(&state, server.0.uuid, uuid, note).await.map_err(bad)?;
    logger.log("server:mcmanager.player-note-delete", json!({ "player": uuid, "note": note })).await;
    json(json!({}))
}

#[derive(Deserialize)]
struct SurfaceQuery {
    dimension: String,
    x: i32,
    z: i32,
}

async fn map_surface(state: GetState, permissions: GetPermissionManager, server: GetServer, Query(q): Query<SurfaceQuery>) -> ApiResponseResult {
    if [P_MAP, P_EDIT].iter().all(|p| permissions.has_server_permission(p).is_err()) {
        permissions.has_server_permission(P_MAP)?;
    }
    let ctx = ctx(&state, server).await?;
    let y = media::standing_y(&ctx, &q.dimension, q.x, q.z).await.map_err(|e| bad(format!("{e:#}")))?;
    json(json!({ "y": y }))
}

async fn pregen_status(state: GetState, permissions: GetPermissionManager, server: GetServer) -> ApiResponseResult {
    permissions.has_server_permission(P_MAP)?;
    let ctx = ctx(&state, server).await?;
    json(media::pregen_status(&ctx).await.map_err(|e| bad(format!("{e:#}")))?)
}

async fn pregen_start(state: GetState, permissions: GetPermissionManager, server: GetServer) -> ApiResponseResult {
    permissions.has_server_permission(P_MAP)?;
    permissions.has_server_permission(P_SETTINGS)?;
    let ctx = ctx(&state, server).await?;
    json(media::pregen_start(&ctx).await.map_err(|e| bad(format!("{e:#}")))?)
}

#[derive(Deserialize)]
struct SinceQuery {
    #[serde(default)]
    since: i64,
}

async fn chat_history(state: GetState, permissions: GetPermissionManager, server: GetServer, Query(q): Query<SinceQuery>) -> ApiResponseResult {
    permissions.has_server_permission(P_CHAT)?;
    let ctx = ctx(&state, server).await?;
    json(chat::history(&ctx, q.since).await.map_err(|e| bad(format!("{e:#}")))?)
}

#[derive(Deserialize)]
struct ChatPayload {
    /// Plain text (logs, activity, length limits).
    message: String,
    /// The formatted version (`&` codes / MiniMessage parsed by the panel).
    component: Option<serde_json::Value>,
}

async fn chat_send(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    user: GetUser,
    logger: GetServerActivityLogger,
    shared::Payload(data): shared::Payload<ChatPayload>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_CHAT)?;
    let message = chat::validate(&data.message).map_err(bad)?;
    let ctx = ctx(&state, server).await?;
    chat::send(&ctx, &user.username, &message, data.component.as_ref()).await.map_err(|e| bad(format!("{e:#}")))?;
    logger.log("server:mcmanager.chat", json!({ "message": message })).await;
    json(json!({}))
}

#[derive(Deserialize)]
struct PrivatePayload {
    uuid: String,
    name: String,
    message: String,
    #[serde(default)]
    component: Option<serde_json::Value>,
}

async fn chat_private(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    user: GetUser,
    logger: GetServerActivityLogger,
    shared::Payload(data): shared::Payload<PrivatePayload>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_CHAT)?;
    let message = chat::validate(&data.message).map_err(bad)?;
    let player = parse_player(&data.uuid)?;
    let ctx = ctx(&state, server).await?;
    chat::send_private(&ctx, &user.username, player, &data.name, &message, data.component.as_ref())
        .await
        .map_err(|e| bad(format!("{e:#}")))?;
    logger.log("server:mcmanager.chat-private", json!({ "player": player, "name": data.name, "message": message })).await;
    json(json!({}))
}

async fn worlds_list(state: GetState, permissions: GetPermissionManager, server: GetServer) -> ApiResponseResult {
    permissions.has_server_permission(P_WORLDS)?;
    let ctx = ctx(&state, server).await?;
    json(crate::worlds::list(&ctx).await.map_err(|e| bad(format!("{e:#}")))?)
}

#[derive(Deserialize)]
struct WorldQuery {
    world: String,
}

async fn world_rules(state: GetState, permissions: GetPermissionManager, server: GetServer, Query(q): Query<WorldQuery>) -> ApiResponseResult {
    permissions.has_server_permission(P_WORLDS)?;
    let ctx = ctx(&state, server).await?;
    json(crate::worlds::rules(&ctx, &q.world).await.map_err(|e| bad(format!("{e:#}")))?)
}

async fn set_world_rules(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    logger: GetServerActivityLogger,
    Query(q): Query<WorldQuery>,
    shared::Payload(data): shared::Payload<crate::worlds::RulesPatch>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_WORLDS)?;
    let ctx = ctx(&state, server).await?;
    let result = crate::worlds::set_rules(&ctx, &q.world, &data).await.map_err(|e| bad(format!("{e:#}")))?;
    logger.log("server:mcmanager.game-rules", json!({ "worlds": result.worlds, "rules": data.rules })).await;
    json(result)
}

#[derive(Deserialize)]
struct GroupQuery {
    #[serde(default)]
    group: Option<String>,
}

async fn world_datapacks(state: GetState, permissions: GetPermissionManager, server: GetServer, Query(q): Query<GroupQuery>) -> ApiResponseResult {
    permissions.has_server_permission(P_WORLDS)?;
    let ctx = ctx(&state, server).await?;
    json(crate::worlds::group_datapacks(&ctx, q.group.as_deref()).await.map_err(|e| bad(format!("{e:#}")))?)
}

#[derive(Deserialize)]
struct DatapackPayload {
    id: String,
    action: crate::worlds::PackAction,
}

#[derive(Deserialize)]
struct GroupDatapackPayload {
    group: String,
    id: String,
    /// `move_to_main` or `remove`
    action: String,
}

async fn world_group_datapack_action(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    logger: GetServerActivityLogger,
    shared::Payload(data): shared::Payload<GroupDatapackPayload>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_WORLDS)?;
    if data.action == "remove" {
        permissions.has_server_permission("files.delete")?;
    }
    let ctx = ctx(&state, server).await?;
    crate::worlds::group_datapack_action(&ctx, &data.group, &data.id, &data.action).await.map_err(|e| bad(format!("{e:#}")))?;
    logger.log("server:mcmanager.datapack", json!({ "world": data.group, "datapack": data.id, "action": data.action })).await;
    json(json!({}))
}

async fn world_datapack_action(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    logger: GetServerActivityLogger,
    shared::Payload(data): shared::Payload<DatapackPayload>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_WORLDS)?;
    let ctx = ctx(&state, server).await?;
    crate::worlds::datapack_action(&ctx, &data.id, data.action.clone()).await.map_err(|e| bad(format!("{e:#}")))?;
    logger.log("server:mcmanager.datapack", json!({ "datapack": data.id, "action": format!("{:?}", data.action).to_lowercase() })).await;
    json(json!({}))
}

async fn world_create(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    logger: GetServerActivityLogger,
    shared::Payload(data): shared::Payload<crate::world_ops::CreateRequest>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_WORLDS)?;
    let ctx = ctx(&state, server).await?;
    let r = crate::world_ops::create(&ctx, &data).await.map_err(|e| bad(format!("{e:#}")))?;
    logger.log("server:mcmanager.world-create", json!({ "name": data.name, "environment": data.environment, "generation": data.generation })).await;
    json(r)
}

#[derive(Deserialize)]
struct WorldPayload {
    world: String,
}

async fn world_delete(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    logger: GetServerActivityLogger,
    shared::Payload(data): shared::Payload<WorldPayload>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_WORLDS)?;
    permissions.has_server_permission("files.delete")?;
    let ctx = ctx(&state, server).await?;
    crate::world_ops::delete(&ctx, &data.world).await.map_err(|e| bad(format!("{e:#}")))?;
    logger.log("server:mcmanager.world-delete", json!({ "world": data.world })).await;
    json(json!({}))
}

async fn world_recreate(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    logger: GetServerActivityLogger,
    shared::Payload(data): shared::Payload<crate::world_ops::RecreateRequest>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_WORLDS)?;
    permissions.has_server_permission("files.delete")?;
    let ctx = ctx(&state, server).await?;
    let r = crate::world_ops::recreate(&ctx, &data).await.map_err(|e| bad(format!("{e:#}")))?;
    logger.log("server:mcmanager.world-recreate", json!({ "world": data.world, "generation": data.generation, "mode": r.mode })).await;
    json(r)
}

#[derive(Deserialize)]
struct SeedPayload {
    world: String,
    seed: String,
}

async fn world_seed(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    logger: GetServerActivityLogger,
    shared::Payload(data): shared::Payload<SeedPayload>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_WORLDS)?;
    let ctx = ctx(&state, server).await?;
    let seed = crate::world_ops::set_seed(&ctx, &data.world, &data.seed).await.map_err(|e| bad(format!("{e:#}")))?;
    logger.log("server:mcmanager.world-seed", json!({ "world": data.world, "seed": seed.to_string() })).await;
    json(json!({ "seed": seed.to_string() }))
}

async fn world_stats(state: GetState, permissions: GetPermissionManager, server: GetServer) -> ApiResponseResult {
    permissions.has_server_permission(P_WORLDS)?;
    let ctx = ctx(&state, server).await?;
    json(json!({ "groups": crate::world_transfer::stats(&ctx).await.map_err(|e| bad(format!("{e:#}")))? }))
}

#[derive(Deserialize)]
struct DownloadPayload {
    group: String,
}

/// Saves the world and names its folders; the browser then downloads them with the panel's file
/// download (which needs the file permission).
async fn world_download(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    logger: GetServerActivityLogger,
    shared::Payload(data): shared::Payload<DownloadPayload>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_WORLDS)?;
    permissions.has_server_permission("files.read-content")?;
    let ctx = ctx(&state, server).await?;
    let folders = crate::world_transfer::prepare_download(&ctx, &data.group).await.map_err(|e| bad(format!("{e:#}")))?;
    logger.log("server:mcmanager.world-download", json!({ "world": data.group, "folders": folders })).await;
    json(json!({ "root": "/", "files": folders }))
}

/// Where the browser uploads an archive to import (with the panel's upload, which needs the
/// file permission).
async fn world_import_target(permissions: GetPermissionManager) -> ApiResponseResult {
    permissions.has_server_permission(P_WORLDS)?;
    permissions.has_server_permission("files.create")?;
    json(json!({ "directory": crate::world_transfer::IMPORTS }))
}

async fn world_import(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    logger: GetServerActivityLogger,
    shared::Payload(data): shared::Payload<crate::world_transfer::ImportRequest>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_WORLDS)?;
    permissions.has_server_permission("files.create")?;
    if data.mode == "replace" {
        permissions.has_server_permission("files.delete")?;
    }
    let ctx = ctx(&state, server).await?;
    crate::world_transfer::start_import(&ctx, data.clone()).await.map_err(|e| bad(format!("{e:#}")))?;
    logger.log("server:mcmanager.world-import", json!({ "file": data.file, "mode": data.mode, "name": data.name })).await;
    json(json!({}))
}

async fn world_job(permissions: GetPermissionManager, server: GetServer) -> ApiResponseResult {
    permissions.has_server_permission(P_WORLDS)?;
    json(json!({ "job": crate::world_ops::job(server.0.uuid) }))
}

async fn quick_settings(state: GetState, permissions: GetPermissionManager, server: GetServer) -> ApiResponseResult {
    permissions.has_server_permission(P_SETTINGS)?;
    let ctx = ctx(&state, server).await?;
    json(quick_settings::read(&ctx).await.map_err(|e| bad(format!("{e:#}")))?)
}

async fn update_quick_settings(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    logger: GetServerActivityLogger,
    shared::Payload(data): shared::Payload<quick_settings::QuickPatch>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_SETTINGS)?;
    if data.properties.len() + data.game_rules.len() > 100 {
        return ApiResponse::error("too many changes").ok();
    }
    let ctx = ctx(&state, server).await?;
    let result = quick_settings::write(&ctx, &data).await.map_err(|e| bad(format!("{e:#}")))?;
    logger
        .log(
            "server:mcmanager.quick-settings",
            json!({ "properties": data.properties, "game_rules": data.game_rules }),
        )
        .await;
    json(result)
}

async fn world_state(state: GetState, permissions: GetPermissionManager, server: GetServer) -> ApiResponseResult {
    permissions.has_server_permission(P_SETTINGS)?;
    let ctx = ctx(&state, server).await?;
    json(world_settings::read(&ctx).await.map_err(|e| bad(format!("{e:#}")))?)
}

async fn world_action(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    logger: GetServerActivityLogger,
    shared::Payload(action): shared::Payload<world_settings::WorldAction>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_SETTINGS)?;
    action.validate().map_err(bad)?;
    let ctx = ctx(&state, server).await?;
    let result = world_settings::apply(&ctx, &action).await.map_err(|e| bad(format!("{e:#}")))?;
    let detail = match &action {
        world_settings::WorldAction::Time { value } => json!({ "time": value }),
        world_settings::WorldAction::Weather { value } => json!({ "weather": value }),
        world_settings::WorldAction::Spawn { x, y, z } => json!({ "spawn": [x, y, z] }),
        world_settings::WorldAction::Border { center_x, center_z, size, .. } => json!({ "border": { "center_x": center_x, "center_z": center_z, "size": size } }),
    };
    logger.log("server:mcmanager.world", json!({ "change": detail, "live": result.live })).await;
    json(result)
}

async fn server_icon(state: GetState, permissions: GetPermissionManager, server: GetServer) -> ApiResponseResult {
    permissions.has_server_permission(P_SETTINGS)?;
    let ctx = ctx(&state, server).await?;
    match world_settings::icon(&ctx).await.map_err(bad)? {
        Some(bytes) => ApiResponse::new(axum::body::Body::from(bytes))
            .with_header("Content-Type", "image/png")
            .with_header("Cache-Control", "private, no-cache")
            .with_header("X-Content-Type-Options", "nosniff")
            .ok(),
        None => ApiResponse::error("no server icon").with_status(axum::http::StatusCode::NOT_FOUND).ok(),
    }
}

#[derive(Deserialize)]
struct IconPayload {
    /// base64 PNG
    data: String,
}

async fn set_server_icon(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    logger: GetServerActivityLogger,
    shared::Payload(data): shared::Payload<IconPayload>,
) -> ApiResponseResult {
    use base64::Engine;
    permissions.has_server_permission(P_SETTINGS)?;
    if data.data.len() > 4 * 1024 * 1024 {
        return ApiResponse::error("the icon is too large").ok();
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(data.data.trim()).map_err(|_| bad("invalid image data"))?;
    let ctx = ctx(&state, server).await?;
    let restart = world_settings::set_icon(&ctx, bytes).await.map_err(|e| bad(format!("{e:#}")))?;
    logger.log("server:mcmanager.server-icon", json!({ "action": "set" })).await;
    json(json!({ "restart": restart }))
}

async fn delete_server_icon(state: GetState, permissions: GetPermissionManager, server: GetServer, logger: GetServerActivityLogger) -> ApiResponseResult {
    permissions.has_server_permission(P_SETTINGS)?;
    let ctx = ctx(&state, server).await?;
    let restart = world_settings::delete_icon(&ctx).await.map_err(|e| bad(format!("{e:#}")))?;
    logger.log("server:mcmanager.server-icon", json!({ "action": "delete" })).await;
    json(json!({ "restart": restart }))
}

// ------------------------------------------------------------------------------------------------
// content

async fn content_target(state: GetState, permissions: GetPermissionManager, server: GetServer, Query(q): Query<RefreshQuery>) -> ApiResponseResult {
    permissions.has_server_permission(P_CONTENT)?;
    let ctx = ctx(&state, server).await?;
    let target = content::target(&ctx, q.refresh).await.map_err(|e| bad(format!("{e:#}")))?;
    json(json!({ "target": target, "software": content::SOFTWARE }))
}

#[derive(Deserialize)]
struct ContentSettingsPayload {
    /// `null` keeps, `""` resets to detection
    software: Option<String>,
    minecraft_version: Option<String>,
    /// `null` keeps, `""` removes
    curseforge_key: Option<String>,
    /// per kind (`plugin`, `mod`, `datapack`); `""` = the default folder
    folders: Option<std::collections::BTreeMap<String, String>>,
}

async fn content_settings(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    logger: GetServerActivityLogger,
    shared::Payload(data): shared::Payload<ContentSettingsPayload>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_CONTENT)?;
    if let Some(sw) = &data.software
        && !sw.is_empty()
        && !content::SOFTWARE.contains(&sw.as_str())
    {
        return ApiResponse::error("software: unknown server software").ok();
    }
    if let Some(v) = &data.minecraft_version
        && (v.len() > 32 || !v.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ')))
    {
        return ApiResponse::error("minecraft_version: invalid version").ok();
    }
    if let Some(k) = &data.curseforge_key
        && (k.len() > 200 || k.contains(['\n', '\r', '\0']))
    {
        return ApiResponse::error("curseforge_key: invalid key").ok();
    }
    if let Some(folders) = &data.folders {
        for (kind, folder) in folders {
            if !matches!(kind.as_str(), "plugin" | "mod" | "datapack") {
                return ApiResponse::error("folders: unknown content kind").ok();
            }
            if !folder.trim().is_empty() && !content::safe_folder(folder) {
                return ApiResponse::error(format!("folders: {folder:?} is not a folder inside the server")).ok();
            }
        }
    }
    let ctx = ctx(&state, server).await?;
    content::settings::update(
        &state,
        ctx.uuid(),
        content::settings::Update {
            software: data.software.as_deref(),
            minecraft_version: data.minecraft_version.as_deref(),
            curseforge_key: data.curseforge_key.as_deref(),
            folders: data.folders.as_ref(),
        },
    )
    .await
    .map_err(|e| bad(format!("{e:#}")))?;
    ctx.invalidate();
    logger
        .log(
            "server:mcmanager.content-settings",
            json!({ "software": data.software, "minecraft_version": data.minecraft_version, "folders": data.folders, "curseforge_key": data.curseforge_key.as_ref().map(|k| if k.is_empty() { "removed" } else { "set" }) }),
        )
        .await;
    let target = content::target(&ctx, true).await.map_err(|e| bad(format!("{e:#}")))?;
    json(json!({ "target": target, "software": content::SOFTWARE }))
}

#[derive(Deserialize)]
struct InstalledQuery {
    kind: content::Kind,
    #[serde(default)]
    updates: bool,
    #[serde(default)]
    refresh: bool,
}

async fn content_installed(state: GetState, permissions: GetPermissionManager, server: GetServer, Query(q): Query<InstalledQuery>) -> ApiResponseResult {
    permissions.has_server_permission(P_CONTENT)?;
    let ctx = ctx(&state, server).await?;
    let items = content::installed(&ctx, q.kind, q.updates, q.refresh).await.map_err(|e| bad(format!("{e:#}")))?;
    json(json!({ "items": items }))
}

async fn content_search(state: GetState, permissions: GetPermissionManager, server: GetServer, Query(q): Query<content::SearchQuery>) -> ApiResponseResult {
    permissions.has_server_permission(P_CONTENT)?;
    if q.query.len() > 200 {
        return ApiResponse::error("query: at most 200 characters").ok();
    }
    let ctx = ctx(&state, server).await?;
    json(content::search(&ctx, &q).await.map_err(|e| bad(format!("{e:#}")))?)
}

#[derive(Deserialize)]
struct SearchAllQuery {
    kind: content::Kind,
    #[serde(default)]
    query: String,
    #[serde(default)]
    sort: String,
}

/// One search across every store, merged into one list of projects.
async fn content_search_all(state: GetState, permissions: GetPermissionManager, server: GetServer, Query(q): Query<SearchAllQuery>) -> ApiResponseResult {
    permissions.has_server_permission(P_CONTENT)?;
    if q.query.len() > 200 {
        return ApiResponse::error("query: at most 200 characters").ok();
    }
    let ctx = ctx(&state, server).await?;
    json(content::search_all(&ctx, q.kind, &q.query, &q.sort).await.map_err(|e| bad(format!("{e:#}")))?)
}

#[derive(Deserialize)]
struct FiltersQuery {
    store: content::Store,
    kind: content::Kind,
}

async fn content_filters(state: GetState, permissions: GetPermissionManager, server: GetServer, Query(q): Query<FiltersQuery>) -> ApiResponseResult {
    permissions.has_server_permission(P_CONTENT)?;
    let ctx = ctx(&state, server).await?;
    let result = match q.store {
        content::Store::Modrinth => json!(content::modrinth::filters(&state.client, &state, q.kind).await.map_err(|e| bad(format!("{e:#}")))?),
        content::Store::Hangar => json!({ "categories": content::hangar::CATEGORIES.iter().map(|c| json!({ "name": c })).collect::<Vec<_>>() }),
        content::Store::Curseforge => {
            let key = content::settings::get(&state, ctx.uuid()).await.ok().and_then(|s| s.curseforge_key);
            match key {
                Some(key) => json!({ "categories": content::curseforge::categories(&state.client, &state, &key, q.kind).await.map_err(|e| bad(format!("{e:#}")))? }),
                None => json!({ "categories": [] }),
            }
        }
        content::Store::Spigot => json!({
            "categories": content::spigot::CATEGORIES
                .iter()
                .flat_map(|(id, name, children)| {
                    std::iter::once(json!({ "id": id, "name": name, "header": name })).chain(children.iter().map(move |(cid, cname)| json!({ "id": cid, "name": cname, "header": name })))
                })
                .collect::<Vec<_>>(),
        }),
        content::Store::Pumpkin => json!({
            "categories": content::pumpkin_market::CATEGORIES.iter().map(|c| json!({ "name": c })).collect::<Vec<_>>(),
        }),
    };
    json(result)
}

#[derive(Deserialize)]
struct ProjectQuery {
    store: content::Store,
    kind: content::Kind,
    id: String,
}

async fn content_project(state: GetState, permissions: GetPermissionManager, server: GetServer, Query(q): Query<ProjectQuery>) -> ApiResponseResult {
    permissions.has_server_permission(P_CONTENT)?;
    if q.id.is_empty() || q.id.len() > 128 {
        return ApiResponse::error("invalid project id").ok();
    }
    let ctx = ctx(&state, server).await?;
    json(content::project(&ctx, q.store, q.kind, &q.id).await.map_err(|e| bad(format!("{e:#}")))?)
}

async fn content_install(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    logger: GetServerActivityLogger,
    shared::Payload(req): shared::Payload<content::InstallRequest>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_CONTENT)?;
    if req.project_id.is_empty() || req.project_id.len() > 128 || req.version_id.as_ref().is_some_and(|v| v.len() > 128) {
        return ApiResponse::error("invalid project").ok();
    }
    let ctx = ctx(&state, server).await?;
    let plan = content::install(&ctx, &req).await.map_err(|e| bad(format!("{e:#}")))?;
    if !req.dry_run {
        logger
            .log(
                if req.replace.is_some() { "server:mcmanager.content-update" } else { "server:mcmanager.content-install" },
                json!({
                    "store": req.store,
                    "kind": req.kind,
                    "items": plan.items.iter().map(|i| json!({ "title": i.title, "version": i.version, "file": i.file_name, "replaces": i.replaces })).collect::<Vec<_>>(),
                }),
            )
            .await;
    }
    json(plan)
}

#[derive(Deserialize)]
struct ContentFilePayload {
    kind: content::Kind,
    file: String,
    #[serde(default)]
    enabled: bool,
}

async fn content_toggle(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    logger: GetServerActivityLogger,
    shared::Payload(data): shared::Payload<ContentFilePayload>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_CONTENT)?;
    let ctx = ctx(&state, server).await?;
    let file = content::set_enabled(&ctx, data.kind, &data.file, data.enabled).await.map_err(|e| bad(format!("{e:#}")))?;
    logger.log("server:mcmanager.content-toggle", json!({ "kind": data.kind, "file": data.file, "enabled": data.enabled })).await;
    json(json!({ "file": file }))
}

async fn content_remove(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    logger: GetServerActivityLogger,
    shared::Payload(data): shared::Payload<ContentFilePayload>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_CONTENT)?;
    let ctx = ctx(&state, server).await?;
    content::remove(&ctx, data.kind, &data.file).await.map_err(|e| bad(format!("{e:#}")))?;
    logger.log("server:mcmanager.content-remove", json!({ "kind": data.kind, "file": data.file })).await;
    json(json!({}))
}

#[derive(Deserialize)]
struct ChangelogQuery {
    kind: content::Kind,
    store: content::Store,
    project: String,
    #[serde(default)]
    from: Option<String>,
    #[serde(default)]
    to: Option<String>,
}

async fn content_changelog(state: GetState, permissions: GetPermissionManager, server: GetServer, Query(q): Query<ChangelogQuery>) -> ApiResponseResult {
    permissions.has_server_permission(P_CONTENT)?;
    let ctx = ctx(&state, server).await?;
    let entries = content::changelog(&ctx, q.store, q.kind, &q.project, q.from.as_deref(), q.to.as_deref())
        .await
        .map_err(|e| bad(format!("{e:#}")))?;
    json(json!({ "versions": entries }))
}

async fn modpack_status(state: GetState, permissions: GetPermissionManager, server: GetServer) -> ApiResponseResult {
    permissions.has_server_permission(P_CONTENT)?;
    let ctx = ctx(&state, server).await?;
    json(content::modpack::status(&ctx).await.map_err(|e| bad(format!("{e:#}")))?)
}

async fn modpack_remove(state: GetState, permissions: GetPermissionManager, server: GetServer, logger: GetServerActivityLogger) -> ApiResponseResult {
    permissions.has_server_permission(P_CONTENT)?;
    let ctx = ctx(&state, server).await?;
    let removed = content::modpack::remove(&ctx).await.map_err(|e| bad(format!("{e:#}")))?;
    logger.log("server:mcmanager.modpack-remove", json!({ "files": removed })).await;
    json(json!({ "removed": removed }))
}

async fn modpack_install(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    logger: GetServerActivityLogger,
    shared::Payload(data): shared::Payload<content::modpack::ModpackInstall>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_CONTENT)?;
    let ctx = ctx(&state, server).await?;
    if let Err(e) = content::modpack::start(&ctx, data.clone()).await {
        if e.downcast_ref::<content::modpack::IncompatibleVersionError>().is_some() {
            return ApiResponse::error(format!("{e:#}")).with_status(axum::http::StatusCode::PRECONDITION_FAILED).ok();
        }
        return Err(bad(format!("{e:#}")));
    }
    logger
        .log("server:mcmanager.modpack-install", json!({ "store": data.store, "project": data.project_id, "version": data.version_id, "force": data.force }))
        .await;
    json(json!({}))
}

async fn resource_pack(state: GetState, permissions: GetPermissionManager, server: GetServer) -> ApiResponseResult {
    permissions.has_server_permission(P_SETTINGS)?;
    let ctx = ctx(&state, server).await?;
    json(crate::server_pack::read(&ctx).await.map_err(|e| bad(format!("{e:#}")))?)
}

async fn resource_pack_icon(state: GetState, permissions: GetPermissionManager, server: GetServer) -> ApiResponseResult {
    permissions.has_server_permission(P_SETTINGS)?;
    let ctx = ctx(&state, server).await?;
    match crate::server_pack::icon(&ctx).await.map_err(|e| bad(format!("{e:#}")))? {
        Some(png) => ApiResponse::new(axum::body::Body::from(png)).with_header("Content-Type", "image/png").with_header("Cache-Control", "private, max-age=300").ok(),
        None => Err(ApiResponse::error("no icon").with_status(axum::http::StatusCode::NOT_FOUND)),
    }
}

async fn set_resource_pack(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    logger: GetServerActivityLogger,
    shared::Payload(data): shared::Payload<crate::server_pack::PackSettings>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_SETTINGS)?;
    let ctx = ctx(&state, server).await?;
    let running = crate::server_pack::write(&ctx, &data).await.map_err(|e| bad(format!("{e:#}")))?;
    logger.log("server:mcmanager.resource-pack", json!({ "url": data.url, "sha1": data.sha1, "required": data.required })).await;
    json(json!({ "restart": running }))
}

#[derive(Deserialize)]
struct HostPayload {
    file: String,
}

async fn host_resource_pack(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    logger: GetServerActivityLogger,
    shared::Payload(data): shared::Payload<HostPayload>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_SETTINGS)?;
    permissions.has_server_permission("files.read-content")?;
    let ctx = ctx(&state, server).await?;
    let (url, sha1) = crate::server_pack::host(&ctx, &data.file).await.map_err(|e| bad(format!("{e:#}")))?;
    logger.log("server:mcmanager.resource-pack-host", json!({ "file": data.file, "url": url, "sha1": sha1 })).await;
    json(json!({ "url": url, "sha1": sha1, "restart": crate::quick_settings::running(&ctx).await }))
}

async fn unhost_resource_pack(state: GetState, permissions: GetPermissionManager, server: GetServer, logger: GetServerActivityLogger) -> ApiResponseResult {
    permissions.has_server_permission(P_SETTINGS)?;
    let ctx = ctx(&state, server).await?;
    crate::server_pack::unhost(&ctx).await.map_err(|e| bad(format!("{e:#}")))?;
    logger.log("server:mcmanager.resource-pack-unhost", json!({})).await;
    json(json!({}))
}

/// Where the browser uploads a resource pack to host (with the panel's upload).
async fn resource_pack_upload_target(permissions: GetPermissionManager) -> ApiResponseResult {
    permissions.has_server_permission(P_SETTINGS)?;
    permissions.has_server_permission("files.create")?;
    json(json!({ "directory": crate::world_transfer::PACKS }))
}

// ---------------------------------------------------------------- config editor

fn can_read_configs(permissions: &GetPermissionManager) -> Result<(), ApiResponse> {
    permissions.has_server_permission(P_CONFIGS)?;
    permissions.has_server_permission("files.read-content")?;
    Ok(())
}

fn can_write_configs(permissions: &GetPermissionManager) -> Result<(), ApiResponse> {
    can_read_configs(permissions)?;
    permissions.has_server_permission("files.update")?;
    Ok(())
}

#[derive(Deserialize)]
struct PathQuery {
    #[serde(default)]
    path: String,
}

async fn configs_dir(state: GetState, permissions: GetPermissionManager, server: GetServer, Query(q): Query<PathQuery>) -> ApiResponseResult {
    can_read_configs(&permissions)?;
    let ctx = ctx(&state, server).await?;
    json(json!({ "entries": crate::configs::list(&ctx, &q.path).await.map_err(|e| bad(format!("{e:#}")))? }))
}

async fn configs_file(state: GetState, permissions: GetPermissionManager, server: GetServer, Query(q): Query<PathQuery>) -> ApiResponseResult {
    can_read_configs(&permissions)?;
    let ctx = ctx(&state, server).await?;
    json(crate::configs::read(&ctx, &q.path).await.map_err(|e| bad(format!("{e:#}")))?)
}

async fn configs_list(state: GetState, permissions: GetPermissionManager, server: GetServer, Query(q): Query<PathQuery>) -> ApiResponseResult {
    can_read_configs(&permissions)?;
    let ctx = ctx(&state, server).await?;
    json(crate::server_lists::read(&ctx, &q.path).await.map_err(|e| bad(format!("{e:#}")))?)
}

async fn configs_list_save(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    logger: GetServerActivityLogger,
    shared::Payload(data): shared::Payload<crate::server_lists::ListSave>,
) -> ApiResponseResult {
    can_write_configs(&permissions)?;
    let kind = crate::server_lists::kind_of(&data.path).ok_or_else(|| bad("not a player list"))?;
    let ctx = ctx(&state, server).await?;
    // ops and bans are moderation, like on the Players page
    if crate::server_lists::is_moderation(kind) {
        permissions.has_server_permission(P_MODERATE)?;
        module(&ctx, "moderation")?;
    }
    let result = match crate::server_lists::write(&ctx, &data).await {
        Ok(r) => r,
        Err(e) => {
            if let Some(partial) = e.downcast_ref::<crate::server_lists::PartialWriteError>()
                && (partial.added > 0 || partial.removed > 0)
            {
                logger
                    .log(
                        "server:mcmanager.config-save",
                        json!({ "file": data.path, "added": partial.added, "removed": partial.removed, "changed": 0, "partial": true }),
                    )
                    .await;
            }
            return Err(bad(format!("{e:#}")));
        }
    };
    logger
        .log("server:mcmanager.config-save", json!({ "file": data.path, "added": result.added, "removed": result.removed, "changed": result.changed }))
        .await;
    json(result)
}

#[derive(Deserialize)]
struct LookupQuery {
    name: String,
}

async fn configs_lookup(state: GetState, permissions: GetPermissionManager, server: GetServer, Query(q): Query<LookupQuery>) -> ApiResponseResult {
    can_read_configs(&permissions)?;
    let ctx = ctx(&state, server).await?;
    json(crate::server_lists::lookup(&ctx, &q.name).await.map_err(|e| bad(format!("{e:#}")))?)
}

#[derive(Deserialize)]
struct TextPayload {
    path: String,
    text: String,
    #[serde(default)]
    base: Option<String>,
}

async fn configs_save_text(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    logger: GetServerActivityLogger,
    shared::Payload(data): shared::Payload<TextPayload>,
) -> ApiResponseResult {
    can_write_configs(&permissions)?;
    let ctx = ctx(&state, server).await?;
    let sha = crate::configs::write_text(&ctx, &data.path, &data.text, data.base.as_deref()).await.map_err(|e| bad(format!("{e:#}")))?;
    logger.log("server:mcmanager.config-save", json!({ "file": data.path })).await;
    json(json!({ "sha256": sha }))
}

#[derive(Deserialize)]
struct ChangesPayload {
    path: String,
    changes: Vec<crate::configs::Change>,
    #[serde(default)]
    base: Option<String>,
}

async fn configs_save_changes(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    logger: GetServerActivityLogger,
    shared::Payload(data): shared::Payload<ChangesPayload>,
) -> ApiResponseResult {
    can_write_configs(&permissions)?;
    if data.changes.is_empty() || data.changes.len() > 500 {
        return Err(bad("between 1 and 500 changes"));
    }
    let ctx = ctx(&state, server).await?;
    let sha = crate::configs::write_changes(&ctx, &data.path, &data.changes, data.base.as_deref()).await.map_err(|e| bad(format!("{e:#}")))?;
    logger
        .log("server:mcmanager.config-save", json!({ "file": data.path, "keys": data.changes.iter().map(|c| c.path.join(".")).collect::<Vec<_>>() }))
        .await;
    json(json!({ "sha256": sha }))
}

async fn configs_nbt(state: GetState, permissions: GetPermissionManager, server: GetServer, Query(q): Query<PathQuery>) -> ApiResponseResult {
    can_read_configs(&permissions)?;
    let ctx = ctx(&state, server).await?;
    json(crate::configs::read_nbt(&ctx, &q.path).await.map_err(|e| bad(format!("{e:#}")))?)
}

#[derive(Deserialize)]
struct NbtPayload {
    path: String,
    root: serde_json::Value,
    #[serde(default)]
    base: Option<String>,
}

async fn configs_save_nbt(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    logger: GetServerActivityLogger,
    shared::Payload(data): shared::Payload<NbtPayload>,
) -> ApiResponseResult {
    can_write_configs(&permissions)?;
    let ctx = ctx(&state, server).await?;
    let sha = crate::configs::write_nbt(&ctx, &data.path, &data.root, data.base.as_deref()).await.map_err(|e| bad(format!("{e:#}")))?;
    logger.log("server:mcmanager.nbt-save", json!({ "file": data.path })).await;
    json(json!({ "sha256": sha }))
}

// ---------------------------------------------------------------- server versions

async fn version_types(state: GetState, permissions: GetPermissionManager, server: GetServer) -> ApiResponseResult {
    permissions.has_server_permission(P_VERSIONS)?;
    let ctx = ctx(&state, server).await?;
    json(json!({ "types": crate::versions::types(&ctx).await.map_err(|e| bad(format!("{e:#}")))? }))
}

async fn version_updates(state: GetState, permissions: GetPermissionManager, server: GetServer) -> ApiResponseResult {
    permissions.has_server_permission(P_VERSIONS)?;
    let ctx = ctx(&state, server).await?;
    json(json!({ "updates": crate::versions::last_updates(&ctx).await.map_err(|e| bad(format!("{e:#}")))? }))
}

async fn version_installed(state: GetState, permissions: GetPermissionManager, server: GetServer) -> ApiResponseResult {
    permissions.has_server_permission(P_VERSIONS)?;
    let ctx = ctx(&state, server).await?;
    json(json!({ "installed": crate::versions::installed(&ctx).await.map_err(|e| bad(format!("{e:#}")))?, "job": crate::versions::job(ctx.uuid()) }))
}

#[derive(Deserialize)]
struct VersionListQuery {
    #[serde(default)]
    page: Option<u32>,
    #[serde(default)]
    search: String,
    #[serde(default)]
    releases: bool,
}

async fn version_versions(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    Path((_, kind)): Path<(String, String)>,
    Query(q): Query<VersionListQuery>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_VERSIONS)?;
    let ctx = ctx(&state, server).await?;
    json(crate::versions::versions(&ctx, &kind, q.page.unwrap_or(1), &q.search, q.releases).await.map_err(|e| bad(format!("{e:#}")))?)
}

async fn version_builds(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    Path((_, kind, version)): Path<(String, String, String)>,
    Query(q): Query<VersionListQuery>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_VERSIONS)?;
    let ctx = ctx(&state, server).await?;
    json(crate::versions::builds(&ctx, &kind, &version, &q.search).await.map_err(|e| bad(format!("{e:#}")))?)
}

async fn version_install(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
    logger: GetServerActivityLogger,
    shared::Payload(data): shared::Payload<crate::versions::InstallRequest>,
) -> ApiResponseResult {
    permissions.has_server_permission(P_VERSIONS)?;
    permissions.has_server_permission("files.update")?;
    if data.wipe {
        permissions.has_server_permission("files.delete")?;
    }
    let allow_image = permissions.has_server_permission("startup.docker-image").is_ok();
    let allow_command = permissions.has_server_permission("startup.command").is_ok();
    let ctx = ctx(&state, server).await?;
    crate::versions::start_install(&ctx, data.clone(), allow_image, allow_command).await.map_err(|e| bad(format!("{e:#}")))?;
    logger.log("server:mcmanager.version-install", json!({ "build": data.build, "wipe": data.wipe, "accept_eula": data.accept_eula })).await;
    json(json!({}))
}

pub fn router(state: &State) -> OpenApiRouter<State> {
    OpenApiRouter::new()
        .route("/overview", get(overview))
        .route("/plugin/install", post(install_plugin))
        .route("/plugin/status", get(plugin_status))
        .route("/players", get(list_players))
        .route("/stream", get(live_stream))
        .route("/players/whitelist", post(whitelist_name))
        .route("/players/bulk", post(bulk_action))
        .route("/players/bulk/whitelist", post(bulk_whitelist))
        .route("/players/{player}", get(get_player).patch(patch_player))
        .route("/players/{player}/inventory", post(inventory))
        .route("/players/{player}/inventory/snapshots", get(list_snapshots))
        .route("/players/{player}/inventory/snapshots/{snapshot}", get(get_snapshot))
        .route("/players/{player}/inventory/snapshots/{snapshot}/restore", post(restore_snapshot))
        .route("/players/{player}/action", post(action))
        .route("/players/{player}/stats", get(stats))
        .route("/players/{player}/advancements", get(advancements))
        .route("/players/{player}/history", get(history))
        .route("/players/{player}/skin", get(skin))
        .route("/players/{player}/notes", get(list_notes).post(add_note))
        .route("/players/{player}/notes/{note}", delete(delete_note))
        .route("/map", get(map_index))
        .route("/map/tile", get(map_tile))
        .route("/assets/file", get(asset))
        .route("/assets/files", post(assets_batch))
        .route("/assets/models", post(item_models))
        .route("/assets/items", get(item_ids))
        .route("/assets/lang", get(lang))
        .route("/assets/font", get(font))
        .route("/registry/enchantments", get(enchantments))
        .route("/map/surface", get(map_surface))
        .route("/map/pregenerate", get(pregen_status).post(pregen_start))
        .route("/chat", get(chat_history).post(chat_send))
        .route("/chat/private", post(chat_private))
        .route("/worlds", get(worlds_list))
        .route("/worlds/rules", get(world_rules).patch(set_world_rules))
        .route("/worlds/datapacks", get(world_datapacks).post(world_datapack_action))
        .route("/worlds/datapacks/other", post(world_group_datapack_action))
        .route("/worlds/create", post(world_create))
        .route("/worlds/delete", post(world_delete))
        .route("/worlds/recreate", post(world_recreate))
        .route("/worlds/seed", put(world_seed))
        .route("/worlds/job", get(world_job))
        .route("/worlds/stats", get(world_stats))
        .route("/worlds/download", post(world_download))
        .route("/worlds/import", get(world_import_target).post(world_import))
        .route("/item-templates", get(item_templates))
        .route("/item-templates/{slot}", put(set_item_template))
        .route("/items/parse", post(parse_item))
        .route("/quick-settings", get(quick_settings).put(update_quick_settings))
        .route("/quick-settings/world", get(world_state).post(world_action))
        .route("/quick-settings/icon", get(server_icon).put(set_server_icon).delete(delete_server_icon))
        .route("/content", get(content_target))
        .route("/content/settings", axum::routing::put(content_settings))
        .route("/content/installed", get(content_installed))
        .route("/content/search", get(content_search))
        .route("/content/search-all", get(content_search_all))
        .route("/content/filters", get(content_filters))
        .route("/content/project", get(content_project))
        .route("/content/install", post(content_install))
        .route("/content/toggle", post(content_toggle))
        .route("/content/remove", post(content_remove))
        .route("/content/modpack", get(modpack_status).delete(modpack_remove))
        .route("/content/changelog", get(content_changelog))
        .route("/content/modpack/install", post(modpack_install))
        .route("/quick-settings/resource-pack", get(resource_pack).put(set_resource_pack))
        .route("/quick-settings/resource-pack/icon", get(resource_pack_icon))
        .route("/quick-settings/resource-pack/upload", get(resource_pack_upload_target))
        .route("/quick-settings/resource-pack/host", post(host_resource_pack).delete(unhost_resource_pack))
        .route("/configs/dir", get(configs_dir))
        .route("/configs/file", get(configs_file).put(configs_save_text).patch(configs_save_changes))
        .route("/configs/nbt", get(configs_nbt).put(configs_save_nbt))
        .route("/configs/list", get(configs_list).put(configs_list_save))
        .route("/configs/lookup", get(configs_lookup))
        .route("/versions/types", get(version_types))
        .route("/versions/installed", get(version_installed))
        .route("/versions/updates", get(version_updates))
        .route("/versions/install", post(version_install))
        .route("/versions/types/{type}", get(version_versions))
        .route("/versions/types/{type}/{version}", get(version_builds))
        .route("/features", get(features))
        .route_layer(axum::middleware::from_fn_with_state(state.clone(), crate::modules::guard))
        .with_state(state.clone())
}
