//! Texture pack routes, mounted twice: under the user's account routes for their own packs
//! (`/api/client/extensions/dev.xcrafttm.mcmanager/texture-packs`) and under the admin routes for
//! the panel defaults (`/api/admin/extensions/dev.xcrafttm.mcmanager/texture-packs`).

use crate::texture_packs::{self as tp, Owner, Preferences, UPLOAD_CHUNK_MAX};
use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, Path, Query},
    routing::{get, post, put},
};
use serde::Deserialize;
use serde_json::json;
use shared::{
    GetState, State,
    models::{
        admin_activity::GetAdminActivityLogger,
        user::{GetPermissionManager, GetUser},
    },
    response::{ApiResponse, ApiResponseResult},
};
use utoipa_axum::router::OpenApiRouter;

/// User permission (API key scopes) for managing one's own packs.
pub const P_USER: &str = "mc-manager.texture-packs";

fn bad(e: impl std::fmt::Display) -> ApiResponse {
    ApiResponse::error(e.to_string())
}

fn json(v: impl serde::Serialize) -> ApiResponseResult {
    ApiResponse::new_serialized(v).ok()
}

/// Every user manages their own packs (API keys can be scoped out of it).
fn check_user(permissions: &GetPermissionManager) -> Result<(), ApiResponse> {
    permissions.has_user_permission(P_USER)
}

#[derive(Deserialize)]
struct PackPath {
    pack: uuid::Uuid,
}

#[derive(Deserialize)]
struct UploadPath {
    upload: uuid::Uuid,
}

#[derive(Deserialize)]
struct StartPayload {
    name: String,
    size: u64,
}

#[derive(Deserialize)]
struct ChunkQuery {
    offset: u64,
}

#[derive(Deserialize)]
struct UpdatePayload {
    name: Option<String>,
    enabled: Option<bool>,
}

#[derive(Deserialize)]
struct OrderPayload {
    packs: Vec<uuid::Uuid>,
}

#[derive(Deserialize)]
struct PreferencesPayload {
    use_defaults: bool,
    #[serde(default)]
    disabled_defaults: Vec<uuid::Uuid>,
}

fn limits(settings: &crate::settings::ExtensionSettingsData) -> serde_json::Value {
    json!({
        "uploads_allowed": settings.texture_packs,
        "max_packs": settings.max_user_texture_packs,
        "max_mb": settings.max_texture_pack_mb,
        "chunk_size": UPLOAD_CHUNK_MAX,
    })
}

fn clean_update(data: &UpdatePayload) -> Result<Option<String>, ApiResponse> {
    match data.name.as_deref().map(str::trim) {
        Some(n) if n.is_empty() || n.chars().count() > 100 => Err(ApiResponse::error("name: between 1 and 100 characters")),
        n => Ok(n.map(str::to_string)),
    }
}

fn png(bytes: Vec<u8>) -> ApiResponseResult {
    ApiResponse::new(axum::body::Body::from(bytes))
        .with_header("Content-Type", "image/png")
        .with_header("Cache-Control", "private, max-age=86400")
        .with_header("X-Content-Type-Options", "nosniff")
        .ok()
}

fn not_found() -> ApiResponseResult {
    ApiResponse::error("not found").with_status(axum::http::StatusCode::NOT_FOUND).ok()
}

// ---------------------------------------------------------------------------------------------
// a user's own packs (server routes)

async fn user_list(state: GetState, permissions: GetPermissionManager, user: GetUser) -> ApiResponseResult {
    check_user(&permissions)?;
    let settings = crate::settings::get(&state).await;
    let owner = Owner::User(user.uuid);
    let (packs, defaults, prefs, layers) = tokio::try_join!(
        tp::list(&state, owner),
        tp::list(&state, Owner::Defaults),
        tp::preferences(&state, user.uuid),
        tp::layers(&state, &settings, user.uuid),
    )
    .map_err(bad)?;
    json(json!({
        "packs": packs,
        "defaults": defaults,
        "preferences": prefs,
        "version": layers.version,
        "limits": limits(&settings),
    }))
}

