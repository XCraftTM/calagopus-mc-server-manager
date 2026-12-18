import { axiosInstance } from '@/api/axios.ts';
import type { Holder } from './holder.ts';
import type {
  AdminEgg,
  Advancements,
  BulkResult,
  ChatHistory,
  ConfigDirEntry,
  ConfigFileData,
  ConfigValue,
  ContentFilters,
  ContentHit,
  ContentKind,
  ContentProject,
  ContentSearchAll,
  ContentSearchParams,
  ContentStore,
  ContentTarget,
  Datapacks,
  EnchantmentDef,
  ExtensionSettings,
  Features,
  HistoryEvent,
  InstalledContent,
  InstallPlan,
  InventoryOp,
  InventorySnapshot,
  ItemView,
  MapIndex,
  McjarsBuild,
  McjarsPage,
  McjarsType,
  McjarsVersion,
  ModelState,
  ModpackStatus,
  NbtFileData,
  NbtNode,
  Note,
  Overview,
  PlayerAction,
  PlayerDetail,
  PlayerList,
  PlayerPatch,
  PregenStatus,
  QuickResult,
  QuickSettings,
  ResolvedModel,
  ServerListData,
  ServerListEntry,
  ServerPack,
  Stats,
  TextComponentObject,
  TexturePack,
  TexturePackLimits,
  TexturePackList,
  TexturePackPreferences,
  VersionJob,
  WorldAction,
  WorldGeneration,
  WorldGroupStats,
  WorldImportRequest,
  WorldJob,
  WorldRules,
  WorldState,
  Worlds,
} from './types.ts';

export const PACKAGE = 'dev.xcrafttm.mcmanager';

/** React-query key prefix for everything this extension caches. */
export const qk = (...parts: unknown[]) => ['extensions', PACKAGE, ...parts];

export const base = (server: string) => `/api/client/servers/${server}/extensions/${PACKAGE}`;

/** Identifies the viewer's texture packs; part of every asset URL so caches never mix packs. */
let assetVersion = '';
export const getAssetVersion = () => assetVersion;
export function setAssetVersion(version: string) {
  const changed = version !== assetVersion;
  assetVersion = version;
  return changed;
}

export const assetUrl = (server: string, path: string) =>
  `${base(server)}/assets/file?path=${encodeURIComponent(path)}${assetVersion ? `&v=${assetVersion}` : ''}`;

export const skinUrl = (server: string, uuid: string, name?: string | null, texture?: string | null) => {
  const params = new URLSearchParams();
  if (name) params.set('name', name);
  if (texture) params.set('texture', texture);
  const q = params.toString();
  return `${base(server)}/players/${uuid}/skin${q ? `?${q}` : ''}`;
};

export const tileUrl = (server: string, dimension: string, x: number, z: number, modified: number) =>
  `${base(server)}/map/tile?dimension=${encodeURIComponent(dimension)}&x=${x}&z=${z}&v=${modified}`;

const nameParam = (name?: string | null) => (name ? { params: { name } } : undefined);

/** The HTTP status of a failed request (undefined for network errors and anything that is no response). */
export const httpStatus = (e: unknown): number | undefined =>
  (e as { response?: { status?: number } } | null | undefined)?.response?.status;

