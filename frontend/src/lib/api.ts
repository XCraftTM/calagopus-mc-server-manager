import { axiosInstance } from '@/api/axios.ts';
import type {
  Advancements,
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
  ResolvedModel,
  Stats,
} from './types.ts';

export const PACKAGE = 'dev.xcrafttm.mcmanager';

/** React-query key prefix for everything this extension caches. */
export const qk = (...parts: unknown[]) => ['extensions', PACKAGE, ...parts];

export const base = (server: string) => `/api/client/servers/${server}/extensions/${PACKAGE}`;

export const assetUrl = (server: string, path: string) =>
  `${base(server)}/assets/file?path=${encodeURIComponent(path)}`;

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
  json: async <T>(server: string, path: string) => (await axiosInstance.get<T>(assetUrl(server, path))).data,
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