async fn user_preferences(
    state: GetState,
    permissions: GetPermissionManager,
    user: GetUser,
    shared::Payload(data): shared::Payload<PreferencesPayload>,
) -> ApiResponseResult {
    check_user(&permissions)?;
    if data.disabled_defaults.len() > 1000 {
        return ApiResponse::error("too many packs").ok();
    }
    let prefs = Preferences { use_defaults: data.use_defaults, disabled_defaults: data.disabled_defaults };
    tp::set_preferences(&state, user.uuid, &prefs).await.map_err(bad)?;
    json(json!({ "preferences": prefs }))
}

async fn user_start(
    state: GetState,
    permissions: GetPermissionManager,
    user: GetUser,
    shared::Payload(data): shared::Payload<StartPayload>,
) -> ApiResponseResult {
    check_user(&permissions)?;
    let settings = crate::settings::get(&state).await;
    let id = tp::start_upload(&state, &settings, user.uuid, Owner::User(user.uuid), &data.name, data.size).await.map_err(bad)?;
    json(json!({ "id": id, "chunk_size": UPLOAD_CHUNK_MAX }))
}

async fn user_chunk(
    permissions: GetPermissionManager,
    user: GetUser,
    Path(p): Path<UploadPath>,
    Query(q): Query<ChunkQuery>,
    body: Bytes,
) -> ApiResponseResult {
    check_user(&permissions)?;
    let received = tp::append(user.uuid, p.upload, q.offset, &body).await.map_err(bad)?;
    json(json!({ "received": received }))
}

async fn user_cancel(permissions: GetPermissionManager, user: GetUser, Path(p): Path<UploadPath>) -> ApiResponseResult {
    check_user(&permissions)?;
    tp::cancel(user.uuid, p.upload);
    json(json!({}))
}

async fn user_finish(state: GetState, permissions: GetPermissionManager, user: GetUser, Path(p): Path<UploadPath>) -> ApiResponseResult {
    check_user(&permissions)?;
    let settings = crate::settings::get(&state).await;
    let pack = tp::finish(&state, &settings, user.uuid, p.upload).await.map_err(bad)?;
    json(json!({ "pack": pack }))
}

async fn user_update(
    state: GetState,
    permissions: GetPermissionManager,
    user: GetUser,
    Path(p): Path<PackPath>,
    shared::Payload(data): shared::Payload<UpdatePayload>,
) -> ApiResponseResult {
    check_user(&permissions)?;
    let name = clean_update(&data)?;
    let pack = tp::update(&state, Owner::User(user.uuid), p.pack, name.as_deref(), data.enabled).await.map_err(bad)?;
    json(json!({ "pack": pack }))
}

async fn user_order(
    state: GetState,
    permissions: GetPermissionManager,
    user: GetUser,
    shared::Payload(data): shared::Payload<OrderPayload>,
) -> ApiResponseResult {
    check_user(&permissions)?;
    if data.packs.len() > 100 {
        return ApiResponse::error("too many packs").ok();
    }
    tp::reorder(&state, Owner::User(user.uuid), &data.packs).await.map_err(bad)?;
    json(json!({}))
}

async fn user_delete(state: GetState, permissions: GetPermissionManager, user: GetUser, Path(p): Path<PackPath>) -> ApiResponseResult {
    check_user(&permissions)?;
    let settings = crate::settings::get(&state).await;
    tp::delete(&state, &settings, Owner::User(user.uuid), p.pack).await.map_err(bad)?;
    json(json!({}))
}

async fn user_icon(state: GetState, permissions: GetPermissionManager, user: GetUser, Path(p): Path<PackPath>) -> ApiResponseResult {
    check_user(&permissions)?;
    let settings = crate::settings::get(&state).await;
    match tp::icon(&state, &settings, p.pack, &[Owner::User(user.uuid), Owner::Defaults]).await.map_err(bad)? {
        Some(b) => png(b),
        None => not_found(),
    }
}

