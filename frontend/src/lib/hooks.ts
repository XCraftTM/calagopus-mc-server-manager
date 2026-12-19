import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useCallback } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import { useServerCan } from '@/plugins/usePermissions.ts';
import { useToast } from '@/providers/ToastProvider.tsx';
import { useServerStore } from '@/stores/server.ts';
import { useExtTranslations } from '../translations.ts';
import { api, qk } from './api.ts';
import { panelLocale } from './locale.ts';
import { isLive } from './stream.ts';
import { MODULES, type ModuleName, type PlayerAction, type PlayerPatch } from './types.ts';

export const PERMS = {
  read: 'mc-manager.players-read',
  edit: 'mc-manager.players-edit',
  inventory: 'mc-manager.players-inventory',
  moderate: 'mc-manager.players-moderate',
  notes: 'mc-manager.players-notes',
  map: 'mc-manager.map',
  plugin: 'mc-manager.plugin',
  chat: 'mc-manager.chat',
  settings: 'mc-manager.settings',
  content: 'mc-manager.content',
  configs: 'mc-manager.configs',
  worlds: 'mc-manager.worlds',
  versions: 'mc-manager.versions',
} as const;

/** Any of these lets a user read the server overview (the backend's rule). */
const OVERVIEW_PERMS = [
  PERMS.read,
  PERMS.map,
  PERMS.plugin,
  PERMS.settings,
  PERMS.worlds,
  PERMS.versions,
  PERMS.chat,
  PERMS.content,
  PERMS.configs,
];

export function useServerUuid() {
  return useServerStore((s) => s.server.uuid);
}

export function useOverview() {
  const server = useServerUuid();
  // nothing is asked (and polled) that the server would refuse anyway
  const allowed = useServerCan(OVERVIEW_PERMS, true);
  return useQuery({
    queryKey: qk(server, 'overview'),
    queryFn: () => api.overview(server),
    staleTime: 30_000,
    refetchOnWindowFocus: false,
    enabled: allowed,
  });
}

export function usePlayers() {
  const server = useServerUuid();
  const allowed = useServerCan(PERMS.read);
  return useQuery({
    queryKey: qk(server, 'players'),
    queryFn: () => api.players(server),
    enabled: allowed,
    // the live stream delivers while it runs (see lib/stream.ts)
    refetchInterval: (q) => (isLive(server, 'players') ? false : q.state.data?.plugin ? 2000 : 10000),
    refetchIntervalInBackground: false,
  });
}

export function usePlayer(uuid: string) {
  const server = useServerUuid();
  const allowed = useServerCan(PERMS.read);
  return useQuery({
    queryKey: qk(server, 'player', uuid),
    queryFn: () => api.player(server, uuid),
    enabled: allowed,
    // live data (helper plugin) every second; saved files only change on autosave
    refetchInterval: (q) => (isLive(server, `player:${uuid}`) ? false : q.state.data?.source === 'live' ? 1000 : 5000),
    refetchIntervalInBackground: false,
  });
}

/** Whether the extension serves this server and which modules the admin left on. */
export function useFeatures(serverUuid?: string) {
  const current = useServerStore((s) => s.server?.uuid);
  const server = serverUuid ?? current;
  return useQuery({
    queryKey: qk(server, 'features'),
    queryFn: () => api.features(server),
    staleTime: 60_000,
    enabled: !!server,
  });
}

/** A module is on until the server says otherwise (old panels without `/features` keep everything). */
export function useModules(): Record<ModuleName, boolean> {
  const { data } = useFeatures();
  return Object.fromEntries(MODULES.map((m) => [m, data?.modules[m] ?? true])) as Record<ModuleName, boolean>;
}

/** Permissions combined with the modules an admin switched on. */
export function useCan() {
  const mod = useModules();
  const readFiles = useServerCan('files.read-content');
  const updateFiles = useServerCan('files.update');
  const deleteFiles = useServerCan('files.delete');
  return {
    read: useServerCan(PERMS.read) && mod.players,
    edit: useServerCan(PERMS.edit) && mod.players,
    inventory: useServerCan(PERMS.inventory) && mod.inventory,
    moderate: useServerCan(PERMS.moderate) && mod.moderation,
    bulk: mod.bulk,
    notes: useServerCan(PERMS.notes) && mod.notes,
    map: useServerCan(PERMS.map) && mod.map,
    plugin: useServerCan(PERMS.plugin),
    chat: useServerCan(PERMS.chat) && mod.chat,
    settings: useServerCan(PERMS.settings),
    /** create, delete, recreate and import worlds, change a seed */
    worlds: useServerCan(PERMS.worlds),
    /** install another server version */
    versions: useServerCan(PERMS.versions),
    content: useServerCan(PERMS.content) && mod.content,
    configs: useServerCan(PERMS.configs) && readFiles && mod.configs,
    configsWrite: updateFiles,
    filesRead: readFiles,
    filesDelete: deleteFiles,
    mod,
  };
}

