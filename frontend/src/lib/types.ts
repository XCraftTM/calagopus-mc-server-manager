// Mirrors of the backend's JSON (snake_case, as sent). See src/mc/*.rs and src/players.rs.

export type TextComponent = string | TextComponentObject | TextComponent[];
export interface TextComponentObject {
  text?: string;
  translate?: string;
  with?: TextComponent[];
  fallback?: string;
  color?: string;
  bold?: boolean;
  italic?: boolean;
  underlined?: boolean;
  strikethrough?: boolean;
  obfuscated?: boolean;
  extra?: TextComponent[];
  [key: string]: unknown;
}

export interface Enchant {
  id: string;
  level: number;
}

export interface EffectInstance {
  id: string;
  amplifier: number;
  duration: number;
  ambient?: boolean;
  show_particles?: boolean;
  show_icon?: boolean;
}

export interface PotionInfo {
  potion: string | null;
  custom_color: number | null;
  effects: EffectInstance[];
}

export interface TrimInfo {
  material: string;
  pattern: string;
}

export interface AttributeModifierView {
  attribute: string;
  amount: number;
  operation: string;
  slot: string | null;
}

/** The stack state the backend's model picker evaluates; passed back unchanged. */
export type ModelState = Record<string, unknown>;

export interface ItemView {
  slot: number | null;
  id: string;
  count: number;
  name: TextComponent | null;
  item_name: TextComponent | null;
  lore: TextComponent[];
  enchantments: Enchant[];
  stored_enchantments: Enchant[];
  damage: number | null;
  max_damage: number | null;
  unbreakable: boolean;
  glint: boolean | null;
  dyed_color: number | null;
  potion: PotionInfo | null;
  trim: TrimInfo | null;
  rarity: string | null;
  custom_model_data: string | null;
  attribute_modifiers: AttributeModifierView[];
  hide_tooltip: boolean;
  hidden_components: string[];
  repair_cost: number | null;
  profile_name: string | null;
  profile_texture: string | null;
  container: ItemView[] | null;
  container_kind: string | null;
  extra: Record<string, string>;
  /** What the item's model selection reads from the stack (custom model data, damage, …); opaque here. */
  model_state?: ModelState | null;
  raw: string;
  /**
   * Fingerprint of the complete item, sent back as the precondition of an inventory change (see
   * `expectFor`). Missing from backends that don't check preconditions.
   */
  fp?: string;
}

export interface ItemSpec {
  raw?: string | null;
  id: string;
  count: number;
  name?: TextComponent | null;
  lore?: TextComponent[];
  enchantments?: Enchant[];
  stored_enchantments?: Enchant[];
  damage?: number | null;
  unbreakable?: boolean;
  glint?: boolean | null;
  dyed_color?: number | null;
  potion?: PotionInfo | null;
  trim?: TrimInfo | null;
  hidden_components?: string[];
  extra?: Record<string, string>;
  container?: { slot: number; item: ItemSpec }[] | null;
}

export interface Abilities {
  flying: boolean;
  may_fly: boolean;
  instabuild: boolean;
  invulnerable: boolean;
  may_build: boolean;
  walk_speed: number;
  fly_speed: number;
}

export interface AttributeView {
  id: string;
  base: number;
  value: number;
  modifiers: { id: string; amount: number; operation: string }[];
}

export interface Location {
  dimension: string;
  x: number;
  y: number;
  z: number;
  yaw?: number | null;
  forced?: boolean | null;
}

export interface Equipment {
  head: ItemView | null;
  chest: ItemView | null;
  legs: ItemView | null;
  feet: ItemView | null;
  offhand: ItemView | null;
  body: ItemView | null;
}

export type GameMode = 'survival' | 'creative' | 'adventure' | 'spectator';

export interface PlayerView {
  uuid: string;
  name: string | null;
  data_version: number;
  dimension: string;
  pos: [number, number, number];
  rotation: [number, number];
  health: number;
  max_health: number;
  absorption: number;
  food: number;
  saturation: number;
  exhaustion: number;
  xp_level: number;
  xp_progress: number;
  xp_total: number;
  score: number;
  gamemode: GameMode;
  previous_gamemode: GameMode | null;
  abilities: Abilities;
  air: number;
  fire: number;
  on_ground: boolean;
  fall_flying: boolean;
  selected_slot: number;
  effects: EffectInstance[];
  attributes: AttributeView[];
  respawn: Location | null;
  last_death: Location | null;
  first_played: number | null;
  last_played: number | null;
  inventory: ItemView[];
  equipment: Equipment;
  ender_chest: ItemView[];
  recipe_count: number;
}