#[derive(Deserialize)]
struct PreviewQuery {
    path: String,
}

/// An asset with the user's packs on the newest known vanilla version (for the account page,
/// which has no server to take the version from).
async fn user_preview(state: GetState, permissions: GetPermissionManager, user: GetUser, Query(q): Query<PreviewQuery>) -> ApiResponseResult {
    check_user(&permissions)?;
    if !crate::mc::assets::is_servable(&q.path) {
        return ApiResponse::error("asset not allowed").ok();
    }
    let settings = crate::settings::get(&state).await;
    if !settings.game_assets {
        return ApiResponse::error("game assets are disabled by the administrator").ok();
    }
    let manager = crate::mc::assets::AssetManager::global(&settings.cache_dir(), &state.client, &state.env);
    let version = manager.preview_version().await.map_err(bad)?;
    let layers = tp::layers(&state, &settings, user.uuid).await.map_err(bad)?;
    let sources = tp::sources(&state, &settings, &layers).await;
    let stack = manager.stack(&version, None, 0, sources, Vec::new()).await.map_err(bad)?;
    let path = q.path.clone();
    match tokio::task::spawn_blocking(move || stack.read(&path)).await.map_err(bad)? {
        Some(b) => ApiResponse::new(axum::body::Body::from(b))
            .with_header("Content-Type", crate::mc::assets::content_type(&q.path))
            .with_header("Cache-Control", "private, max-age=86400")
            .with_header("X-Content-Type-Options", "nosniff")
            .ok(),
        None => not_found(),
    }
}

pub fn user_router(state: &State) -> OpenApiRouter<State> {
    OpenApiRouter::new()
        .route("/", get(user_list))
        .route("/preview", get(user_preview))
        .route("/preferences", put(user_preferences))
        .route("/order", post(user_order))
        .route("/uploads", post(user_start))
        .route(
            "/uploads/{upload}",
            put(user_chunk).layer(DefaultBodyLimit::max(UPLOAD_CHUNK_MAX + 1024)).delete(user_cancel),
        )
        .route("/uploads/{upload}/finish", post(user_finish))
        .route("/{pack}", axum::routing::patch(user_update).delete(user_delete))
        .route("/{pack}/icon", get(user_icon))
        .with_state(state.clone())
}

// ---------------------------------------------------------------------------------------------
// panel defaults (admin routes)

const A_READ: &str = "extensions.read";
const A_MANAGE: &str = "extensions.manage";

async fn admin_log(logger: &GetAdminActivityLogger, action: &str, extra: serde_json::Value) {
    logger
        .log(
            "settings:extensions:update",
            json!({ "extension": crate::PACKAGE, "action": format!("texture-pack-{action}"), "details": extra }),
        )
        .await;
}

async fn admin_list(state: GetState, permissions: GetPermissionManager) -> ApiResponseResult {
    permissions.has_admin_permission(A_READ)?;
    let settings = crate::settings::get(&state).await;
    let packs = tp::list(&state, Owner::Defaults).await.map_err(bad)?;
    json(json!({ "packs": packs, "limits": limits(&settings) }))
}

async fn admin_start(
    state: GetState,
    permissions: GetPermissionManager,
    user: GetUser,
    shared::Payload(data): shared::Payload<StartPayload>,
) -> ApiResponseResult {
    permissions.has_admin_permission(A_MANAGE)?;
    let settings = crate::settings::get(&state).await;
    let id = tp::start_upload(&state, &settings, user.uuid, Owner::Defaults, &data.name, data.size).await.map_err(bad)?;
    json(json!({ "id": id, "chunk_size": UPLOAD_CHUNK_MAX }))
}