/** Mutations on one player with toasts and cache refresh. */
export function usePlayerMutations(uuid: string, name: string | null | undefined) {
  const server = useServerUuid();
  const client = useQueryClient();
  const { addToast } = useToast();
  const { t } = useExtTranslations();

  const refresh = useCallback(() => {
    client.invalidateQueries({ queryKey: qk(server, 'player', uuid) });
    client.invalidateQueries({ queryKey: qk(server, 'players') });
  }, [client, server, uuid]);

  const done = useCallback(
    (channel: string) => {
      const key =
        channel === 'plugin' ? 'toast.appliedLive' : channel === 'file' ? 'toast.appliedFile' : 'toast.appliedConsole';
      addToast(t(key as 'toast.appliedLive', {}), 'success');
      refresh();
    },
    [addToast, t, refresh],
  );

  const fail = useCallback(
    (e: unknown) => {
      addToast(httpErrorToHuman(e), 'error');
      refresh();
      throw e;
    },
    [addToast, refresh],
  );

  return {
    refresh,
    update: (patch: PlayerPatch) =>
      api
        .updatePlayer(server, uuid, name, patch)
        .then((r) => done(r.channel))
        .catch(fail),
    action: (action: PlayerAction) =>
      api
        .action(server, uuid, name, action)
        .then((r) => done(r.channel))
        .catch(fail),
  };
}

export function relativeTime(ms: number | null | undefined, locale?: string) {
  if (!ms || !Number.isFinite(ms)) return '—';
  const diff = (ms - Date.now()) / 1000;
  const abs = Math.abs(diff);
  let rtf: Intl.RelativeTimeFormat;
  try {
    rtf = new Intl.RelativeTimeFormat(locale ?? panelLocale(), { numeric: 'auto' });
  } catch {
    rtf = new Intl.RelativeTimeFormat('en', { numeric: 'auto' });
  }
  if (abs < 60) return rtf.format(Math.round(diff), 'second');
  if (abs < 3600) return rtf.format(Math.round(diff / 60), 'minute');
  if (abs < 86400) return rtf.format(Math.round(diff / 3600), 'hour');
  if (abs < 86400 * 30) return rtf.format(Math.round(diff / 86400), 'day');
  if (abs < 86400 * 365) return rtf.format(Math.round(diff / 86400 / 30), 'month');
  return rtf.format(Math.round(diff / 86400 / 365), 'year');
}

/**
 * When the player was last seen: the latest of their last login, the panel seeing them online and
 * (on their page) the game's own logout time; the player file's last save when none is known.
 */
export function lastSeen(
  p: { last_played: number | null; last_online: number | null; last_seen: number | null },
  logout?: number | null,
) {
  const known = [p.last_played, p.last_online, logout].filter((v): v is number => !!v);
  return known.length > 0 ? Math.max(...known) : p.last_seen;
}

export function formatDuration(ms: number) {
  const s = Math.floor(ms / 1000);
  const d = Math.floor(s / 86400),
    h = Math.floor((s % 86400) / 3600),
    m = Math.floor((s % 3600) / 60);
  if (d > 0) return `${d}d ${h}h`;
  if (h > 0) return `${h}h ${m}m`;
  if (m > 0) return `${m}m ${s % 60}s`;
  return `${s}s`;
}

/** Heuristic for the sidebar: does this server run Minecraft: Java Edition? */
export function isMinecraftServer(
  server: { egg?: { name?: string; features?: string[] }; startup?: string; image?: string } | null | undefined,
) {
  if (!server?.egg) return false;
  const features = server.egg.features ?? [];
  if (features.some((f) => ['eula', 'java_version', 'minecraft', 'mc_version'].includes(f.toLowerCase()))) return true;
  const name = server.egg.name ?? '';
  if (
    /minecraft|paper|spigot|bukkit|purpur|folia|velocity|bungee|waterfall|fabric|forge|neoforge|quilt|sponge|pufferfish|mohist|arclight|leaf|vanilla|pumpkin/i.test(
      name,
    )
  )
    return true;
  if (/pumpkin/i.test(server.startup ?? '')) return true;
  return /\.jar\b/.test(server.startup ?? '') && /java/i.test(`${server.startup} ${server.image}`);
}
