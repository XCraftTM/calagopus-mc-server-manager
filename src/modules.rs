//! Which servers the extension serves (by egg) and which of its modules an admin switched off.
//! The client router checks both before any handler runs; the frontend asks `/features` to hide
//! sidebar entries and tabs.

use crate::settings::{EggMode, ExtensionSettingsData};
use axum::{
    extract::{Request, State as AxumState},
    middleware::Next,
    response::{IntoResponse, Response},
};
use serde::Serialize;
use shared::{State, models::server::Server, response::ApiResponse};

/// Modules an admin can switch off, in display order. `map` is the older `maps` setting.
pub const MODULES: &[&str] = &[
    "players",
    "inventory",
    "moderation",
    "notes",
    "bulk",
    "chat",
    "map",
    "worlds",
    "content",
    "quick_settings",
    "versions",
    "configs",
];

pub fn enabled(settings: &ExtensionSettingsData, module: &str) -> bool {
    match module {
        "map" => settings.maps,
        // sub-features of Players stay off when Players itself is off
        "inventory" | "notes" | "bulk" => {
            !settings.disabled_modules.iter().any(|m| m == "players")
                && !settings.disabled_modules.iter().any(|m| m == module)
        }
        _ => !settings.disabled_modules.iter().any(|m| m == module),
    }
}

/// Egg names that point at Minecraft: Java Edition server software.
const JAVA_NAMES: &[&str] = &[
    "minecraft", "paper", "spigot", "bukkit", "purpur", "folia", "velocity", "bungee", "waterfall", "fabric", "forge", "neoforge",
    "quilt", "sponge", "pufferfish", "mohist", "arclight", "leaf", "vanilla", "magma", "catserver", "canvas", "pumpkin",
];
/// Other games and Bedrock servers whose names also say "minecraft".
const NOT_JAVA: &[&str] = &["bedrock", "pocketmine", "nukkit", "geyser", "mcpe", "pmmp"];

/// The egg-based guess: features the panel's Minecraft eggs carry, a Minecraft-ish name, a Java
/// start command running a jar, or a Pumpkin server binary.
pub fn looks_like_java_edition(name: &str, features: &[impl AsRef<str>], startup: &str, image: &str) -> bool {
    let lower = name.to_lowercase();
    if NOT_JAVA.iter().any(|n| lower.contains(n)) {
        return false;
    }
    if features.iter().any(|f| matches!(f.as_ref().to_lowercase().as_str(), "eula" | "java_version" | "minecraft" | "mc_version")) {
        return true;
    }
    if JAVA_NAMES.iter().any(|n| lower.contains(n)) {
        return true;
    }
    let cmd = startup.to_lowercase();
    if cmd.contains("pumpkin") {
        return true;
    }
    startup.contains(".jar") && format!("{startup} {image}").to_lowercase().contains("java")
}

/// Whether the extension shows up on this server at all.
pub fn served(settings: &ExtensionSettingsData, server: &Server) -> bool {
    let listed = settings.eggs.contains(&server.egg.uuid);
    let assigned_for_version = settings.version_type_eggs.iter().any(|t| t.egg == server.egg.uuid);
    match settings.egg_mode {
        EggMode::Allow => listed,
        EggMode::Auto | EggMode::Deny => {
            !(settings.egg_mode == EggMode::Deny && listed)
                && (assigned_for_version || looks_like_java_edition(&server.egg.name, &server.egg.features, &server.startup, &server.image))
        }
    }
}