async fn admin_chunk(
    permissions: GetPermissionManager,
    user: GetUser,
    Path(p): Path<UploadPath>,
    Query(q): Query<ChunkQuery>,
    body: Bytes,
) -> ApiResponseResult {
    permissions.has_admin_permission(A_MANAGE)?;
    let received = tp::append(user.uuid, p.upload, q.offset, &body).await.map_err(bad)?;
    json(json!({ "received": received }))
}

async fn admin_cancel(permissions: GetPermissionManager, user: GetUser, Path(p): Path<UploadPath>) -> ApiResponseResult {
    permissions.has_admin_permission(A_MANAGE)?;
    tp::cancel(user.uuid, p.upload);
    json(json!({}))
}

async fn admin_finish(
    state: GetState,
    permissions: GetPermissionManager,
    user: GetUser,
    logger: GetAdminActivityLogger,
    Path(p): Path<UploadPath>,
) -> ApiResponseResult {
    permissions.has_admin_permission(A_MANAGE)?;
    let settings = crate::settings::get(&state).await;
    let pack = tp::finish(&state, &settings, user.uuid, p.upload).await.map_err(bad)?;
    admin_log(&logger, "add", json!({ "pack": pack.uuid, "name": pack.name })).await;
    json(json!({ "pack": pack }))
}

async fn admin_update(
    state: GetState,
    permissions: GetPermissionManager,
    logger: GetAdminActivityLogger,
    Path(p): Path<PackPath>,
    shared::Payload(data): shared::Payload<UpdatePayload>,
) -> ApiResponseResult {
    permissions.has_admin_permission(A_MANAGE)?;
    let name = clean_update(&data)?;
    let pack = tp::update(&state, Owner::Defaults, p.pack, name.as_deref(), data.enabled).await.map_err(bad)?;
    admin_log(&logger, "update", json!({ "pack": pack.uuid, "enabled": pack.enabled })).await;
    json(json!({ "pack": pack }))
}

async fn admin_order(
    state: GetState,
    permissions: GetPermissionManager,
    logger: GetAdminActivityLogger,
    shared::Payload(data): shared::Payload<OrderPayload>,
) -> ApiResponseResult {
    permissions.has_admin_permission(A_MANAGE)?;
    if data.packs.len() > 100 {
        return ApiResponse::error("too many packs").ok();
    }
    tp::reorder(&state, Owner::Defaults, &data.packs).await.map_err(bad)?;
    admin_log(&logger, "order", json!({ "packs": data.packs })).await;
    json(json!({}))
}

async fn admin_delete(
    state: GetState,
    permissions: GetPermissionManager,
    logger: GetAdminActivityLogger,
    Path(p): Path<PackPath>,
) -> ApiResponseResult {
    permissions.has_admin_permission(A_MANAGE)?;
    let settings = crate::settings::get(&state).await;
    tp::delete(&state, &settings, Owner::Defaults, p.pack).await.map_err(bad)?;
    admin_log(&logger, "delete", json!({ "pack": p.pack })).await;
    json(json!({}))
}

async fn admin_icon(state: GetState, permissions: GetPermissionManager, Path(p): Path<PackPath>) -> ApiResponseResult {
    permissions.has_admin_permission(A_READ)?;
    let settings = crate::settings::get(&state).await;
    match tp::icon(&state, &settings, p.pack, &[Owner::Defaults]).await.map_err(bad)? {
        Some(b) => png(b),
        None => not_found(),
    }
}

pub fn admin_router(state: &State) -> OpenApiRouter<State> {
    OpenApiRouter::new()
        .route("/", get(admin_list))
        .route("/order", post(admin_order))
        .route("/uploads", post(admin_start))
        .route(
            "/uploads/{upload}",
            put(admin_chunk).layer(DefaultBodyLimit::max(UPLOAD_CHUNK_MAX + 1024)).delete(admin_cancel),
        )
        .route("/uploads/{upload}/finish", post(admin_finish))
        .route("/{pack}", axum::routing::patch(admin_update).delete(admin_delete))
        .route("/{pack}/icon", get(admin_icon))
        .with_state(state.clone())
}
