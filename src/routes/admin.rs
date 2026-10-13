//! `/api/admin/extensions/dev.xcrafttm.mcmanager/...`

use crate::settings::ExtensionSettingsData;
use axum::routing::get;
use utoipa_axum::router::OpenApiRouter;
use serde_json::json;
use shared::{
    GetState, State,
    models::{admin_activity::GetAdminActivityLogger, user::GetPermissionManager},
    response::{ApiResponse, ApiResponseResult},
};

async fn get_settings(state: GetState, permissions: GetPermissionManager) -> ApiResponseResult {
    permissions.has_admin_permission("extensions.read")?;
    let settings = crate::settings::get(&state).await;
    let cache = settings.cache_dir();
    let cache_size = tokio::task::spawn_blocking(move || dir_size(&cache)).await.unwrap_or(0);
    ApiResponse::new_serialized(json!({ "settings": settings, "cache_size": cache_size })).ok()
}

async fn put_settings(
    state: GetState,
    permissions: GetPermissionManager,
    logger: GetAdminActivityLogger,
    shared::Payload(data): shared::Payload<ExtensionSettingsData>,
) -> ApiResponseResult {
    let errors = data.validate();
    if !errors.is_empty() {
        return ApiResponse::errors(errors).ok();
    }
    permissions.has_admin_permission("extensions.manage")?;
    let mut settings = state.settings.get_mut().await?;
    let ext: &mut ExtensionSettingsData = settings.find_mut_extension_settings()?;
    let packs_turned_off = ext.texture_packs && !data.texture_packs;
    *ext = data.clone();
    settings.save().await?;
    // switching user packs on/off changes what everyone sees
    crate::texture_packs::invalidate(None);
    // turning user packs off removes them all; the panel defaults stay
    let mut removed = 0;
    if packs_turned_off {
        removed = crate::texture_packs::purge_user_packs(&state, &data).await.map_err(|e| ApiResponse::error(format!("{e:#}")))?;
    }
    logger
        .log("settings:extensions:update", json!({ "extension": "dev.xcrafttm.mcmanager", "removed_user_texture_packs": removed }))
        .await;
    ApiResponse::new_serialized(json!({ "settings": data, "removed_user_texture_packs": removed })).ok()
}

async fn clear_cache(state: GetState, permissions: GetPermissionManager, logger: GetAdminActivityLogger) -> ApiResponseResult {
    permissions.has_admin_permission("extensions.manage")?;
    let dir = crate::settings::get(&state).await.cache_dir();
    for sub in ["maps", "skins", "packs"] {
        let _ = tokio::fs::remove_dir_all(dir.join(sub)).await;
    }
    logger
        .log("settings:extensions:update", json!({ "extension": "dev.xcrafttm.mcmanager", "action": "clear-cache" }))
        .await;
    ApiResponse::new_serialized(json!({})).ok()
}

fn dir_size(path: &std::path::Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![path.to_path_buf()];
    while let Some(p) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&p) else { continue };
        for e in rd.flatten() {
            match e.metadata() {
                Ok(m) if m.is_dir() => stack.push(e.path()),
                Ok(m) => total += m.len(),
                Err(_) => {}
            }
        }
    }
    total
}

pub fn router(state: &State) -> OpenApiRouter<State> {
    OpenApiRouter::new()
        .route("/settings", get(get_settings).put(put_settings))
        .route("/cache", axum::routing::delete(clear_cache))
        .nest("/texture-packs", super::texture_packs::admin_router(state))
        .with_state(state.clone())
}
