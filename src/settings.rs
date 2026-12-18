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
    /// Let users host a server resource pack in the panel's storage (Assets).
    pub pack_hosting: bool,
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
    /// Modules switched off for every server (see `modules::MODULES`).
    pub disabled_modules: Vec<compact_str::CompactString>,
    /// Which servers get the extension: the egg-based guess, only the listed eggs, or the guess
    /// without the listed eggs.
    pub egg_mode: EggMode,
    pub eggs: Vec<uuid::Uuid>,
    /// Server version installs: software types (mcjars.app ids) not offered.
    pub version_types_hidden: Vec<compact_str::CompactString>,
    /// Server version installs: the egg a server moves to when it gets one of these types.
    pub version_type_eggs: Vec<TypeEgg>,
}

#[derive(utoipa::ToSchema, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TypeEgg {
    pub egg: uuid::Uuid,
    pub types: Vec<compact_str::CompactString>,
}

#[derive(utoipa::ToSchema, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EggMode {
    #[default]
    Auto,
    Allow,
    Deny,
}

impl EggMode {
    fn as_str(self) -> &'static str {
        match self {
            EggMode::Auto => "auto",
            EggMode::Allow => "allow",
            EggMode::Deny => "deny",
        }
    }

    fn parse(s: &str) -> Self {
        match s {
            "allow" => EggMode::Allow,
            "deny" => EggMode::Deny,
            _ => EggMode::Auto,
        }
    }
}

