use compact_str::ToCompactString;
use serde::{Deserialize, Serialize};
use shared::extensions::settings::{
    ExtensionSettings, SettingsDeserializeExt, SettingsDeserializer, SettingsSerializeExt, SettingsSerializer,
};

/// Operator-wide configuration (Admin → Extensions → Minecraft Server Manager).
#[derive(utoipa::ToSchema, Serialize, Deserialize, Clone, Debug)]
pub struct ExtensionSettingsData {
    /// Look up skins and names through the Mojang API.
    pub mojang_lookups: bool,
    /// Identify server software by jar hash through mcjars.app.
    pub mcjars_lookups: bool,
    /// Download the vanilla client jar from Mojang for item/block textures and map colors.
    pub game_assets: bool,
    /// Download the server's resource pack and layer it over the vanilla assets.
    pub resource_packs: bool,
    pub max_resource_pack_mb: u32,
    /// Render top-down maps from region files.
    pub maps: bool,
    pub max_region_mb: u32,
    /// Where downloaded jars, packs and rendered tiles are cached. Empty = system temp directory.
    pub cache_directory: compact_str::CompactString,
    /// Seconds a plugin connection may take to answer.
    pub bridge_timeout_seconds: u32,
    /// Let users upload their own texture packs (panel defaults apply either way).
    pub texture_packs: bool,
    pub max_texture_pack_mb: u32,
    pub max_user_texture_packs: u32,
    /// Show LuckPerms ranks (primary group and prefix) through the helper plugin.
    pub luckperms: bool,
}

impl Default for ExtensionSettingsData {
    fn default() -> Self {
        Self {
            mojang_lookups: true,
            mcjars_lookups: true,
            game_assets: true,
            resource_packs: true,
            max_resource_pack_mb: 100,
            maps: true,
            max_region_mb: 32,
            cache_directory: compact_str::CompactString::default(),
            bridge_timeout_seconds: 10,
            texture_packs: true,
            max_texture_pack_mb: 200,
            max_user_texture_packs: 3,
            luckperms: true,
        }
    }
}

impl ExtensionSettingsData {
    pub fn validate(&self) -> Vec<String> {
        let mut errors = Vec::new();
        if !(1..=2048).contains(&self.max_resource_pack_mb) {
            errors.push("max_resource_pack_mb: must be between 1 and 2048".into());
        }
        if !(1..=512).contains(&self.max_region_mb) {
            errors.push("max_region_mb: must be between 1 and 512".into());
        }
        if !(1..=120).contains(&self.bridge_timeout_seconds) {
            errors.push("bridge_timeout_seconds: must be between 1 and 120".into());
        }
        if !(1..=2048).contains(&self.max_texture_pack_mb) {
            errors.push("max_texture_pack_mb: must be between 1 and 2048".into());
        }
        if self.max_user_texture_packs > 50 {
            errors.push("max_user_texture_packs: must be between 0 and 50".into());
        }
        if self.cache_directory.len() > 512 || self.cache_directory.contains('\0') {
            errors.push("cache_directory: invalid path".into());
        }
        errors
    }

    pub fn cache_dir(&self) -> std::path::PathBuf {
        if self.cache_directory.trim().is_empty() {
            std::env::temp_dir().join("dev.xcrafttm.mcmanager")
        } else {
            std::path::PathBuf::from(self.cache_directory.trim())
        }
    }
}

#[async_trait::async_trait]
impl SettingsSerializeExt for ExtensionSettingsData {
    async fn serialize(&self, serializer: SettingsSerializer) -> Result<SettingsSerializer, anyhow::Error> {
        Ok(serializer
            .write_raw_setting("mojang_lookups", self.mojang_lookups.to_compact_string())
            .write_raw_setting("mcjars_lookups", self.mcjars_lookups.to_compact_string())
            .write_raw_setting("game_assets", self.game_assets.to_compact_string())
            .write_raw_setting("resource_packs", self.resource_packs.to_compact_string())
            .write_raw_setting("max_resource_pack_mb", self.max_resource_pack_mb.to_compact_string())
            .write_raw_setting("maps", self.maps.to_compact_string())
            .write_raw_setting("max_region_mb", self.max_region_mb.to_compact_string())
            .write_raw_setting("cache_directory", self.cache_directory.clone())
            .write_raw_setting("bridge_timeout_seconds", self.bridge_timeout_seconds.to_compact_string())
            .write_raw_setting("texture_packs", self.texture_packs.to_compact_string())
            .write_raw_setting("max_texture_pack_mb", self.max_texture_pack_mb.to_compact_string())
            .write_raw_setting("max_user_texture_packs", self.max_user_texture_packs.to_compact_string())
            .write_raw_setting("luckperms", self.luckperms.to_compact_string()))
    }
}

pub struct ExtensionSettingsDataDeserializer;

#[async_trait::async_trait]
impl SettingsDeserializeExt for ExtensionSettingsDataDeserializer {
    async fn deserialize_boxed(&self, mut d: SettingsDeserializer<'_>) -> Result<ExtensionSettings, anyhow::Error> {
        let defaults = ExtensionSettingsData::default();
        macro_rules! parse {
            ($key:literal, $default:expr) => {
                d.take_raw_setting($key).and_then(|s| s.parse().ok()).unwrap_or($default)
            };
        }
        let mut data = ExtensionSettingsData {
            mojang_lookups: parse!("mojang_lookups", defaults.mojang_lookups),
            mcjars_lookups: parse!("mcjars_lookups", defaults.mcjars_lookups),
            game_assets: parse!("game_assets", defaults.game_assets),
            resource_packs: parse!("resource_packs", defaults.resource_packs),
            max_resource_pack_mb: parse!("max_resource_pack_mb", defaults.max_resource_pack_mb),
            maps: parse!("maps", defaults.maps),
            max_region_mb: parse!("max_region_mb", defaults.max_region_mb),
            cache_directory: d.take_raw_setting("cache_directory").unwrap_or_default(),
            bridge_timeout_seconds: parse!("bridge_timeout_seconds", defaults.bridge_timeout_seconds),
            texture_packs: parse!("texture_packs", defaults.texture_packs),
            max_texture_pack_mb: parse!("max_texture_pack_mb", defaults.max_texture_pack_mb),
            max_user_texture_packs: parse!("max_user_texture_packs", defaults.max_user_texture_packs),
            luckperms: parse!("luckperms", defaults.luckperms),
        };
        if !data.validate().is_empty() {
            let d = ExtensionSettingsData::default();
            data.max_resource_pack_mb = data.max_resource_pack_mb.clamp(1, 2048);
            data.max_region_mb = data.max_region_mb.clamp(1, 512);
            data.bridge_timeout_seconds = data.bridge_timeout_seconds.clamp(1, 120);
            data.max_texture_pack_mb = data.max_texture_pack_mb.clamp(1, 2048);
            data.max_user_texture_packs = data.max_user_texture_packs.min(50);
            if data.cache_directory.contains('\0') {
                data.cache_directory = d.cache_directory;
            }
        }
        Ok(Box::new(data))
    }
}

/// Current settings (defaults when the extension's settings can't be read).
pub async fn get(state: &shared::State) -> ExtensionSettingsData {
    match state.settings.get().await {
        Ok(settings) => settings
            .find_extension_settings::<ExtensionSettingsData>()
            .cloned()
            .unwrap_or_default(),
        Err(_) => ExtensionSettingsData::default(),
    }
}
