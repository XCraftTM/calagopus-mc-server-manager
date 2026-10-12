import { skinUrl } from '../lib/api.ts';
import { getModel, idPath } from '../lib/gameData.ts';
import { hasHat, loadAsset, loadImage, makeCanvas, tintCanvas } from '../lib/textures.ts';
import type { BlockElement, ItemView, ResolvedModel } from '../lib/types.ts';
import { entityBox, renderBlock } from './block.ts';

export const EFFECT_COLORS: Record<string, number> = {
  speed: 0x33ebff,
  slowness: 0x8bafe0,
  haste: 0xd9c043,
  mining_fatigue: 0x4a4217,
  strength: 0xffc700,
  instant_health: 0xf82423,
  instant_damage: 0xa9656a,
  jump_boost: 0xfdff84,
  nausea: 0x551d4a,
  regeneration: 0xcd5cab,
  resistance: 0x9146f0,
  fire_resistance: 0xff9900,
  water_breathing: 0x98dac0,
  invisibility: 0xf6f6f6,
  blindness: 0x1f1f23,
  night_vision: 0xc2ff66,
  hunger: 0x587653,
  weakness: 0x484d48,
  poison: 0x87a363,
  wither: 0x736156,
  health_boost: 0xf87d23,
  absorption: 0x2552a5,
  saturation: 0xf82423,
  glowing: 0x94a061,
  levitation: 0xceffff,
  luck: 0x59c106,
  unluck: 0xc0a44d,
  slow_falling: 0xf3cfb9,
  conduit_power: 0x1dc2d1,
  dolphins_grace: 0x88a3be,
  bad_omen: 0x0b6138,
  hero_of_the_village: 0x44ff44,
  darkness: 0x292721,
  trial_omen: 0x16a6a6,
  raid_omen: 0xde4058,
  wind_charged: 0xbdc9ff,
  weaving: 0x78695a,
  oozing: 0x99ffa3,
  infested: 0x8c9b8c,
};

const POTION_EFFECT: Record<string, string[]> = {
  swiftness: ['speed'],
  leaping: ['jump_boost'],
  healing: ['instant_health'],
  harming: ['instant_damage'],
  turtle_master: ['slowness', 'resistance'],
};

export const WATER_COLOR = 0x385dc6;

/** Effects of a base potion id (long_/strong_ variants included). */
export function potionEffects(potion: string | null | undefined): string[] {
  if (!potion) return [];
  const base = idPath(potion).replace(/^(long|strong)_/, '');
  if (['water', 'mundane', 'thick', 'awkward', 'empty'].includes(base)) return [];
  return POTION_EFFECT[base] ?? [base];
}

export function potionColor(item: Pick<ItemView, 'potion'>): number {
  const p = item.potion;
  if (!p) return WATER_COLOR;
  if (p.custom_color !== null && p.custom_color !== undefined) return p.custom_color & 0xffffff;
  const ids = [...potionEffects(p.potion), ...p.effects.map((e) => idPath(e.id))];
  const colors = ids.map((id) => EFFECT_COLORS[id]).filter((c) => c !== undefined);
  if (colors.length === 0) return WATER_COLOR;
  let r = 0,
    g = 0,
    b = 0;
  for (const c of colors) {
    r += (c >> 16) & 255;
    g += (c >> 8) & 255;
    b += c & 255;
  }
  return (
    ((Math.round(r / colors.length) << 16) | (Math.round(g / colors.length) << 8) | Math.round(b / colors.length)) >>> 0
  );
}

export type IconInput = Pick<ItemView, 'id' | 'dyed_color' | 'potion' | 'trim' | 'profile_name' | 'profile_texture'>;

const icons = new Map<string, Promise<string | null>>();

export function iconKey(server: string, item: IconInput, size: number) {
  return [
    server,
    item.id,
    size,
    item.dyed_color ?? '',
    item.potion ? potionColor(item) : '',
    item.trim?.material ?? '',
    item.profile_texture ?? '',
  ].join('|');
}

function tintFor(model: ResolvedModel, item: IconInput) {
  return (index: number): number | null => {
    const t = model.tints[index];
    if (!t) return null;
    switch (t.kind) {
      case 'dye':
        return item.dyed_color ?? t.color;
      case 'potion':
        return item.potion ? potionColor(item) : t.color;
      default:
        return t.color >= 0 ? t.color : null;
    }
  };
}