export interface BanInfo {
  reason: string | null;
  source: string | null;
  created: string | null;
  expires: string | null;
}

export interface PlayerSummary {
  uuid: string;
  name: string | null;
  online: boolean;
  op_level: number | null;
  whitelisted: boolean;
  banned: BanInfo | null;
  last_seen: number | null;
  /** last login (usercache), or now when online */
  last_played: number | null;
  /** when the player file was last written */
  data_updated: number | null;
  /** when the panel last saw the player online (through the helper), or now when online */
  last_online: number | null;
  has_data: boolean;
  gamemode: GameMode | null;
  health: number | null;
  max_health: number | null;
  food: number | null;
  xp_level: number | null;
  dimension: string | null;
  world: string | null;
  pos: [number, number, number] | null;
  yaw: number | null;
  ping: number | null;
  server: string | null;
  skin: string | null;
  /** LuckPerms rank (primary group and the prefix chat uses) */
  rank?: { group: string; prefix?: string | null; display?: string | null } | null;
}

export interface PingResult {
  online: number;
  max: number;
  version: string | null;
  protocol: number | null;
  sample: [string, string][];
  motd: TextComponent;
  favicon: string | null;
}

export interface LiveServer {
  name?: string;
  version?: string;
  minecraft_version?: string;
  max_players?: number;
  online_players?: number;
  whitelist?: boolean;
  online_mode?: boolean;
  motd?: string;
  tps?: number[];
  mspt?: number;
  memory_used?: number;
  memory_max?: number;
  uptime_ms?: number;
  plugins?: number;
  servers?: { name: string; address: string; players: number }[];
}

export interface PlayerList {
  players: PlayerSummary[];
  plugin: boolean;
  plugin_error: string | null;
  ping: PingResult | null;
  server: LiveServer | null;
  online_count: number;
  max_players: number | null;
}

export type OnlineState = 'online' | 'offline' | 'unknown';

export interface LivePlayerExtras {
  ip?: string;
  locale?: string;
  client_brand?: string;
  client_version?: string;
  display_name?: string;
  ping?: number;
  world?: string;
  frozen?: boolean;
  muted?: boolean;
  server?: string;
  proxy?: boolean;
  [key: string]: unknown;
}

export interface PlayerDetail {
  summary: PlayerSummary;
  data: PlayerView | null;
  source: 'live' | 'saved' | 'none';
  saved_at: number | null;
  live: LivePlayerExtras | null;
  /** the helper's data from when the player was last online, while they are offline */
  last_live: LivePlayerExtras | null;
  last_live_at: number | null;
  /** also for offline players, from the helper's saved state; null when unknown */
  frozen: boolean | null;
  muted: boolean | null;
  online_state: OnlineState;
  editable: boolean;
  edit_channel: 'plugin' | 'file' | 'console' | 'none';
  plugin: boolean;
}

export interface PlayerPatch {
  health?: number;
  food?: number;
  saturation?: number;
  xp_level?: number;
  xp_progress?: number;
  gamemode?: GameMode;
  fire?: number;
  air?: number;
  absorption?: number;
  flying?: boolean;
  may_fly?: boolean;
  invulnerable?: boolean;
  walk_speed?: number;
  fly_speed?: number;
  selected_slot?: number;
  location?: Location;
  effects?: EffectInstance[];
}

export type InventoryOp =
  | { op: 'set'; slot: string; item: ItemSpec | null }
  | { op: 'move'; from: string; to: string }
  | { op: 'clear'; target: 'inventory' | 'ender' | 'armor' | 'all' };

export type PlayerAction =
  | { action: 'kick'; reason?: string | null }
  | { action: 'ban'; reason?: string | null; duration_minutes?: number | null }
  | { action: 'unban' }
  | { action: 'ban_ip'; reason?: string | null }
  | { action: 'op' }
  | { action: 'deop' }
  | { action: 'whitelist_add' }
  | { action: 'whitelist_remove' }
  | { action: 'message'; message: TextComponent }
  | { action: 'action_bar'; message: TextComponent }
  | {
      action: 'title';
      title: TextComponent;
      subtitle?: TextComponent | null;
      /** ticks */
      fade_in?: number;
      stay?: number;
      fade_out?: number;
    }
  | { action: 'kill' }
  | { action: 'heal' }
  | { action: 'feed' }
  | { action: 'clear_effects' }
  | { action: 'strike' }
  | { action: 'teleport_to_player'; target: string }
  | { action: 'teleport_to_spawn' }
  | { action: 'freeze'; enabled: boolean }
  | { action: 'mute'; enabled: boolean; minutes?: number | null }
  | { action: 'send_to_server'; server: string };