export const api = {
  features: async (server: string) => (await axiosInstance.get<Features>(`${base(server)}/features`)).data,
  overview: async (server: string, refresh = false) =>
    (await axiosInstance.get<Overview>(`${base(server)}/overview`, { params: refresh ? { refresh: true } : {} })).data,
  pluginStatus: async (server: string) =>
    (
      await axiosInstance.get<{ plugin: Overview['info']['plugin']; plugin_installed: boolean }>(
        `${base(server)}/plugin/status`,
      )
    ).data,
  bulk: async (server: string, players: { uuid: string; name: string | null }[], action: PlayerAction) =>
    (await axiosInstance.post<BulkResult>(`${base(server)}/players/bulk`, { players, action })).data,
  bulkWhitelist: async (server: string, names: string[]) =>
    (await axiosInstance.post<BulkResult>(`${base(server)}/players/bulk/whitelist`, { names })).data,
  whitelistName: async (server: string, name: string) =>
    (await axiosInstance.post<{ uuid: string; channel: string }>(`${base(server)}/players/whitelist`, { name })).data,
  installPlugin: async (server: string) =>
    (await axiosInstance.post<{ file: string }>(`${base(server)}/plugin/install`)).data,
  players: async (server: string) => (await axiosInstance.get<PlayerList>(`${base(server)}/players`)).data,
  player: async (server: string, uuid: string) =>
    (await axiosInstance.get<PlayerDetail>(`${base(server)}/players/${uuid}`)).data,
  updatePlayer: async (server: string, uuid: string, name: string | null | undefined, patch: PlayerPatch) =>
    (await axiosInstance.patch<{ channel: string }>(`${base(server)}/players/${uuid}`, patch, nameParam(name))).data,
  /**
   * `expect`: per touched slot the fingerprint of what the client saw there ('' = empty). When a slot
   * no longer matches, nothing is changed and the answer is 409.
   */
  inventory: async (
    server: string,
    uuid: string,
    name: string | null | undefined,
    ops: InventoryOp[],
    expect?: Record<string, string>,
  ) =>
    (
      await axiosInstance.post<{ channel: string }>(
        `${base(server)}/players/${uuid}/inventory`,
        expect ? { ops, expect } : { ops },
        nameParam(name),
      )
    ).data,
  snapshots: async (server: string, uuid: string) =>
    (
      await axiosInstance.get<{ snapshots: InventorySnapshot[]; keep: number }>(
        `${base(server)}/players/${uuid}/inventory/snapshots`,
      )
    ).data,
  snapshot: async (server: string, uuid: string, snapshot: string) =>
    (
      await axiosInstance.get<{ snapshot: InventorySnapshot; items: { slot: string; item: ItemView }[] }>(
        `${base(server)}/players/${uuid}/inventory/snapshots/${snapshot}`,
      )
    ).data,
  restoreSnapshot: async (server: string, uuid: string, name: string | null | undefined, snapshot: string) =>
    (
      await axiosInstance.post<{ channel: string; changed: number }>(
        `${base(server)}/players/${uuid}/inventory/snapshots/${snapshot}/restore`,
        {},
        nameParam(name),
      )
    ).data,
  action: async (server: string, uuid: string, name: string | null | undefined, action: PlayerAction) =>
    (await axiosInstance.post<{ channel: string }>(`${base(server)}/players/${uuid}/action`, action, nameParam(name)))
      .data,
  stats: async (server: string, uuid: string) =>
    (await axiosInstance.get<Stats>(`${base(server)}/players/${uuid}/stats`)).data,
  advancements: async (server: string, uuid: string) =>
    (await axiosInstance.get<Advancements>(`${base(server)}/players/${uuid}/advancements`)).data,
  history: async (server: string, uuid: string) =>
    (await axiosInstance.get<{ events: HistoryEvent[] }>(`${base(server)}/players/${uuid}/history`)).data.events,
  notes: async (server: string, uuid: string) =>
    (await axiosInstance.get<{ notes: Note[] }>(`${base(server)}/players/${uuid}/notes`)).data.notes,
  addNote: async (server: string, uuid: string, content: string) =>
    (await axiosInstance.post<{ note: Note }>(`${base(server)}/players/${uuid}/notes`, { content })).data.note,
  deleteNote: async (server: string, uuid: string, note: string) =>
    axiosInstance.delete(`${base(server)}/players/${uuid}/notes/${note}`),
  map: async (server: string) => (await axiosInstance.get<MapIndex>(`${base(server)}/map`)).data,
  models: async (
    server: string,
    items: {
      id: string;
      trim?: string | null;
      state?: ModelState | null;
      key?: string;
      item?: string;
      holder?: Holder;
      context?: string;
    }[],
    have: string[] = [],
  ) =>
    (
      await axiosInstance.post<{ models: Record<string, ResolvedModel>; files?: Record<string, string | null> }>(
        `${base(server)}/assets/models`,
        { items, have },
      )
    ).data,
  lang: async (server: string) =>
    (
      await axiosInstance.get<Record<string, string>>(`${base(server)}/assets/lang`, {
        params: assetVersion ? { v: assetVersion } : {},
      })
    ).data,
  enchantments: async (server: string) =>
    (await axiosInstance.get<{ enchantments: EnchantmentDef[] }>(`${base(server)}/registry/enchantments`)).data
      .enchantments,
  itemIds: async (server: string) =>
    (await axiosInstance.get<{ items: string[] }>(`${base(server)}/assets/items`)).data.items,
  surface: async (server: string, dimension: string, x: number, z: number) =>
    (await axiosInstance.get<{ y: number | null }>(`${base(server)}/map/surface`, { params: { dimension, x, z } })).data
      .y,
  pregenStatus: async (server: string) =>
    (await axiosInstance.get<PregenStatus>(`${base(server)}/map/pregenerate`)).data,
  pregenStart: async (server: string) =>
    (await axiosInstance.post<PregenStatus>(`${base(server)}/map/pregenerate`)).data,
  chat: async (server: string, since: number) =>
    (await axiosInstance.get<ChatHistory>(`${base(server)}/chat`, { params: { since } })).data,
  sendChat: async (server: string, message: string, component?: TextComponentObject) =>
    axiosInstance.post(`${base(server)}/chat`, { message, component }),
  itemTemplates: async (server: string) =>
    (
      await axiosInstance.get<{ templates: { slot: number; item: ItemView }[]; slots: number }>(
        `${base(server)}/item-templates`,
      )
    ).data,
  setItemTemplate: async (server: string, slot: number, raw: string | null) =>
    axiosInstance.put(`${base(server)}/item-templates/${slot}`, { raw }),
  parseItem: async (server: string, raw: string) =>
    (await axiosInstance.post<{ item: ItemView }>(`${base(server)}/items/parse`, { raw })).data.item,
  sendPrivate: async (server: string, uuid: string, name: string, message: string, component?: TextComponentObject) =>
    axiosInstance.post(`${base(server)}/chat/private`, { uuid, name, message, component }),
  worlds: async (server: string) => (await axiosInstance.get<Worlds>(`${base(server)}/worlds`)).data,
  worldRules: async (server: string, world: string) =>
    (await axiosInstance.get<WorldRules>(`${base(server)}/worlds/rules`, { params: { world } })).data,
  saveWorldRules: async (server: string, world: string, rules: Record<string, string>, sync: boolean) =>
    (
      await axiosInstance.patch<{ worlds: string[]; live: boolean }>(
        `${base(server)}/worlds/rules`,
        { rules, sync },
        { params: { world } },
      )
    ).data,
  createWorld: async (
    server: string,
    body: { name: string; environment: string; generation: WorldGeneration; seed: string | null },
  ) => (await axiosInstance.post<{ dimension: string; seed: number }>(`${base(server)}/worlds/create`, body)).data,
  deleteWorld: async (server: string, world: string) => axiosInstance.post(`${base(server)}/worlds/delete`, { world }),
  recreateWorld: async (
    server: string,
    body: { world: string; generation: WorldGeneration; seed: string; keep_players: boolean },
  ) => (await axiosInstance.post<{ mode: 'live' | 'restart' }>(`${base(server)}/worlds/recreate`, body)).data,
  setWorldSeed: async (server: string, world: string, seed: string) =>
    (await axiosInstance.put<{ seed: string }>(`${base(server)}/worlds/seed`, { world, seed })).data,
  worldStats: async (server: string) =>
    (await axiosInstance.get<{ groups: WorldGroupStats[] }>(`${base(server)}/worlds/stats`)).data.groups,
  worldDownload: async (server: string, group: string) =>
    (await axiosInstance.post<{ root: string; files: string[] }>(`${base(server)}/worlds/download`, { group })).data,
  worldImportTarget: async (server: string) =>
    (await axiosInstance.get<{ directory: string }>(`${base(server)}/worlds/import`)).data.directory,
  worldImport: async (server: string, request: WorldImportRequest) =>
    axiosInstance.post(`${base(server)}/worlds/import`, request),
  worldJob: async (server: string) =>
    (await axiosInstance.get<{ job: WorldJob | null }>(`${base(server)}/worlds/job`)).data.job,
  datapacks: async (server: string) => (await axiosInstance.get<Datapacks>(`${base(server)}/worlds/datapacks`)).data,
  groupDatapacks: async (server: string, group: string) =>
    (await axiosInstance.get<Datapacks>(`${base(server)}/worlds/datapacks`, { params: { group } })).data,
  groupDatapackAction: async (server: string, group: string, id: string, action: 'move_to_main' | 'remove') =>
    axiosInstance.post(`${base(server)}/worlds/datapacks/other`, { group, id, action }),
  datapackAction: async (server: string, id: string, action: 'enable' | 'disable' | 'remove') =>
    axiosInstance.post(`${base(server)}/worlds/datapacks`, { id, action }),
  quickSettings: async (server: string) =>
    (await axiosInstance.get<QuickSettings>(`${base(server)}/quick-settings`)).data,
  saveQuickSettings: async (
    server: string,
    patch: {
      properties: Record<string, string>;
      game_rules?: Record<string, string>;
      servers?: { name: string; address: string }[];
      try_order?: string[];
    },
  ) => (await axiosInstance.put<QuickResult>(`${base(server)}/quick-settings`, patch)).data,
  world: async (server: string) => (await axiosInstance.get<WorldState>(`${base(server)}/quick-settings/world`)).data,
  worldAction: async (server: string, action: WorldAction) =>
    (await axiosInstance.post<{ live: boolean }>(`${base(server)}/quick-settings/world`, action)).data,
  iconUrl: (server: string, version: number) => `${base(server)}/quick-settings/icon?v=${version}`,
  resourcePack: async (server: string) =>
    (await axiosInstance.get<ServerPack>(`${base(server)}/quick-settings/resource-pack`)).data,
  resourcePackIconUrl: (server: string, version: string) =>
    `${base(server)}/quick-settings/resource-pack/icon?v=${encodeURIComponent(version)}`,
  setResourcePack: async (server: string, settings: { url: string; sha1: string; required: boolean; prompt: string }) =>
    (await axiosInstance.put<{ restart: boolean }>(`${base(server)}/quick-settings/resource-pack`, settings)).data,
  resourcePackUploadTarget: async (server: string) =>
    (await axiosInstance.get<{ directory: string }>(`${base(server)}/quick-settings/resource-pack/upload`)).data
      .directory,
  hostResourcePack: async (server: string, file: string) =>
    (
      await axiosInstance.post<{ url: string; sha1: string; restart: boolean }>(
        `${base(server)}/quick-settings/resource-pack/host`,
        { file },
      )
    ).data,
  unhostResourcePack: async (server: string) =>
    axiosInstance.delete(`${base(server)}/quick-settings/resource-pack/host`),
  setIcon: async (server: string, data: string) =>
    (await axiosInstance.put<{ restart: boolean }>(`${base(server)}/quick-settings/icon`, { data })).data,
  deleteIcon: async (server: string) =>
    (await axiosInstance.delete<{ restart: boolean }>(`${base(server)}/quick-settings/icon`)).data,
  json: async <T>(server: string, path: string) => (await axiosInstance.get<T>(assetUrl(server, path))).data,
};