impl Default for ExtensionSettingsData {
    fn default() -> Self {
        Self {
            mojang_lookups: true,
            mcjars_lookups: true,
            game_assets: true,
            resource_packs: true,
            max_resource_pack_mb: 100,
            pack_hosting: true,
            maps: true,
            max_region_mb: 32,
            cache_directory: compact_str::CompactString::default(),
            bridge_timeout_seconds: 10,
            texture_packs: true,
            max_texture_pack_mb: 200,
            max_user_texture_packs: 3,
            luckperms: true,
            disabled_modules: Vec::new(),
            egg_mode: EggMode::Auto,
            eggs: Vec::new(),
            version_types_hidden: Vec::new(),
            version_type_eggs: Vec::new(),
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
        if let Some(m) = self.disabled_modules.iter().find(|m| !crate::modules::MODULES.contains(&m.as_str()) || m.as_str() == "map") {
            errors.push(format!("disabled_modules: unknown module {m}"));
        }
        if self.eggs.len() > 500 {
            errors.push("eggs: at most 500 eggs".into());
        }
        if self.version_types_hidden.len() > 200 || self.version_type_eggs.len() > 100 {
            errors.push("version settings: too many entries".into());
        }
        if self.cache_directory.len() > 512 || self.cache_directory.contains('\0') {
            errors.push("cache_directory: invalid path".into());
        }
        errors
    }

    pub fn cache_dir(&self) -> std::path::PathBuf {
        let dir = if self.cache_directory.trim().is_empty() {
            std::env::temp_dir().join("dev.xcrafttm.mcmanager")
        } else {
            std::path::PathBuf::from(self.cache_directory.trim())
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(meta) = std::fs::symlink_metadata(&dir) {
                if !meta.file_type().is_symlink() && meta.is_dir() {
                    let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
                }
            } else if std::fs::create_dir_all(&dir).is_ok() {
                let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
            }
        }
        dir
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
            .write_raw_setting("pack_hosting", self.pack_hosting.to_compact_string())
            .write_raw_setting("maps", self.maps.to_compact_string())
            .write_raw_setting("max_region_mb", self.max_region_mb.to_compact_string())
            .write_raw_setting("cache_directory", self.cache_directory.clone())
            .write_raw_setting("bridge_timeout_seconds", self.bridge_timeout_seconds.to_compact_string())
            .write_raw_setting("texture_packs", self.texture_packs.to_compact_string())
            .write_raw_setting("max_texture_pack_mb", self.max_texture_pack_mb.to_compact_string())
            .write_raw_setting("max_user_texture_packs", self.max_user_texture_packs.to_compact_string())
            .write_raw_setting("luckperms", self.luckperms.to_compact_string())
            .write_raw_setting("disabled_modules", self.disabled_modules.join(",").to_compact_string())
            .write_raw_setting("egg_mode", self.egg_mode.as_str().to_compact_string())
            .write_raw_setting("eggs", self.eggs.iter().map(|u| u.to_string()).collect::<Vec<_>>().join(",").to_compact_string())
            .write_serde_setting("version_types_hidden", &self.version_types_hidden)?
            .write_serde_setting("version_type_eggs", &self.version_type_eggs)?)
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
            pack_hosting: parse!("pack_hosting", defaults.pack_hosting),
            maps: parse!("maps", defaults.maps),
            max_region_mb: parse!("max_region_mb", defaults.max_region_mb),
            cache_directory: d.take_raw_setting("cache_directory").unwrap_or_default(),
            bridge_timeout_seconds: parse!("bridge_timeout_seconds", defaults.bridge_timeout_seconds),
            texture_packs: parse!("texture_packs", defaults.texture_packs),
            max_texture_pack_mb: parse!("max_texture_pack_mb", defaults.max_texture_pack_mb),
            max_user_texture_packs: parse!("max_user_texture_packs", defaults.max_user_texture_packs),
            luckperms: parse!("luckperms", defaults.luckperms),
            disabled_modules: d
                .take_raw_setting("disabled_modules")
                .map(|s| {
                    s.split(',')
                        .filter(|m| crate::modules::MODULES.contains(m) && *m != "map")
                        .map(compact_str::CompactString::from)
                        .collect()
                })
                .unwrap_or_default(),
            version_types_hidden: d.read_serde_setting("version_types_hidden").unwrap_or_default(),
            version_type_eggs: d.read_serde_setting("version_type_eggs").unwrap_or_default(),
            egg_mode: d.take_raw_setting("egg_mode").map(|s| EggMode::parse(&s)).unwrap_or_default(),
            eggs: d
                .take_raw_setting("eggs")
                .map(|s| s.split(',').filter_map(|u| uuid::Uuid::parse_str(u.trim()).ok()).collect())
                .unwrap_or_default(),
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

static LAST_KNOWN: std::sync::LazyLock<parking_lot::Mutex<Option<ExtensionSettingsData>>> =
    std::sync::LazyLock::new(Default::default);

/// Restrictive fallback used if settings have never been read and the store is unavailable.
fn fail_closed() -> ExtensionSettingsData {
    ExtensionSettingsData {
        mojang_lookups: false,
        mcjars_lookups: false,
        game_assets: false,
        resource_packs: false,
        pack_hosting: false,
        maps: false,
        texture_packs: false,
        luckperms: false,
        disabled_modules: crate::modules::MODULES.iter().filter(|m| **m != "map").map(|m| (*m).into()).collect(),
        egg_mode: EggMode::Allow,
        ..Default::default()
    }
}

/// Reads the extension settings; falls back to the last known good copy on transient store errors
/// and returns an error if settings were never loaded.
pub async fn get_checked(state: &shared::State) -> anyhow::Result<ExtensionSettingsData> {
    match state.settings.get().await {
        Ok(settings) => {
            let data = settings
                .find_extension_settings::<ExtensionSettingsData>()
                .cloned()
                .unwrap_or_default();
            *LAST_KNOWN.lock() = Some(data.clone());
            Ok(data)
        }
        Err(e) => {
            if let Some(cached) = LAST_KNOWN.lock().clone() {
                tracing::warn!("reading extension settings failed, using cached copy: {e:#}");
                Ok(cached)
            } else {
                tracing::error!("reading extension settings failed with no cached copy: {e:#}");
                Err(anyhow::anyhow!("could not load extension settings"))
            }
        }
    }
}

/// Current settings (last known good copy on transient error, restrictive fail-closed otherwise).
pub async fn get(state: &shared::State) -> ExtensionSettingsData {
    get_checked(state).await.unwrap_or_else(|_| fail_closed())
}
