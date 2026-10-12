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
mod ctx;
mod detect;
pub mod mc;
mod media;
pub mod nbt;
mod notes;
mod ping;
mod players;
mod plugin_jar;
mod routes;
mod settings;
mod wings;

pub const PACKAGE: &str = "dev.xcrafttm.mcmanager";

#[derive(Default)]
pub struct ExtensionStruct;

#[async_trait::async_trait]
impl Extension for ExtensionStruct {
    async fn initialize_router(&mut self, state: State, builder: ExtensionRouteBuilder) -> ExtensionRouteBuilder {
        let client = routes::client::router(&state);
        let admin = routes::admin::router(&state);
        builder
            .add_client_server_api_router(|r| r.nest("/extensions/dev.xcrafttm.mcmanager", client))
            .add_admin_api_router(|r| r.nest("/extensions/dev.xcrafttm.mcmanager", admin))
    }

    async fn initialize_permissions(&mut self, _state: State, builder: ExtensionPermissionsBuilder) -> ExtensionPermissionsBuilder {
        builder.add_server_permission_group(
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
                ]),
            },
        )
    }

    async fn initialize_background_tasks(&mut self, _state: State, builder: BackgroundTaskBuilder) -> BackgroundTaskBuilder {
        builder
            .add_task("dev-xcrafttm-mcmanager-bridge-reaper", |_state| async move {
                tokio::time::sleep(std::time::Duration::from_secs(30)).await;
                bridge::reap_idle();
                Ok(())
            })
            .await;
        builder
    }

    async fn settings_deserializer(&self, _state: State) -> shared::extensions::settings::ExtensionSettingsDeserializer {
        Arc::new(settings::ExtensionSettingsDataDeserializer)
    }
}
