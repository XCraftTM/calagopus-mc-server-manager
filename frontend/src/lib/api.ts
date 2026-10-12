import { axiosInstance } from '@/api/axios.ts';
import type {
  Advancements,
  ChatHistory,
  ExtensionSettings,
  HistoryEvent,
  InventoryOp,
  MapIndex,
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
  Stats,
  TextComponentObject,
  TexturePack,
  TexturePackLimits,
  TexturePackList,
  TexturePackPreferences,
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

export const api = {
  overview: async (server: string, refresh = false) =>
    (await axiosInstance.get<Overview>(`${base(server)}/overview`, { params: refresh ? { refresh: true } : {} })).data,
  installPlugin: async (server: string) =>
    (await axiosInstance.post<{ file: string }>(`${base(server)}/plugin/install`)).data,
  players: async (server: string) => (await axiosInstance.get<PlayerList>(`${base(server)}/players`)).data,
  player: async (server: string, uuid: string) =>
    (await axiosInstance.get<PlayerDetail>(`${base(server)}/players/${uuid}`)).data,
  updatePlayer: async (server: string, uuid: string, name: string | null | undefined, patch: PlayerPatch) =>
    (await axiosInstance.patch<{ channel: string }>(`${base(server)}/players/${uuid}`, patch, nameParam(name))).data,
  inventory: async (server: string, uuid: string, name: string | null | undefined, ops: InventoryOp[]) =>
    (
      await axiosInstance.post<{ channel: string }>(
        `${base(server)}/players/${uuid}/inventory`,
        { ops },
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
  models: async (server: string, items: { id: string; trim?: string | null }[]) =>
    (await axiosInstance.post<{ models: Record<string, ResolvedModel> }>(`${base(server)}/assets/models`, { items }))
      .data.models,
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
  quickSettings: async (server: string) =>
    (await axiosInstance.get<QuickSettings>(`${base(server)}/quick-settings`)).data,
  saveQuickSettings: async (
    server: string,
    patch: { properties: Record<string, string>; game_rules: Record<string, string> },
  ) => (await axiosInstance.put<QuickResult>(`${base(server)}/quick-settings`, patch)).data,
  json: async <T>(server: string, path: string) => (await axiosInstance.get<T>(assetUrl(server, path))).data,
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
};