export interface ServerPack {
  running: boolean;
  url: string;
  sha1: string;
  required: boolean;
  prompt: string;
  preview: {
    size: number;
    sha1: string;
    sha1_matches: boolean | null;
    description: TextComponent;
    format: number | null;
    has_icon: boolean;
  } | null;
  preview_error: string | null;
  files: { path: string; size: number }[];
  hosted_url: string | null;
  hosting_allowed: boolean;
}

export interface ModpackStatus {
  installed: {
    store: ContentStore | null;
    project_id: string;
    version_id: string;
    title: string;
    version: string;
    files: number;
    installed_at: number;
  } | null;
  latest: { id: string; name: string } | null;
  job: {
    step: 'downloading' | 'reading' | 'files' | 'overrides' | 'done' | 'failed';
    title: string;
    version: string;
    done: number;
    total: number;
    error: string | null;
    started: number;
    finished: number | null;
    installed: number;
    skipped: number;
    manual: [string, string][];
  } | null;
}

export type ConfigFormat = 'properties' | 'yaml' | 'toml' | 'json' | 'text' | 'nbt';

export interface ConfigDirEntry {
  name: string;
  path: string;
  directory: boolean;
  size: number;
  modified: number;
  format: ConfigFormat | null;
  known: boolean;
}

export type ConfigValue = string | number | boolean | null | ConfigValue[] | { [k: string]: ConfigValue };

export interface ConfigEntry {
  path: string[];
  value: ConfigValue;
  default: ConfigValue | null;
  kind: 'bool' | 'int' | 'float' | 'string' | 'list' | 'map' | 'null';
  editable: boolean;
  item_kind: 'bool' | 'int' | 'float' | 'string' | null;
  description: string | null;
  choices: string[] | null;
  min: number | null;
  max: number | null;
  missing: boolean;
}

export type ServerListKind = 'ops' | 'whitelist' | 'banned_players' | 'banned_ips' | 'usercache';

/** One entry of a server list file, as the game writes it. */
export interface ServerListEntry {
  uuid?: string;
  name?: string;
  ip?: string;
  level?: number;
  bypassesPlayerLimit?: boolean;
  created?: string;
  source?: string;
  expires?: string;
  reason?: string;
  expiresOn?: string;
}

export interface ServerListData {
  kind: ServerListKind;
  path: string;
  entries: ServerListEntry[];
  sha256: string;
  running: boolean;
}

export interface ConfigFileData {
  path: string;
  format: ConfigFormat;
  text: string;
  sha256: string;
  entries: ConfigEntry[];
  defaults_text: string | null;
  diff_current: string | null;
  diff_default: string | null;
  parse_error: string | null;
  running: boolean;
}

export type NbtType =
  | 'byte'
  | 'short'
  | 'int'
  | 'long'
  | 'float'
  | 'double'
  | 'string'
  | 'byte_array'
  | 'int_array'
  | 'long_array'
  | 'list'
  | 'compound';

/** a tag that keeps its type; compounds are [key, tag] pairs, longs are strings */
export interface NbtNode {
  type: NbtType;
  // biome-ignore lint/suspicious/noExplicitAny: the value's shape depends on the type
  value: any;
}

export interface NbtFileData {
  path: string;
  root_name: string;
  root: NbtNode;
  sha256: string;
  running: boolean;
  needs_stop: boolean;
}

export interface McjarsType {
  name: string;
  icon: string;
  color: string;
  homepage: string;
  deprecated: boolean;
  experimental: boolean;
  description: string;
  categories?: string[];
  compatibility?: string[];
  builds: number;
  versions: { minecraft: number; project: number };
}

export interface McjarsBuild {
  uuid: string;
  type: string;
  experimental: boolean;
  name: string;
  version_id: string | null;
  project_version_id: string | null;
  changes?: string[];
  created: string | null;
}

