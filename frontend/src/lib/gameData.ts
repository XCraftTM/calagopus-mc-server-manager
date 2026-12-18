import { useQuery } from '@tanstack/react-query';
import { useCallback, useMemo } from 'react';
import { useServerStore } from '@/stores/server.ts';
import { api, getAssetVersion, qk } from './api.ts';
import type { Holder } from './holder.ts';
import { flatten } from './text.ts';
import { knownAssets, seedAssets } from './textures.ts';
import type { ItemView, ModelState, ResolvedModel } from './types.ts';

export type Lang = Record<string, string>;

/** The game's own English strings (item, block, enchantment, effect, advancement names). */
export function useGameLang() {
  const server = useServerStore((s) => s.server.uuid);
  const { data: custom } = useQuery({
    queryKey: qk(server, 'enchantments'),
    queryFn: () => api.enchantments(server),
    staleTime: 300_000,
    retry: 1,
    refetchOnWindowFocus: false,
  });
  const { data } = useQuery({
    queryKey: qk(server, 'lang', getAssetVersion()),
    // the game's strings merged with every mod's and texture pack's
    queryFn: () => api.lang(server),
    staleTime: Infinity,
    gcTime: Infinity,
    retry: 1,
    refetchOnWindowFocus: false,
  });
  // enchantments of datapacks, plugins and mods under the keys the game would use
  return useMemo(() => {
    if (!data) return null;
    if (!custom?.length) return data;
    const merged: Lang = { ...data };
    for (const e of custom) {
      const [ns, path] = e.id.includes(':') ? e.id.split(':', 2) : ['minecraft', e.id];
      const key = `enchantment.${ns}.${path}`;
      if (merged[key]) continue;
      const name = e.name
        ? flatten(e.name, data)
            .map((x) => x.text)
            .join('')
            .trim()
        : '';
      merged[key] = name || titleCase(path);
    }
    return merged;
  }, [data, custom]);
}

const titleCase = (s: string) =>
  s
    .split(/[_/]/)
    .filter(Boolean)
    .map((w) => w.charAt(0).toUpperCase() + w.slice(1))
    .join(' ');

export function idPath(id: string) {
  const i = id.indexOf(':');
  return i === -1 ? id : id.slice(i + 1);
}

/** Display name of an item id, e.g. `minecraft:diamond_sword` → "Diamond Sword". */
/**
 * The game's strings without the merged enchantments: cheap enough for every slot (item names for
 * screen readers).
 */
export function useGameStrings(): Lang | null {
  const server = useServerStore((s) => s.server.uuid);
  return (
    useQuery({
      queryKey: qk(server, 'lang', getAssetVersion()),
      queryFn: () => api.lang(server),
      staleTime: Infinity,
      gcTime: Infinity,
      retry: 1,
      refetchOnWindowFocus: false,
    }).data ?? null
  );
}

/** What a screen reader says for an item: its custom name or the game's name, and the count. */
export function itemLabel(lang: Lang | null, item: Pick<ItemView, 'id' | 'count' | 'name'>) {
  const custom = item.name
    ? flatten(item.name, lang)
        .map((s) => s.text)
        .join('')
        .trim()
    : '';
  const name = custom || itemName(lang, item.id);
  return item.count > 1 ? `${name} ×${item.count}` : name;
}

export function itemName(lang: Lang | null, id: string) {
  const [ns, path] = id.includes(':') ? id.split(':', 2) : ['minecraft', id];
  return lang?.[`item.${ns}.${path}`] ?? lang?.[`block.${ns}.${path}`] ?? titleCase(path);
}

export function enchantName(lang: Lang | null, id: string) {
  const [ns, path] = id.includes(':') ? id.split(':', 2) : ['minecraft', id];
  return lang?.[`enchantment.${ns}.${path}`] ?? titleCase(path);
}

export function effectName(lang: Lang | null, id: string) {
  const [ns, path] = id.includes(':') ? id.split(':', 2) : ['minecraft', id];
  return lang?.[`effect.${ns}.${path}`] ?? titleCase(path);
}

export function entityName(lang: Lang | null, id: string) {
  const [ns, path] = id.includes(':') ? id.split(':', 2) : ['minecraft', id];
  return lang?.[`entity.${ns}.${path}`] ?? titleCase(path);
}

export function statName(lang: Lang | null, id: string) {
  const [ns, path] = id.includes(':') ? id.split(':', 2) : ['minecraft', id];
  return lang?.[`stat.${ns}.${path}`] ?? titleCase(path);
}

export function dimensionName(lang: Lang | null, id: string) {
  const [ns, path] = id.includes(':') ? id.split(':', 2) : ['minecraft', id];
  if (ns === 'bukkit') return path;
  return lang?.[`dimension.${ns}.${path}`] ?? lang?.[`flat_world_preset.${ns}.${path}`] ?? titleCase(path);
}

const ROMAN = ['I', 'II', 'III', 'IV', 'V', 'VI', 'VII', 'VIII', 'IX', 'X'];
export const roman = (n: number) => (n >= 1 && n <= 10 ? ROMAN[n - 1] : String(n));

export function useLangFns() {
  const lang = useGameLang();
  return {
    lang,
    item: useCallback((id: string) => itemName(lang, id), [lang]),
    enchant: useCallback((id: string) => enchantName(lang, id), [lang]),
    effect: useCallback((id: string) => effectName(lang, id), [lang]),
    entity: useCallback((id: string) => entityName(lang, id), [lang]),
    stat: useCallback((id: string) => statName(lang, id), [lang]),
    dimension: useCallback((id: string) => dimensionName(lang, id), [lang]),
  };
}

