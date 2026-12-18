//! Minecraft Server Manager for Calagopus.
//!
//! Server-side half of the extension: reads and edits Minecraft data through Wings, talks to the
//! optional helper plugin over a socket tunnel and serves game assets and map tiles to the browser.

use indexmap::IndexMap;
use shared::{
    State,
    extensions::{Extension, ExtensionPermissionsBuilder, ExtensionRouteBuilder, background_tasks::BackgroundTaskBuilder},
    permissions::PermissionGroup,
};
use std::sync::Arc;

mod bridge;
mod bungee_settings;
mod chat;
mod configs;
pub mod content;
mod ctx;
mod detect;
mod jobs;
mod last_live;
pub mod mc;
mod media;
mod modules;
pub mod nbt;
mod notes;
mod online;
mod ping;
mod players;
mod plugin_jar;
mod proxy_settings;
mod pumpkin;
mod quick_settings;
mod routes;
mod server_lists;
mod server_pack;
mod settings;
mod snapshots;
mod stream;
mod templates;
mod texture_packs;
mod versions;
mod wings;
mod worlds;
mod world_ops;
mod world_settings;
mod world_transfer;

pub const PACKAGE: &str = "dev.xcrafttm.mcmanager";

#[derive(Default)]
pub struct ExtensionStruct;

#[async_trait::async_trait]
impl Extension for ExtensionStruct {
    async fn initialize_router(&mut self, state: State, builder: ExtensionRouteBuilder) -> ExtensionRouteBuilder {
        let client = routes::client::router(&state);
        let admin = routes::admin::router(&state);
        let packs = routes::texture_packs::user_router(&state);
        builder
            .add_client_api_router(|r| r.nest("/extensions/dev.xcrafttm.mcmanager/texture-packs", packs))
            .add_client_server_api_router(|r| r.nest("/extensions/dev.xcrafttm.mcmanager", client))
            .add_admin_api_router(|r| r.nest("/extensions/dev.xcrafttm.mcmanager", admin))
    }

    async fn initialize_permissions(&mut self, _state: State, builder: ExtensionPermissionsBuilder) -> ExtensionPermissionsBuilder {
        builder
            .add_user_permission_group(
                "mc-manager",
                PermissionGroup {
                    description: "Permissions for the Minecraft server manager.",
                    permissions: IndexMap::from([(
                        "texture-packs",
                        "Allows managing one's own texture packs for the Minecraft server manager.",
                    )]),
                },
            )
            .add_server_permission_group(
            "mc-manager",
            PermissionGroup {
                description: "Permissions for the Minecraft server manager.",
                permissions: IndexMap::from([
                    ("players-read", "Allows viewing players, their inventories, statistics and positions."),
                    ("players-edit", "Allows changing player state such as game mode, health, hunger, experience, effects and position."),
                    ("players-inventory", "Allows adding, moving, editing and removing items in player inventories and ender chests."),
                    ("players-moderate", "Allows kicking, banning, muting, opping and whitelisting players, and viewing their IP addresses."),
                    ("players-notes", "Allows reading and writing staff notes on players."),
                    ("map", "Allows viewing the world map and player positions on it."),
                    ("plugin", "Allows installing the helper plugin into the server."),
                    ("chat", "Allows reading the in-game chat and sending messages under one's own name."),
                    ("settings", "Allows changing common server settings (server.properties, game rules, world spawn and border, server icon, the server resource pack)."),
                    ("worlds", "Allows viewing, creating, importing, downloading, deleting and recreating worlds."),
                    ("versions", "Allows browsing and installing server software versions."),
                    ("content", "Allows browsing, installing, updating, disabling and removing plugins, mods, datapacks, modpacks and worlds from the stores, and setting the server's content settings (CurseForge API key, version override)."),
                    ("configs", "Allows using the config editor (server, plugin and mod configs, NBT files). Reading also needs the panel's permission to read file contents, saving the one to update files."),
                ]),
            },
        )
    }

    async fn initialize_background_tasks(&mut self, _state: State, builder: BackgroundTaskBuilder) -> BackgroundTaskBuilder {
        builder
            .add_task("dev-xcrafttm-mcmanager-bridge-reaper", |state| async move {
                tokio::time::sleep(std::time::Duration::from_secs(30)).await;
                bridge::reap_idle();
                ctx::reap_caches();
                players::reap_caches();
                texture_packs::expire_uploads();
                // stored pack files of deleted users (their packs go with them) every few hours
                static LAST_GC: parking_lot::Mutex<Option<std::time::Instant>> = parking_lot::Mutex::new(None);
                let due = LAST_GC.lock().is_none_or(|t| t.elapsed() > std::time::Duration::from_secs(6 * 3600));
                if due {
                    *LAST_GC.lock() = Some(std::time::Instant::now());
                    let settings = settings::get(&state).await;
                    // user packs left over from before an admin switched them off
                    if !settings.texture_packs
                        && let Err(e) = texture_packs::purge_user_packs(&state, &settings).await
                    {
                        tracing::warn!("removing user texture packs failed: {e:#}");
                    }
                    if let Err(e) = texture_packs::collect_garbage(&state, &settings, None).await {
                        tracing::warn!("texture pack cleanup failed: {e:#}");
                    }
                    if let Err(e) = last_live::prune(&state, 30, 180).await {
                        tracing::warn!("player live cleanup failed: {e:#}");
                    }
                    let cache_dir = settings.cache_dir();
                    let _ = tokio::task::spawn_blocking(move || prune_disk_caches(&cache_dir)).await;
                }
                Ok(())
            })
            .await;
        builder
    }

    async fn settings_deserializer(&self, _state: State) -> shared::extensions::settings::ExtensionSettingsDeserializer {
        Arc::new(settings::ExtensionSettingsDataDeserializer)
    }
}

/// Removes stale cached files on panel disk so `mod-assets`, downloaded server packs and leftover
/// upload parts do not grow without bound.
fn prune_disk_caches(cache_dir: &std::path::Path) {
    let now = std::time::SystemTime::now();
    let prune_dir = |sub: &str, max_age: std::time::Duration| {
        let dir = cache_dir.join(sub);
        let Ok(entries) = std::fs::read_dir(&dir) else { return };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            if !meta.is_file() {
                continue;
            }
            let age = meta.modified().ok().and_then(|t| now.duration_since(t).ok()).unwrap_or_default();
            if age > max_age {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    };
    prune_dir("mod-assets", std::time::Duration::from_secs(30 * 86400));
    prune_dir("packs", std::time::Duration::from_secs(30 * 86400));
    prune_dir("uploads", std::time::Duration::from_secs(2 * 3600));
}