export interface McjarsVersion {
  id: string;
  type: 'RELEASE' | 'SNAPSHOT' | string;
  supported: boolean;
  java: number;
  builds: number;
  created: string;
  latest: McjarsBuild;
}

export interface McjarsPage<T> {
  total: number;
  per_page: number;
  page: number;
  data: T[];
}

export interface VersionJob {
  step: 'downloading' | 'stopping' | 'cleaning' | 'installing' | 'configuring' | 'starting' | 'done' | 'failed';
  software: string;
  version: string;
  build: string;
  done: number;
  total: number;
  error: string | null;
  started: number;
  finished: number | null;
  changed: string[];
}

export interface BulkResult {
  results: { uuid?: string; name?: string; ok: boolean; channel?: string; error?: string }[];
  succeeded: number;
  failed: number;
}

export interface Hello {
  protocol: number;
  plugin_version: string;
  /** SHA-256 of the running plugin jar (0.2.1+) */
  jar_sha256?: string | null;
  platform: string;
  software: string;
  software_version: string;
  minecraft_version: string | null;
  data_version: number | null;
  capabilities: string[];
}

export interface Dimension {
  id: string;
  path: string;
  world_folder: string;
}

export interface WorldLayout {
  kind: 'legacy' | 'modern';
  level_name: string;
  player_data: string;
  stats: string;
  advancements: string;
  dimensions: Dimension[];
}

export interface McjarsBuild {
  software: string;
  version: string | null;
  project_version: string | null;
  build: string;
  java: number | null;
  experimental: boolean;
  latest_build: string | null;
}

export interface ServerInfo {
  jar: string | null;
  jar_sha256: string | null;
  mcjars: McjarsBuild | null;
  software: string | null;
  /** The software's own version where mcjars.app doesn't know it (Pumpkin). */
  software_version: string | null;
  minecraft_version: string | null;
  detected_software: string | null;
  detected_minecraft_version: string | null;
  software_overridden: boolean;
  version_overridden: boolean;
  data_version: number | null;
  is_proxy: boolean;
  plugin_platform: 'bukkit' | 'velocity' | 'bungee' | 'fabric' | 'forge' | 'neoforge' | 'none';
  layout: WorldLayout | null;
  plugin_installed: boolean;
  plugin: Hello | null;
  plugin_error: string | null;
  /** The folder of the player lists: empty (the server folder) or `data` (Pumpkin). */
  lists_dir: string;
  properties: Record<string, string>;
}

export interface Overview {
  info: ServerInfo;
  plugin_bundled_version: string;
  /** null when there is no helper build for this server (a modded server on a Minecraft version without one) */
  plugin_bundled_sha256: string | null;
  plugin_available: boolean;
  /** the helper jar on disk, when the running one differs from the bundled one */
  plugin_file_sha256?: string | null;
}

export interface Stats {
  stats: Record<string, Record<string, number>>;
  DataVersion?: number;
}

export interface AdvancementProgress {
  id: string;
  done: boolean;
  criteria: Record<string, string>;
}

export interface AdvancementDef {
  id: string;
  parent: string | null;
  title: TextComponent;
  description: TextComponent;
  icon: string | null;
  frame: 'task' | 'goal' | 'challenge' | string;
  hidden: boolean;
  requirements: number;
  background: string | null;
}

export interface Advancements {
  progress: AdvancementProgress[];
  definitions: AdvancementDef[];
}

export interface HistoryEvent {
  t: number;
  type: string;
  [key: string]: unknown;
}

export interface Note {
  uuid: string;
  author_uuid: string | null;
  author_name: string;
  content: string;
  created: string;
}

/** A copy of a player's inventory, armor, off hand and ender chest from before a change. */
export interface InventorySnapshot {
  uuid: string;
  user_uuid: string | null;
  user_name: string;
  /** What followed: an inventory edit, a kill or a restore. */
  reason: 'inventory' | 'kill' | 'restore' | string;
  /** `live` (the helper) or `saved` (the player file, maybe minutes old for online players). */
  source: 'live' | 'saved' | string;
  /** Occupied slots. */
  count: number;
  created: string;
}

export interface RegionInfo {
  x: number;
  z: number;
  modified: number;
  size: number;
}

export interface DimensionMap {
  id: string;
  regions: RegionInfo[];
}

export interface MapIndex {
  dimensions: DimensionMap[];
  worlds: { name: string; dimension: string; spawn: [number, number, number] }[] | null;
  enabled: boolean;
  saved_positions: {
    uuid: string;
    name: string | null;
    dimension: string;
    pos: [number, number, number];
    last_seen: number;
  }[];
}