type ContentTargetResponse = { target: ContentTarget; software: string[] };

export const versionsApi = {
  types: async (server: string) =>
    (await axiosInstance.get<{ types: Record<string, Record<string, McjarsType>> }>(`${base(server)}/versions/types`))
      .data.types,
  updates: async (server: string) =>
    (await axiosInstance.get<{ updates: Record<string, string | null> }>(`${base(server)}/versions/updates`)).data
      .updates,
  installed: async (server: string) =>
    (
      await axiosInstance.get<{
        installed: { build: McjarsBuild; latest: McjarsBuild; version: { java: number } } | null;
        job: VersionJob | null;
      }>(`${base(server)}/versions/installed`)
    ).data,
  versions: async (server: string, type: string, page: number, search: string, releases: boolean) =>
    (
      await axiosInstance.get<McjarsPage<McjarsVersion>>(`${base(server)}/versions/types/${encodeURIComponent(type)}`, {
        params: { page, search, releases },
      })
    ).data,
  builds: async (server: string, type: string, version: string) =>
    (
      await axiosInstance.get<McjarsPage<McjarsBuild>>(
        `${base(server)}/versions/types/${encodeURIComponent(type)}/${encodeURIComponent(version)}`,
      )
    ).data,
  install: async (server: string, request: { build: string; wipe: boolean; accept_eula: boolean }) =>
    axiosInstance.post(`${base(server)}/versions/install`, request),
};