async function texturesFor(server: string, elements: BlockElement[]) {
  const paths = new Set<string>();
  for (const e of elements) for (const f of Object.values(e.faces)) if (f?.texture) paths.add(f.texture);
  const map = new Map<string, HTMLImageElement>();
  await Promise.all(
    [...paths].map(async (p) => {
      const img = p.startsWith('http') || p.startsWith('/api/') ? await loadImage(p) : await loadAsset(server, p);
      if (img) map.set(p, img);
    }),
  );
  return map;
}

const BLOCK_GUI = { rotation: [30, 225, 0], translation: [0, 0, 0], scale: [0.625, 0.625, 0.625] };
const HEAD_GUI = { rotation: [30, 225, 0], translation: [0, 3, 0], scale: [1, 1, 1] };

function specialElements(
  model: ResolvedModel,
  item: IconInput,
  server: string,
): { elements: BlockElement[]; gui: typeof BLOCK_GUI } | null {
  const tex = model.special_texture;
  switch (model.special) {
    case 'shulker_box': {
      if (!tex) return null;
      // vanilla shulker model: base 16x8x16 (uv 0,28), lid 16x12x16 (uv 0,0) on a 64x64 texture
      return {
        elements: [
          entityBox([0, 0, 0], [16, 8, 16], tex, 0, 28, 64),
          entityBox([0, 4, 0], [16, 16, 16], tex, 0, 0, 64),
        ],
        gui: BLOCK_GUI,
      };
    }
    case 'chest': {
      if (!tex) return null;
      return {
        elements: [
          entityBox([1, 0, 1], [15, 10, 15], tex, 0, 19, 64),
          entityBox([1, 9, 1], [15, 14, 15], tex, 0, 0, 64),
          entityBox([7, 7, 0], [9, 11, 1], tex, 0, 0, 64, [2, 4, 1]),
        ],
        gui: BLOCK_GUI,
      };
    }
    case 'head':
    case 'player_head': {
      const texture =
        model.special === 'player_head' && (item.profile_texture || item.profile_name)
          ? skinUrl(server, '00000000-0000-0000-0000-000000000000', item.profile_name, item.profile_texture)
          : tex;
      if (!texture) return null;
      return {
        elements: [
          entityBox([4, 0, 4], [12, 8, 12], texture, 0, 0, 64),
          entityBox([3.5, -0.5, 3.5], [12.5, 8.5, 12.5], texture, 32, 0, 64, [8, 8, 8]),
        ],
        gui: HEAD_GUI,
      };
    }
    default:
      return null;
  }
}

async function render(server: string, item: IconInput, size: number): Promise<string | null> {
  let model = await getModel(server, item.id, item.trim?.material ?? null);
  if (!model) return null;

  if (model.kind === 'special') {
    const special = specialElements(model, item, server);
    if (special) {
      const textures = await texturesFor(server, special.elements);
      // legacy 64×32 skins with an opaque hat layer: the game ignores the hat
      const skin = [...textures.values()][0];
      if (model.special?.endsWith('head') && skin && skin.naturalHeight * 2 === skin.naturalWidth && !hasHat(skin)) {
        special.elements = special.elements.slice(0, 1);
      }
      if (textures.size > 0)
        return renderBlock(
          { elements: special.elements, gui: special.gui, textures, tint: () => null },
          size,
        ).toDataURL();
    }
    // fall back to the base model's particle texture
    model = {
      ...model,
      kind: model.elements.length ? 'block' : 'flat',
      layers: model.layers.length ? model.layers : model.particle ? [model.particle] : [],
    };
  }

  if (model.kind === 'block') {
    const textures = await texturesFor(server, model.elements);
    return renderBlock(
      { elements: model.elements, gui: model.gui ?? BLOCK_GUI, textures, tint: tintFor(model, item) },
      size,
    ).toDataURL();
  }

  if (model.layers.length === 0) return null;
  const { canvas, ctx } = makeCanvas(size, size);
  const tint = tintFor(model, item);
  for (const [i, layer] of model.layers.entries()) {
    const img = await loadAsset(server, layer);
    if (!img) continue;
    const frame = Math.min(img.naturalWidth, img.naturalHeight);
    const { canvas: tmp, ctx: tctx } = makeCanvas(size, size);
    tctx.drawImage(img, 0, 0, img.naturalWidth, frame, 0, 0, size, size);
    tintCanvas(tmp, tint(i));
    ctx.drawImage(tmp, 0, 0);
  }
  return canvas.toDataURL();
}

/** Data URL of an item's inventory icon (cached). */
export function itemIcon(server: string, item: IconInput, size = 64): Promise<string | null> {
  const key = iconKey(server, item, size);
  let p = icons.get(key);
  if (!p) {
    p = render(server, item, size).catch(() => null);
    icons.set(key, p);
  }
  return p;
}