export interface TintSource {
  kind: string;
  color: number;
}

/** A model's `display` transform for one context (translation in pixels, rotation in degrees). */
export interface DisplayTransform {
  rotation?: number[];
  translation?: number[];
  scale?: number[];
}

export interface ResolvedModel {
  kind: 'flat' | 'block' | 'special' | 'missing';
  /** the choice depended on who holds the item (ask again with the holder) */
  holder?: boolean;
  /** `display.thirdperson_righthand` / `thirdperson_lefthand` of the model */
  hand?: DisplayTransform | null;
  hand_left?: DisplayTransform | null;
  layers: string[];
  tints: (TintSource | null)[];
  elements: BlockElement[];
  gui: { rotation?: number[]; translation?: number[]; scale?: number[] } | null;
  special: string | null;
  special_texture: string | null;
  particle: string | null;
}

export interface BlockFace {
  texture: string | null;
  uv?: [number, number, number, number];
  rotation?: number;
  tintindex?: number;
  cullface?: string;
}

export interface BlockElement {
  from: [number, number, number];
  to: [number, number, number];
  rotation?: { origin: [number, number, number]; axis: 'x' | 'y' | 'z'; angle: number; rescale?: boolean };
  faces: Partial<Record<'north' | 'south' | 'east' | 'west' | 'up' | 'down', BlockFace>>;
  shade?: boolean;
  /** Frontend only: affine placement (row-major 3×4) applied after `rotation`. */
  matrix?: number[];
}

export interface TexturePack {
  uuid: string;
  name: string;
  description: string;
  size: number;
  has_icon: boolean;
  enabled: boolean;
  position: number;
  created: string;
}

export interface TexturePackLimits {
  uploads_allowed: boolean;
  max_packs: number;
  max_mb: number;
  chunk_size: number;
}

export interface TexturePackPreferences {
  use_defaults: boolean;
  disabled_defaults: string[];
}

export interface TexturePackList {
  packs: TexturePack[];
  defaults: TexturePack[];
  preferences: TexturePackPreferences;
  version: string;
  limits: TexturePackLimits;
}

export interface ExtensionSettings {
  mojang_lookups: boolean;
  mcjars_lookups: boolean;
  luckperms: boolean;
  game_assets: boolean;
  resource_packs: boolean;
  max_resource_pack_mb: number;
  pack_hosting: boolean;
  maps: boolean;
  max_region_mb: number;
  cache_directory: string;
  bridge_timeout_seconds: number;
  texture_packs: boolean;
  max_texture_pack_mb: number;
  max_user_texture_packs: number;
  disabled_modules: ModuleName[];
  egg_mode: 'auto' | 'allow' | 'deny';
  eggs: string[];
  version_types_hidden: string[];
  version_type_eggs: { egg: string; types: string[] }[];
}

export const MODULES = [
  'players',
  'inventory',
  'moderation',
  'notes',
  'bulk',
  'chat',
  'map',
  'worlds',
  'content',
  'quick_settings',
  'versions',
  'configs',
] as const;
export type ModuleName = (typeof MODULES)[number];

export interface Features {
  served: boolean;
  modules: Record<ModuleName, boolean>;
}

export interface AdminEgg {
  uuid: string;
  name: string;
  nest: string | null;
  detected: boolean;
}

export interface PregenStatus {
  eligible: boolean;
  running: boolean;
  done: number;
  total: number;
  radius: number;
  error: string | null;
}

export interface ChatMessage {
  id: number;
  t: number;
  /** `private_out`: a panel user to `target`; `private_in`: a player's /panelreply (`uuid` is the player) */
  kind: 'player' | 'panel' | 'private_out' | 'private_in';
  uuid: string | null;
  name: string;
  message: string;
  /** formatted panel messages */
  component?: TextComponent | null;
  target?: string | null;
  target_name?: string | null;
}

export interface ChatHistory {
  source: 'plugin' | 'log';
  messages: ChatMessage[];
  last: number;
}

export type SettingKind =
  | { type: 'bool' }
  | { type: 'int'; min: number; max: number }
  | { type: 'choice'; options: string[] }
  | { type: 'text'; max: number };

export interface BackendServer {
  name: string;
  address: string;
}

