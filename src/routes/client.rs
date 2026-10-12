//! `/api/client/servers/{server}/extensions/dev.xcrafttm.mcmanager/...`

use crate::{
    ctx::Ctx,
    mc::{item, models, player::{InventoryOp, PlayerPatch}},
    chat, media, notes, players,
    players::PlayerAction,
    plugin_jar, quick_settings,
};
use utoipa_axum::router::OpenApiRouter;
use axum::{
    extract::{Path, Query},
    routing::{delete, get, post},
};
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

#[derive(Deserialize)]
struct RefreshQuery {
    #[serde(default)]
    refresh: bool,
}

async fn overview(state: GetState, permissions: GetPermissionManager, server: GetServer, Query(q): Query<RefreshQuery>) -> ApiResponseResult {
    let any = [P_READ, P_MAP, P_PLUGIN, P_SETTINGS, P_CHAT].iter().any(|p| permissions.has_server_permission(p).is_ok());
    if !any {
        permissions.has_server_permission(P_READ)?;
    }
    let ctx = ctx(&state, server).await?;
    if q.refresh {
        crate::bridge::forget(ctx.uuid());
    }
    let info = ctx.info(q.refresh).await.map_err(bad)?;
    json(json!({
        "info": info,
        "plugin_bundled_version": plugin_jar::VERSION,
        "plugin_bundled_sha256": plugin_jar::sha256(),
    }))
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
    if permissions.has_server_permission(P_MODERATE).is_err()
        && let Some(live) = detail.live.as_mut()
        && let Some(o) = live.as_object_mut()
    {
        o.remove("ip");
    }
    json(detail)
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
}

async fn inventory(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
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
    let result = players::inventory(&ctx, uuid, q.name.as_deref(), &data.ops).await.map_err(bad)?;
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

async fn action(
    state: GetState,
    permissions: GetPermissionManager,
    server: GetServer,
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
    let result = players::action(&ctx, uuid, q.name.as_deref(), &action).await.map_err(bad)?;
    logger
        .log("server:mcmanager.player-action", json!({ "player": uuid, "name": q.name, "channel": result.channel, "action": action }))
        .await;
    json(json!({ "channel": result.channel }))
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
}

async fn map_tile(state: GetState, permissions: GetPermissionManager, server: GetServer, Query(q): Query<TileQuery>) -> ApiResponseResult {
    permissions.has_server_permission(P_MAP)?;
    let ctx = ctx(&state, server).await?;
    match media::map_tile(&ctx, &q.dimension, q.x, q.z).await {
        Ok(Some(bytes)) => png(bytes, 30),
        Ok(None) => ApiResponse::error("region not found").with_status(axum::http::StatusCode::NOT_FOUND).ok(),
        Err(e) => Err(bad(format!("{e:#}"))),
    }
}

#[derive(Deserialize)]
struct AssetQuery {
    path: String,
}

async fn asset(state: GetState, permissions: GetPermissionManager, server: GetServer, user: GetUser, Query(q): Query<AssetQuery>) -> ApiResponseResult {
    if [P_READ, P_MAP].iter().all(|p| permissions.has_server_permission(p).is_err()) {
        permissions.has_server_permission(P_READ)?;
    }
    if !crate::mc::assets::is_servable(&q.path) {
        return ApiResponse::error("asset not allowed").ok();
    }
    let ctx = ctx(&state, server).await?;
    let stack = ctx.assets_for(user.uuid).await.map_err(|e| bad(format!("{e:#}")))?;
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
struct ModelRequest {
    id: String,
    trim: Option<String>,
    #[serde(default)]
    components: Vec<String>,
}

#[derive(Deserialize)]
struct ModelsPayload {
    items: Vec<ModelRequest>,
}

async fn item_models(state: GetState, permissions: GetPermissionManager, server: GetServer, user: GetUser, shared::Payload(data): shared::Payload<ModelsPayload>) -> ApiResponseResult {
    if data.items.len() > 512 {
        return ApiResponse::error("at most 512 items per request").ok();
    }
    permissions.has_server_permission(P_READ)?;
    let ctx = ctx(&state, server).await?;
    let stack = ctx.assets_for(user.uuid).await.map_err(|e| bad(format!("{e:#}")))?;
    let models = tokio::task::spawn_blocking(move || {
        data.items
            .iter()
            .filter(|r| r.id.len() <= 128)
            .map(|r| {
                let key = match &r.trim {
                    Some(t) => format!("{}|{t}", r.id),
                    None => r.id.clone(),
                };
                let ctx = models::Context { trim_material: r.trim.clone(), components: r.components.clone() };
                (key, models::resolve(&stack, &r.id, &ctx))
            })
            .collect::<indexmap::IndexMap<_, _>>()
    })
    .await
    .map_err(bad)?;
    json(json!({ "models": models }))
}

async fn item_ids(state: GetState, permissions: GetPermissionManager, server: GetServer, user: GetUser) -> ApiResponseResult {
    permissions.has_server_permission(P_READ)?;
    let ctx = ctx(&state, server).await?;
    let stack = ctx.assets_for(user.uuid).await.map_err(|e| bad(format!("{e:#}")))?;
    let ids = tokio::task::spawn_blocking(move || models::item_ids(&stack)).await.map_err(bad)?;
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

pub fn router(state: &State) -> OpenApiRouter<State> {
    OpenApiRouter::new()
        .route("/overview", get(overview))
        .route("/plugin/install", post(install_plugin))
        .route("/players", get(list_players))
        .route("/players/{player}", get(get_player).patch(patch_player))
        .route("/players/{player}/inventory", post(inventory))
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
        .route("/assets/models", post(item_models))
        .route("/assets/items", get(item_ids))
        .route("/map/surface", get(map_surface))
        .route("/map/pregenerate", get(pregen_status).post(pregen_start))
        .route("/chat", get(chat_history).post(chat_send))
        .route("/quick-settings", get(quick_settings).put(update_quick_settings))
        .with_state(state.clone())
}