export const configsApi = {
  dir: async (server: string, path: string) =>
    (await axiosInstance.get<{ entries: ConfigDirEntry[] }>(`${base(server)}/configs/dir`, { params: { path } })).data
      .entries,
  file: async (server: string, path: string) =>
    (await axiosInstance.get<ConfigFileData>(`${base(server)}/configs/file`, { params: { path } })).data,
  saveText: async (server: string, path: string, text: string, baseSha: string) =>
    (await axiosInstance.put<{ sha256: string }>(`${base(server)}/configs/file`, { path, text, base: baseSha })).data,
  saveChanges: async (
    server: string,
    path: string,
    changes: { path: string[]; value: ConfigValue }[],
    baseSha: string,
  ) =>
    (await axiosInstance.patch<{ sha256: string }>(`${base(server)}/configs/file`, { path, changes, base: baseSha }))
      .data,
  list: async (server: string, path: string) =>
    (await axiosInstance.get<ServerListData>(`${base(server)}/configs/list`, { params: { path } })).data,
  saveList: async (server: string, path: string, entries: ServerListEntry[], baseSha: string) =>
    (
      await axiosInstance.put<{ channel: 'game' | 'file'; added: number; removed: number; changed: number }>(
        `${base(server)}/configs/list`,
        { path, entries, base: baseSha },
      )
    ).data,
  lookup: async (server: string, name: string) =>
    (await axiosInstance.get<{ uuid: string; name: string }>(`${base(server)}/configs/lookup`, { params: { name } }))
      .data,
  nbt: async (server: string, path: string) =>
    (await axiosInstance.get<NbtFileData>(`${base(server)}/configs/nbt`, { params: { path } })).data,
  saveNbt: async (server: string, path: string, root: NbtNode, baseSha: string) =>
    (await axiosInstance.put<{ sha256: string }>(`${base(server)}/configs/nbt`, { path, root, base: baseSha })).data,
};