export interface QuickSettings {
  running: boolean;
  /** while running: the settings that apply in game at once */
  live: string[] | null;
  properties: { key: string; kind: SettingKind; value: string }[];
  game_rules: { key: string; kind: SettingKind; value: string }[];
  /** Velocity: backend servers and connection order */
  proxy: { servers: BackendServer[]; try_order: string[] } | null;
}

export interface QuickResult {
  live: string[];
  restart: string[];
}

export interface WorldBorder {
  center_x: number;
  center_z: number;
  size: number;
  damage_per_block: number;
  safe_zone: number;
  warning_blocks: number;
  warning_time: number;
}

export interface WorldState {
  running: boolean;
  source: 'live' | 'files';
  time: number | null;
  /** days passed (moon phase), from the saved world */
  day?: number | null;
  weather: 'clear' | 'rain' | 'thunder' | null;
  spawn: { x: number; y: number; z: number } | null;
  border: WorldBorder | null;
  icon: boolean;
}

export type WorldAction =
  | { action: 'time'; value: string }
  | { action: 'weather'; value: string }
  | { action: 'spawn'; x: number; y: number; z: number }
  | ({ action: 'border'; seconds?: number } & Partial<WorldBorder>);

// ---------------------------------------------------------------------------------------------
// content

export type ContentKind = 'plugin' | 'mod' | 'datapack' | 'modpack';
/** Installed as a whole (not files in a folder): no installed list. */
export const CATALOG_KINDS: ContentKind[] = ['modpack'];
export type ContentStore = 'modrinth' | 'hangar' | 'curseforge' | 'spigot' | 'pumpkin';

export interface KindTarget {
  kind: ContentKind;
  folder: string;
  default_folder: string;
  loaders: string[];
  stores: ContentStore[];
  hangar_platform: string | null;
}

export interface ContentTarget {
  software: string | null;
  minecraft_version: string | null;
  detected_software: string | null;
  detected_version: string | null;
  software_overridden: boolean;
  version_overridden: boolean;
  kinds: KindTarget[];
  curseforge: boolean;
}

export interface InstalledRef {
  file: string;
  version: string | null;
  enabled: boolean;
}

export interface ContentHit {
  store: ContentStore;
  id: string;
  slug: string;
  title: string;
  author: string | null;
  description: string;
  icon_url: string | null;
  downloads: number;
  follows: number | null;
  updated: string | null;
  categories: string[];
  loaders: string[];
  game_versions: string[];
  client_side: string | null;
  server_side: string | null;
  url: string;
  downloadable: boolean;
  price?: string | null;
  installed: InstalledRef | null;
  compatible: boolean;
  /** made for this server's Minecraft version; null when the store doesn't say */
  supports_server: boolean | null;
  /** the newest Minecraft release it is published for */
  newest_version: string | null;
}

/** Where else a merged result (one search across every store) is published. */
export interface ContentSource {
  store: ContentStore;
  id: string;
  slug: string;
  url: string;
  downloads: number;
  compatible: boolean;
  installed: boolean;
}

/** A project found in one or more stores: the best one to install from, plus every store that has it. */
export interface MergedHit extends ContentHit {
  sources: ContentSource[];
}

export interface ContentSearchAll {
  hits: MergedHit[];
  stores: { store: ContentStore; total: number; error: string | null }[];
}

export interface ContentVersion {
  store: ContentStore;
  project_id: string;
  id: string;
  name: string;
  number: string;
  channel: 'release' | 'beta' | 'alpha';
  date: string;
  loaders: string[];
  game_versions: string[];
  file_name: string | null;
  size: number | null;
  external_url: string | null;
  dependencies: { project_id: string; version_id: string | null; name: string | null; kind: string }[];
  changelog: string | null;
  compatible?: boolean;
}

export interface JarMeta {
  id: string | null;
  name: string | null;
  version: string | null;
  description: string | null;
  authors: string[];
  platform: string | null;
  folia: boolean;
  depends: string[];
}

export interface InstalledContent {
  file: string;
  kind: ContentKind;
  enabled: boolean;
  directory: boolean;
  size: number;
  modified: number;
  sha256: string | null;
  meta: JarMeta;
  project: ContentHit | null;
  version: ContentVersion | null;
  update: ContentVersion | null;
  update_error: string | null;
}

export interface ContentFilters {
  categories: { name: string; id?: number; icon?: string | null; header?: string | null }[];
  loaders?: string[];
  game_versions?: string[];
}