/// The module a client route belongs to (`rel` is the path below the extension's prefix).
/// Moderation actions are checked in their handlers, since they share routes with other actions.
pub fn module_for_path(rel: &str) -> Option<&'static str> {
    let rel = rel.trim_start_matches('/');
    let first = rel.split('/').next().unwrap_or("");
    Some(match first {
        "players" => {
            let parts: Vec<&str> = rel.split('/').collect();
            match parts.get(2).copied() {
                Some("inventory") => "inventory",
                Some("notes") => "notes",
                _ if parts.get(1) == Some(&"bulk") => "bulk",
                _ => "players",
            }
        }
        "item-templates" | "items" => "inventory",
        "registry" => "players",
        "assets" => {
            let second = rel.split('/').nth(1).unwrap_or("");
            match second {
                "models" | "items" => "players",
                // shared by Players and Map (checked separately in guard)
                _ => return None,
            }
        }
        "chat" => "chat",
        "map" => "map",
        "worlds" => "worlds",
        "content" => "content",
        "quick-settings" => "quick_settings",
        "versions" => "versions",
        "configs" => "configs",
        _ => return None,
    })
}

#[derive(Serialize)]
pub struct Features {
    pub served: bool,
    pub modules: indexmap::IndexMap<&'static str, bool>,
}

pub fn features(settings: &ExtensionSettingsData, server: &Server) -> Features {
    Features { served: served(settings, server), modules: MODULES.iter().map(|m| (*m, enabled(settings, m))).collect() }
}

/// Route layer of the client router: refuses servers the extension doesn't serve and modules that
/// are switched off. `/features` always answers, so the frontend can find out.
pub async fn guard(AxumState(state): AxumState<State>, req: Request, next: Next) -> Response {
    let path = req.uri().path();
    let rel = path.split_once(crate::PACKAGE).map(|(_, r)| r).unwrap_or(path).to_string();
    if rel.trim_start_matches('/') == "features" {
        return next.run(req).await;
    }
    let Some(server) = req.extensions().get::<Server>() else {
        return next.run(req).await;
    };
    let settings = match crate::settings::get_checked(&state).await {
        Ok(s) => s,
        Err(_) => {
            return ApiResponse::error("extension settings are temporarily unavailable")
                .with_status(axum::http::StatusCode::SERVICE_UNAVAILABLE)
                .into_response();
        }
    };
    if !served(&settings, server) {
        return ApiResponse::error("the Minecraft manager is not enabled for this server")
            .with_status(axum::http::StatusCode::NOT_FOUND)
            .into_response();
    }
    if let Some(module) = module_for_path(&rel)
        && !enabled(&settings, module)
    {
        return ApiResponse::error(format!("the {module} module is switched off"))
            .with_status(axum::http::StatusCode::FORBIDDEN)
            .into_response();
    }
    if rel.trim_start_matches('/').starts_with("assets/")
        && !enabled(&settings, "players")
        && !enabled(&settings, "map")
    {
        return ApiResponse::error("assets are unavailable while players and map modules are switched off")
            .with_status(axum::http::StatusCode::FORBIDDEN)
            .into_response();
    }
    next.run(req).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_map_to_modules() {
        assert_eq!(module_for_path("/players"), Some("players"));
        assert_eq!(module_for_path("/players/abc/inventory"), Some("inventory"));
        assert_eq!(module_for_path("/players/abc/notes/1"), Some("notes"));
        assert_eq!(module_for_path("/players/bulk"), Some("bulk"));
        assert_eq!(module_for_path("/quick-settings/world"), Some("quick_settings"));
        assert_eq!(module_for_path("/assets/file"), None);
        assert_eq!(module_for_path("/overview"), None);
    }

    #[test]
    fn egg_guess() {
        let none: [&str; 0] = [];
        assert!(looks_like_java_edition("Paper", &none, "", ""));
        assert!(looks_like_java_edition("Pumpkin", &none, "./pumpkin", "ghcr.io/x/debian:bookworm"));
        assert!(looks_like_java_edition("Custom Rust", &none, "./pumpkin", "ghcr.io/x/debian:bookworm"));
        assert!(looks_like_java_edition("NeoForge", &none, "", ""));
        assert!(!looks_like_java_edition("Minecraft Bedrock", &none, "", ""));
        assert!(looks_like_java_edition("Custom", &["eula"], "", ""));
        assert!(looks_like_java_edition("Custom", &none, "java -jar server.jar", "ghcr.io/x/java:21"));
        assert!(!looks_like_java_edition("Discord bot", &none, "node index.js", "node:20"));
    }
}