export const contentApi = {
  changelog: async (
    server: string,
    target: { kind: ContentKind; store: ContentStore; project: string; from?: string | null; to?: string | null },
  ) =>
    (
      await axiosInstance.get<{ versions: { id: string; name: string; date: string; changelog: string | null }[] }>(
        `${base(server)}/content/changelog`,
        {
          params: {
            kind: target.kind,
            store: target.store,
            project: target.project,
            ...(target.from ? { from: target.from } : {}),
            ...(target.to ? { to: target.to } : {}),
          },
        },
      )
    ).data.versions,
  modpack: async (server: string) => (await axiosInstance.get<ModpackStatus>(`${base(server)}/content/modpack`)).data,
  removeModpack: async (server: string) =>
    (await axiosInstance.delete<{ removed: number }>(`${base(server)}/content/modpack`)).data,
  installModpack: async (
    server: string,
    request: { store: ContentStore; project_id: string; version_id?: string | null; force: boolean },
  ) => axiosInstance.post(`${base(server)}/content/modpack/install`, request),
  target: async (server: string, refresh = false) =>
    (
      await axiosInstance.get<ContentTargetResponse>(`${base(server)}/content`, {
        params: refresh ? { refresh: true } : {},
      })
    ).data,
  saveSettings: async (
    server: string,
    patch: {
      software?: string;
      minecraft_version?: string;
      curseforge_key?: string;
      folders?: Record<string, string>;
    },
  ) => (await axiosInstance.put<ContentTargetResponse>(`${base(server)}/content/settings`, patch)).data,
  installed: async (server: string, kind: ContentKind, updates: boolean, refresh = false) =>
    (
      await axiosInstance.get<{ items: InstalledContent[] }>(`${base(server)}/content/installed`, {
        params: { kind, updates, refresh },
      })
    ).data.items,
  search: async (server: string, params: ContentSearchParams, signal?: AbortSignal) =>
    (
      await axiosInstance.get<{ hits: ContentHit[]; total: number }>(`${base(server)}/content/search`, {
        params,
        signal,
      })
    ).data,
  filters: async (server: string, store: ContentStore, kind: ContentKind) =>
    (await axiosInstance.get<ContentFilters>(`${base(server)}/content/filters`, { params: { store, kind } })).data,
  searchAll: async (server: string, params: { kind: ContentKind; query: string; sort: string }, signal?: AbortSignal) =>
    (await axiosInstance.get<ContentSearchAll>(`${base(server)}/content/search-all`, { params, signal })).data,
  project: async (server: string, store: ContentStore, kind: ContentKind, id: string) =>
    (await axiosInstance.get<ContentProject>(`${base(server)}/content/project`, { params: { store, kind, id } })).data,
  install: async (
    server: string,
    req: {
      store: ContentStore;
      kind: ContentKind;
      project_id: string;
      version_id?: string | null;
      replace?: string | null;
      dependencies?: boolean;
      dry_run?: boolean;
    },
  ) => (await axiosInstance.post<InstallPlan>(`${base(server)}/content/install`, req)).data,
  toggle: async (server: string, kind: ContentKind, file: string, enabled: boolean) =>
    (await axiosInstance.post<{ file: string }>(`${base(server)}/content/toggle`, { kind, file, enabled })).data,
  remove: async (server: string, kind: ContentKind, file: string) =>
    axiosInstance.post(`${base(server)}/content/remove`, { kind, file }),
};