export interface ProjectGalleryImage {
  url: string;
  thumbnail: string | null;
  title: string | null;
  description: string | null;
}

export interface ProjectLink {
  kind: 'website' | 'source' | 'issues' | 'wiki' | 'discord' | 'donate' | 'other';
  url: string;
  label: string | null;
}

export interface ProjectPage {
  body: string | null;
  body_format: 'markdown' | 'html';
  gallery: ProjectGalleryImage[];
  links: ProjectLink[];
}

export interface ContentProject {
  project: ContentHit;
  page: ProjectPage;
  versions: ContentVersion[];
  recommended: string | null;
}

export interface InstallPlan {
  items: {
    store: ContentStore;
    project_id: string;
    title: string;
    icon_url: string | null;
    version_id: string;
    version: string;
    file_name: string;
    size: number | null;
    replaces: string | null;
    dependency: boolean;
  }[];
  manual: { title: string; url: string | null; reason: string }[];
  satisfied: string[];
  written: string[];
}

export interface ContentSearchParams {
  store: ContentStore;
  kind: ContentKind;
  query?: string;
  sort?: string;
  offset?: number;
  limit?: number;
  categories?: string;
  loaders?: string;
  version?: string;
  environments?: string;
  open_source?: boolean;
  show_unsupported?: boolean;
  hide_installed?: boolean;
  in_description?: boolean;
  tested?: boolean;
  premium?: boolean;
  free_only?: boolean;
}

export interface EnchantmentDef {
  id: string;
  /** the definition's description (text component) */
  name: TextComponent | null;
  max_level: number | null;
  source: 'plugin' | 'datapack' | 'mod';
}

export interface WorldEntry {
  /** dimension id (`minecraft:overworld`, `bukkit:<folder>`, datapack dimensions) */
  id: string;
  environment: 'overworld' | 'nether' | 'end' | 'custom';
  folder: string;
  world_folder: string;
  /** the main world's overworld (recreating it restarts the server) */
  main_world: boolean;
  /** a string: seeds use all 64 bits */
  seed: string | null;
  players: number | null;
  /** Bukkit world name (live) */
  name: string | null;
  /** made in the panel */
  managed: boolean;
}

export interface WorldGeneration {
  kind: 'normal' | 'flat' | 'large_biomes' | 'amplified';
  preset?: string | null;
  structures: boolean;
}

export interface WorldJob {
  kind: 'recreate' | 'import';
  step:
    | 'queued'
    | 'kicking'
    | 'stopping'
    | 'deleting'
    | 'settings'
    | 'extracting'
    | 'inspecting'
    | 'backup'
    | 'placing'
    | 'loading'
    | 'starting'
    | 'done'
    | 'failed';
  world: string;
  /** imports: what the archive held */
  detail: {
    level_name?: string | null;
    version?: string | null;
    nether?: boolean;
    end?: boolean;
    resource_pack?: string | null;
    datapacks?: boolean;
  } | null;
  error: string | null;
  started: number;
  finished: number | null;
}

export interface WorldGroupStats {
  id: string;
  size: number | null;
  last_played: number | null;
  folders: string[];
}

export interface WorldImportRequest {
  file: string;
  mode: 'new' | 'replace';
  name?: string;
  keep_backup: boolean;
  dimensions: boolean;
}

export interface WorldGroup {
  /** the main world's folder */
  id: string;
  main: boolean;
  /** one set of game rules for every world of the group */
  shared_rules: boolean;
  worlds: WorldEntry[];
}

export interface Worlds {
  running: boolean;
  layout: 'legacy' | 'modern';
  level: string;
  groups: WorldGroup[];
}

export interface WorldRule {
  key: string;
  category: string;
  kind: SettingKind;
  default: string | null;
  value: string;
  /** language keys for the name, best first */
  lang: string[];
}

export interface WorldRules {
  world: string;
  store: 'legacy' | 'level_dat' | 'saved_data';
  source: 'live' | 'files';
  running: boolean;
  rules: WorldRule[];
}

export interface Datapack {
  id: string;
  enabled: boolean;
  kind: 'builtin' | 'file' | 'feature';
  file: string | null;
  size: number | null;
  pending: boolean;
}

export interface Datapacks {
  running: boolean;
  folder: string;
  packs: Datapack[];
  /** another world's folder: not loaded by the server */
  inactive: boolean;
}