// ---------------------------------------------------------------- item models (batched)

type Pending = {
  key: string;
  id: string;
  trim: string | null;
  state: ModelState | null;
  item: string | null;
  holder: Holder | null;
  context: string;
  resolve: (m: ResolvedModel | null) => void;
};

const modelCache = new Map<string, Promise<ResolvedModel | null>>();

/** Models come from the viewer's texture packs too: forget them when the packs change. */
export function clearModelCache() {
  modelCache.clear();
}
const queues = new Map<string, Pending[]>();
const timers = new Map<string, number>();

/** One model per item model, trim and stack state (custom model data, damage, …). */
export const modelKey = (
  id: string,
  trim?: string | null,
  state?: ModelState | null,
  holder?: Holder | null,
  context = 'gui',
) =>
  [
    id,
    trim ?? '',
    state ? JSON.stringify(state) : '',
    holder ? JSON.stringify(holder) : '',
    context === 'gui' ? '' : context,
  ]
    .join('|')
    .replace(/\|+$/, '');

function flush(server: string) {
  const batch = queues.get(server) ?? [];
  queues.delete(server);
  timers.delete(server);
  if (batch.length === 0) return;
  const unique = new Map<
    string,
    {
      id: string;
      trim: string | null;
      state?: ModelState;
      key: string;
      item?: string;
      holder?: Holder;
      context?: string;
    }
  >();
  for (const p of batch)
    unique.set(p.key, {
      id: p.id,
      trim: p.trim,
      key: p.key,
      ...(p.state ? { state: p.state } : {}),
      ...(p.item && p.item !== p.id ? { item: p.item } : {}),
      ...(p.holder ? { holder: p.holder } : {}),
      ...(p.context !== 'gui' ? { context: p.context } : {}),
    });
  api
    .models(server, [...unique.values()], knownAssets(server))
    .then(({ models, files }) => {
      // the textures came along: drawing needs no second round trip
      if (files) seedAssets(server, files);
      for (const p of batch) p.resolve(models[p.key] ?? null);
    })
    .catch(() => {
      for (const p of batch) {
        modelCache.delete(`${server}|${p.key}`);
        p.resolve(null);
      }
    });
}

/** Resolves an item model; requests made in the same tick are sent as one batch. */
export function getModel(
  server: string,
  id: string,
  trim: string | null = null,
  state: ModelState | null = null,
  item: string | null = null,
  holder: Holder | null = null,
  context = 'gui',
): Promise<ResolvedModel | null> {
  const key = modelKey(id, trim, state, holder, context);
  const cacheKey = `${server}|${key}`;
  let p = modelCache.get(cacheKey);
  if (!p) {
    p = new Promise((resolve) => {
      const q = queues.get(server) ?? [];
      q.push({ key, id, trim, state, item, holder, context, resolve });
      queues.set(server, q);
      if (!timers.has(server))
        timers.set(
          server,
          window.setTimeout(() => flush(server), 16),
        );
    });
    modelCache.set(cacheKey, p);
    if (modelCache.size > 2048) {
      const oldest = modelCache.keys().next().value;
      if (oldest !== undefined) modelCache.delete(oldest);
    }
  }
  return p;
}

// ---------------------------------------------------------------- durability defaults

const TIER: Record<string, number> = {
  wooden: 59,
  stone: 131,
  iron: 250,
  golden: 32,
  diamond: 1561,
  netherite: 2031,
  copper: 190,
};
const ARMOR: Record<string, [number, number, number, number]> = {
  leather: [55, 80, 75, 65],
  chainmail: [165, 240, 225, 195],
  iron: [165, 240, 225, 195],
  golden: [77, 112, 105, 91],
  diamond: [363, 528, 495, 429],
  netherite: [407, 592, 555, 481],
  copper: [121, 176, 165, 143],
};
const SINGLE: Record<string, number> = {
  turtle_helmet: 275,
  elytra: 432,
  trident: 250,
  bow: 384,
  crossbow: 465,
  fishing_rod: 64,
  shears: 238,
  flint_and_steel: 64,
  shield: 336,
  carrot_on_a_stick: 25,
  warped_fungus_on_a_stick: 100,
  mace: 500,
  brush: 64,
  wolf_armor: 64,
};

/** Max durability for vanilla items (used when the item doesn't carry `max_damage`). */
export function defaultMaxDamage(id: string): number | null {
  const path = idPath(id);
  if (SINGLE[path]) return SINGLE[path];
  const m = path.match(/^(\w+?)_(sword|pickaxe|axe|shovel|hoe|spear)$/);
  if (m && TIER[m[1]]) return TIER[m[1]];
  const a = path.match(/^(\w+?)_(helmet|chestplate|leggings|boots)$/);
  if (a && ARMOR[a[1]]) return ARMOR[a[1]][['helmet', 'chestplate', 'leggings', 'boots'].indexOf(a[2])];
  return null;
}

export const isStackable = (id: string) =>
  defaultMaxDamage(id) === null &&
  !/(potion|_bucket$|shulker_box$|^minecraft:(cake|saddle|totem_of_undying|bundle)$|_bundle$|_boat$|minecart|_banner_pattern|music_disc|written_book|enchanted_book|_bed$)/.test(
    id,
  );
