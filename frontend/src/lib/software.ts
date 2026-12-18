import type { McjarsType } from './types.ts';

export type SoftwareTag =
  | 'official'
  | 'performance'
  | 'multithreaded'
  | 'configurable'
  | 'gameplay'
  | 'lightweight'
  | 'technical'
  | 'slime'
  | 'legacy'
  | 'modern';

/** What mcjars.app doesn't say about a software: what it is a fork of and what it is known for. */
const SOFTWARE: Record<string, { fork?: string; tags?: SoftwareTag[] }> = {
  VANILLA: { tags: ['official'] },
  PAPER: { fork: 'Spigot', tags: ['performance'] },
  FABRIC: { tags: ['lightweight'] },
  FORGE: {},
  NEOFORGE: { fork: 'Forge', tags: ['modern'] },
  VELOCITY: { tags: ['modern', 'performance'] },
  PURPUR: { fork: 'Paper', tags: ['configurable', 'gameplay'] },
  PUFFERFISH: { fork: 'Paper', tags: ['performance'] },
  FOLIA: { fork: 'Paper', tags: ['multithreaded'] },
  SPONGE: {},
  SPIGOT: { fork: 'CraftBukkit' },
  BUNGEECORD: {},
  WATERFALL: { fork: 'BungeeCord' },
  QUILT: { fork: 'Fabric' },
  VELOCITY_CTD: { fork: 'Velocity', tags: ['performance'] },
  CANVAS: { fork: 'Folia', tags: ['multithreaded', 'performance'] },
  ARCLIGHT: {},
  MOHIST: { fork: 'Forge' },
  YOUER: { fork: 'NeoForge' },
  MAGMA: { fork: 'NeoForge' },
  DIVINEMC: { fork: 'Purpur', tags: ['performance', 'multithreaded'] },
  LEAF: { fork: 'Gale', tags: ['performance'] },
  LEAVES: { fork: 'Paper', tags: ['technical'] },
  ASPAPER: { fork: 'Paper', tags: ['slime'] },
  LEGACYFABRIC: { fork: 'Fabric', tags: ['legacy'] },
  PLUTO: { fork: 'Pufferfish', tags: ['performance'] },
  LOOHPLIMBO: { tags: ['lightweight'] },
  NANOLIMBO: { tags: ['lightweight'] },
  PUMPKIN: { tags: ['performance', 'multithreaded'] },
};

// Sponge is listed as modded, but runs Sponge plugins
const LOADERS = new Set(['fabric', 'forge', 'neoforge', 'quilt']);
const NAMES: Record<string, string> = {
  fabric: 'Fabric',
  forge: 'Forge',
  neoforge: 'NeoForge',
  quilt: 'Quilt',
  sponge: 'Sponge',
  paper: 'Paper',
  purpur: 'Purpur',
  spigot: 'Spigot',
  folia: 'Folia',
  velocity: 'Velocity',
  bungeecord: 'BungeeCord',
  pumpkin: 'Pumpkin',
};

export interface SoftwareInfo {
  /** `proxy`, `limbo` or `server`. */
  role: 'proxy' | 'limbo' | 'server';
  /** The mod loaders whose mods it runs. */
  mods: string[];
  /** The plugin APIs whose plugins it runs. */
  plugins: string[];
  fork?: string;
  tags: SoftwareTag[];
}

export function softwareInfo(id: string, type: McjarsType): SoftwareInfo {
  const categories = type.categories ?? [];
  const compatibility = type.compatibility ?? [];
  const name = (c: string) => NAMES[c] ?? c;
  const extra = SOFTWARE[id.toUpperCase()] ?? {};
  const loaders = categories.includes('modded') ? compatibility.filter((c) => LOADERS.has(c)) : [];
  const apis = compatibility.filter((c) => !LOADERS.has(c));
  return {
    role: categories.includes('proxy') ? 'proxy' : categories.includes('limbo') ? 'limbo' : 'server',
    mods: loaders.map(name),
    plugins: categories.includes('plugins') || (categories.includes('modded') && !loaders.length) ? apis.map(name) : [],
    fork: extra.fork,
    tags: extra.tags ?? [],
  };
}

/** mcjars.app dates, with or without a zone (then UTC). */
export function mcjarsTime(date: string | null | undefined) {
  if (!date) return null;
  const ms = Date.parse(/[zZ]|[+-]\d\d:?\d\d$/.test(date) ? date : `${date}Z`);
  return Number.isNaN(ms) ? null : ms;
}