/** Texture pack endpoints; the same shape for a user's own packs and the admin's defaults. */
export interface PackEndpoints {
  base: string;
}

export const userPacks: PackEndpoints = { base: `/api/client/extensions/${PACKAGE}/texture-packs` };
export const defaultPacks: PackEndpoints = { base: `/api/admin/extensions/${PACKAGE}/texture-packs` };

export const packsApi = {
  list: async () => (await axiosInstance.get<TexturePackList>(userPacks.base)).data,
  listDefaults: async () =>
    (await axiosInstance.get<{ packs: TexturePack[]; limits: TexturePackLimits }>(defaultPacks.base)).data,
  preferences: async (prefs: TexturePackPreferences) =>
    (await axiosInstance.put(`${userPacks.base}/preferences`, prefs)).data,
  /** An asset with the user's packs, for previews outside a server. */
  previewUrl: (path: string, version: string) =>
    `${userPacks.base}/preview?path=${encodeURIComponent(path)}${version ? `&v=${version}` : ''}`,
  update: async (e: PackEndpoints, pack: string, patch: { name?: string; enabled?: boolean }) =>
    (await axiosInstance.patch<{ pack: TexturePack }>(`${e.base}/${pack}`, patch)).data.pack,
  order: async (e: PackEndpoints, packs: string[]) => axiosInstance.post(`${e.base}/order`, { packs }),
  remove: async (e: PackEndpoints, pack: string) => axiosInstance.delete(`${e.base}/${pack}`),
  iconUrl: (e: PackEndpoints, pack: string) => `${e.base}/${pack}/icon`,

  /**
   * Uploads in chunks (proxies often limit request bodies). Starts at 4 MiB and halves the chunk
   * size whenever a proxy answers 413.
   */
  upload: async (e: PackEndpoints, file: File, onProgress: (fraction: number) => void) => {
    const { id } = (await axiosInstance.post<{ id: string }>(`${e.base}/uploads`, { name: file.name, size: file.size }))
      .data;
    let offset = 0;
    let chunk = 4 * 1024 * 1024;
    try {
      while (offset < file.size) {
        const blob = file.slice(offset, offset + chunk);
        try {
          await axiosInstance.put(`${e.base}/uploads/${id}`, blob, {
            params: { offset },
            headers: { 'Content-Type': 'application/octet-stream' },
          });
        } catch (err) {
          const status = (err as { response?: { status?: number } }).response?.status;
          if (status === 413 && chunk > 128 * 1024) {
            chunk = Math.floor(chunk / 2);
            continue;
          }
          throw err;
        }
        offset += blob.size;
        onProgress(offset / file.size);
      }
      return (await axiosInstance.post<{ pack: TexturePack }>(`${e.base}/uploads/${id}/finish`)).data.pack;
    } catch (err) {
      axiosInstance.delete(`${e.base}/uploads/${id}`).catch(() => undefined);
      throw err;
    }
  },
};

export const adminApi = {
  settings: async () =>
    (
      await axiosInstance.get<{ settings: ExtensionSettings; cache_size: number }>(
        `/api/admin/extensions/${PACKAGE}/settings`,
      )
    ).data,
  save: async (settings: ExtensionSettings) =>
    (await axiosInstance.put<{ settings: ExtensionSettings }>(`/api/admin/extensions/${PACKAGE}/settings`, settings))
      .data.settings,
  clearCache: async () => axiosInstance.delete(`/api/admin/extensions/${PACKAGE}/cache`),
  eggs: async () => (await axiosInstance.get<{ eggs: AdminEgg[] }>(`/api/admin/extensions/${PACKAGE}/eggs`)).data.eggs,
  versionTypes: async () =>
    (
      await axiosInstance.get<{ types: Record<string, Record<string, McjarsType>> }>(
        `/api/admin/extensions/${PACKAGE}/version-types`,
      )
    ).data.types,
};
