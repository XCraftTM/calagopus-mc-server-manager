import { skinUrl } from '../lib/api.ts';
import { getModel, idPath } from '../lib/gameData.ts';
import type { Holder } from '../lib/holder.ts';
import { hasHat, loadAsset, loadImage, makeCanvas, tintCanvas } from '../lib/textures.ts';
import type { BlockElement, DisplayTransform, ItemView, ResolvedModel } from '../lib/types.ts';
import { entityBox, renderBlock } from './block.ts';
import {
  asItem,
  bannerElements,
  bedElements,
  chestElements,
  copperGolemElements,
  DYE_COLORS,
  dragonHeadElements,
  HALF_TURN,
  potElements,
  shieldElements,
  shieldHandElements,
  tridentElements,
} from './special.ts';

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

/** Whether the game draws the enchantment glint on an item. */
export function hasGlint(item: Pick<ItemView, 'glint' | 'enchantments' | 'stored_enchantments' | 'id'>) {
  if (item.glint !== null && item.glint !== undefined) return item.glint;
  return (
    item.enchantments.length > 0 ||
    item.stored_enchantments.length > 0 ||
    /:(enchanted_golden_apple|experience_bottle|nether_star|end_crystal|written_book|debug_stick|enchanted_book)$/.test(
      item.id,
    )
  );
}

export type IconInput = Pick<ItemView, 'id' | 'dyed_color' | 'potion' | 'trim' | 'profile_name' | 'profile_texture'> &
  Partial<Pick<ItemView, 'extra' | 'model_state'>>;

const POT_SIDE = 'assets/minecraft/textures/entity/decorated_pot/decorated_pot_side.png';

/** The model an item shows: its `item_model` component (custom items of plugins and packs) or its id. */
export function modelId(item: IconInput): string {
  const m = /^"?([a-z0-9_.-]+:[a-z0-9_./-]+)"?$/.exec((item.extra?.['minecraft:item_model'] ?? '').trim());
  return m ? m[1] : item.id;
}

/** Side textures of a decorated pot (back, left, right, front) from its sherds. */
/**
 * A banner's layers: its base colour (from the item id), then its patterns
 * (`banner_patterns`: `[{pattern: "minecraft:creeper", color: "lime"}, …]`).
 */
export function bannerLayers(item: IconInput): { texture: string; tint: number }[] {
  const base = idPath(item.id).replace(/_banner$/, '');
  const dir = 'assets/minecraft/textures/entity/banner';
  const layers = [{ texture: `${dir}/base.png`, tint: DYE_COLORS[base] ?? DYE_COLORS.white }];
  const raw = item.extra?.['minecraft:banner_patterns'] ?? '';
  for (const entry of raw.match(/\{[^{}]*\}/g) ?? []) {
    const pattern = /pattern\s*:\s*"?(?:minecraft:)?([a-z0-9_./-]+)"?/.exec(entry)?.[1];
    const color = /color\s*:\s*"?([a-z_]+)"?/.exec(entry)?.[1];
    if (pattern && color) layers.push({ texture: `${dir}/${pattern}.png`, tint: DYE_COLORS[color] ?? 0xffffff });
  }
  return layers;
}

export function potSides(item: IconInput): string[] {
  const component = item.extra?.['minecraft:pot_decorations'];
  // before 1.20.5: BlockEntityTag:{sherds:[...]}
  const list = component ?? /sherds\s*:\s*\[([^\]]*)\]/.exec(item.extra?.BlockEntityTag ?? '')?.[1] ?? '';
  const ids = list.match(/[a-z0-9_.-]+:[a-z0-9_./-]+|[a-z0-9_./-]+/g) ?? [];
  return [0, 1, 2, 3].map((i) => {
    const id = ids[i];
    if (!id?.endsWith('_pottery_sherd')) return POT_SIDE;
    const [ns, path] = id.includes(':') ? id.split(':') : ['minecraft', id];
    return `assets/${ns}/textures/entity/decorated_pot/${path.replace(/_sherd$/, '_pattern')}.png`;
  });
}

const icons = new Map<string, Promise<string | null>>();

/** Forget rendered icons (after the viewer's texture packs changed). */
export function clearIconCache() {
  icons.clear();
}

export function iconKey(server: string, item: IconInput, size: number) {
  return [
    server,
    modelId(item),
    size,
    item.dyed_color ?? '',
    item.potion ? potionColor(item) : '',
    item.trim?.material ?? '',
    item.profile_texture ?? '',
    idPath(item.id) === 'decorated_pot' ? potSides(item).join(',') : '',
    item.extra?.['minecraft:banner_patterns'] ?? '',
    item.model_state ? JSON.stringify(item.model_state) : '',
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
const HEAD_GUI = { rotation: [30, 45, 0], translation: [0, 3, 0], scale: [1, 1, 1] };
const DRAGON_GUI = { rotation: [30, 45, 0], translation: [-2, 2, 0], scale: [0.6, 0.6, 0.6] };
const SHIELD_GUI = { rotation: [15, -25, -5], translation: [2, 3, 0], scale: [0.65, 0.65, 0.65] };
const CHEST_GUI = { rotation: [30, 45, 0], translation: [0, 0, 0], scale: [0.625, 0.625, 0.625] };
const POT_GUI = { rotation: [30, 45, 0], translation: [0, 0, 0], scale: [0.6, 0.6, 0.6] };
const BANNER_GUI = { rotation: [30, 20, 0], translation: [0, -3.25, 0], scale: [0.5325, 0.5325, 0.5325] };
/** Statues are turned upright in their elements already, so without the game's 180° about z. */
const STATUE_GUI = { rotation: [30, 45, 0], translation: [0, 0, 0], scale: [0.55, 0.55, 0.55] };
const BED_GUI = { rotation: [30, 340, 0], translation: [2, 3, 0], scale: [0.5325, 0.5325, 0.5325] };

function specialElements(
  model: ResolvedModel,
  item: IconInput,
  server: string,
): {
  elements: BlockElement[];
  gui: { rotation?: number[]; translation?: number[]; scale?: number[] };
  /** a more specific kind than the model's (dragon heads among heads) */
  kind?: string;
  /** see BlockRenderInput.fit */
  fit?: number;
  tint?: (index: number) => number | null;
} | null {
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
        gui: model.gui ?? BLOCK_GUI,
      };
    }
    case 'shield': {
      if (!tex) return null;
      return { elements: shieldElements(tex), gui: model.gui ? { ...BLOCK_GUI, ...model.gui } : SHIELD_GUI };
    }
    case 'bed': {
      if (!tex) return null;
      // same placement as the 26.3+ bed block models, so the same view
      // built like the 26.3+ bed block models (head first, foot one block further), so shown with
      // their display transform rather than the older items' (which turn their parts instead)
      return { elements: bedElements(tex), gui: BED_GUI };
    }
    case 'chest': {
      if (!tex) return null;
      return { elements: chestElements(tex), gui: model.gui ?? CHEST_GUI };
    }
    case 'banner': {
      if (!tex) return null;
      const layers = bannerLayers(item);
      return {
        elements: bannerElements(tex, layers),
        gui: model.gui ?? BANNER_GUI,
        tint: (i) => layers[i]?.tint ?? null,
      };
    }
    case 'copper_golem_statue': {
      if (!tex) return null;
      return { elements: copperGolemElements(tex), gui: STATUE_GUI, fit: 0.8 };
    }
    case 'decorated_pot': {
      if (!tex) return null;
      return { elements: potElements(tex, potSides(item)), gui: model.gui ?? POT_GUI };
    }
    case 'head':
    case 'player_head': {
      // the dragon head is its own model (its item model's particle texture is soul sand)
      if (tex?.includes('/enderdragon/'))
        // the snout reaches out of the block: centred in the slot instead of the game's offset
        return { elements: dragonHeadElements(tex), gui: model.gui ?? DRAGON_GUI, kind: 'dragon_head', fit: 0.75 };
      const texture =
        model.special === 'player_head' && (item.profile_texture || item.profile_name)
          ? skinUrl(server, '00000000-0000-0000-0000-000000000000', item.profile_name, item.profile_texture)
          : tex;
      if (!texture) return null;
      return {
        elements: asItem([
          entityBox([4, 0, 4], [12, 8, 12], texture, 0, 0, 64),
          entityBox([3.5, -0.5, 3.5], [12.5, 8.5, 12.5], texture, 32, 0, 64, [8, 8, 8]),
        ]),
        gui: model.gui ?? HEAD_GUI,
      };
    }
    default:
      return null;
  }
}

export interface ItemGeometry {
  kind: 'flat' | 'block' | 'special';
  special: string | null;
  /** the model's third-person hand transforms (see `DisplayTransform`) */
  hand: DisplayTransform | null;
  handLeft: DisplayTransform | null;
  elements: BlockElement[];
  textures: Map<string, HTMLImageElement>;
  tint: (index: number) => number | null;
}

/** Where an item is drawn: the inventory, a hand, or worn on the head (picks the model and its transform). */
export type DisplayContext = 'gui' | 'thirdperson_righthand' | 'thirdperson_lefthand' | 'head';

/**
 * An item as 3D elements in model space (0..16), e.g. to place it in a player's hand. Flat items
 * become planes. `context` picks the model the game shows there (a held trident is the 3D one).
 */
export async function itemGeometry(
  server: string,
  item: IconInput,
  context: DisplayContext = 'gui',
): Promise<ItemGeometry | null> {
  const model = await getModel(
    server,
    modelId(item),
    item.trim?.material ?? null,
    item.model_state ?? null,
    item.id,
    null,
    context,
  );
  if (!model) return null;
  const held = context.startsWith('thirdperson');
  // held shields and tridents in the game's own frame, where their hand transforms fit
  if (
    model.kind === 'special' &&
    held &&
    model.special_texture &&
    (model.special === 'shield' || model.special === 'trident')
  ) {
    const elements =
      model.special === 'shield' ? shieldHandElements(model.special_texture) : tridentElements(model.special_texture);
    return {
      kind: 'special',
      special: model.special,
      hand: model.hand ?? null,
      handLeft: model.hand_left ?? null,
      elements,
      textures: await texturesFor(server, elements),
      tint: () => null,
    };
  }
  if (model.kind === 'special') {
    const special = specialElements(model, item, server);
    if (!special) return null;
    const textures = await texturesFor(server, special.elements);
    return {
      kind: 'special',
      special: special.kind ?? model.special,
      hand: model.hand ?? null,
      handLeft: model.hand_left ?? null,
      // on the player model block entities face the way the entity models do (heads look forward)
      elements: special.elements.map((e) => (e.matrix === HALF_TURN ? { ...e, matrix: undefined } : e)),
      textures,
      tint: () => null,
    };
  }
  if (model.kind === 'block') {
    const textures = await texturesFor(server, model.elements);
    return {
      kind: 'block',
      special: null,
      hand: model.hand ?? null,
      handLeft: model.hand_left ?? null,
      elements: model.elements,
      textures,
      tint: tintFor(model, item),
    };
  }
  if (model.layers.length === 0) return null;
  // like the game's generated item models: front and back 1/16 apart, with side faces along every
  // edge between opaque and transparent pixels so the item has thickness
  const planes: BlockElement[] = model.layers.map((texture, i) => ({
    from: [0, 0, 7.5 - i * 0.01],
    to: [16, 16, 8.5 + i * 0.01],
    shade: false,
    faces: {
      south: { texture, uv: [0, 0, 16, 16], tintindex: i },
      north: { texture, uv: [16, 0, 0, 16], tintindex: i },
    },
  }));
  const textures = await texturesFor(server, planes);
  const sides = model.layers.flatMap((texture, i) => {
    const img = textures.get(texture);
    return img ? extrusion(img, texture, i) : [];
  });
  return {
    kind: 'flat',
    special: null,
    hand: model.hand ?? null,
    handLeft: model.hand_left ?? null,
    elements: [...planes, ...sides],
    textures,
    tint: tintFor(model, item),
  };
}

const MAX_EXTRUSIONS = 512;
const extrusions = new Map<string, BlockElement[]>();

/** Side faces of a flat item layer (runs of edge pixels merged into strips), cached per texture. */
function extrusion(img: HTMLImageElement, texture: string, tintindex: number): BlockElement[] {
  const key = `${img.src}|${tintindex}`;
  const hit = extrusions.get(key);
  if (hit) return hit;
  const n = Math.min(img.naturalWidth, img.naturalHeight, 256);
  if (n === 0) return [];
  const { ctx } = makeCanvas(n, n);
  // first frame of animated textures
  ctx.drawImage(img, 0, 0, n, n, 0, 0, n, n);
  let data: Uint8ClampedArray;
  try {
    data = ctx.getImageData(0, 0, n, n).data;
  } catch {
    return [];
  }
  const solid = (x: number, y: number) => x >= 0 && y >= 0 && x < n && y < n && data[(y * n + x) * 4 + 3] > 0;
  const s = 16 / n;
  const out: BlockElement[] = [];
  const z0 = 7.5,
    z1 = 8.5;
  // left/right edges: vertical runs per column
  for (const [dx, face] of [
    [-1, 'west'],
    [1, 'east'],
  ] as const) {
    for (let x = 0; x < n; x++) {
      let y = 0;
      while (y < n) {
        if (!(solid(x, y) && !solid(x + dx, y))) {
          y++;
          continue;
        }
        const start = y;
        while (y < n && solid(x, y) && !solid(x + dx, y)) y++;
        const px = (dx < 0 ? x : x + 1) * s;
        out.push({
          from: [px, 16 - y * s, z0],
          to: [px, 16 - start * s, z1],
          faces: { [face]: { texture, uv: [x * s, start * s, (x + 1) * s, y * s], tintindex } },
        });
      }
    }
  }
  // top/bottom edges: horizontal runs per row
  for (const [dy, face] of [
    [-1, 'up'],
    [1, 'down'],
  ] as const) {
    for (let y = 0; y < n; y++) {
      let x = 0;
      while (x < n) {
        if (!(solid(x, y) && !solid(x, y + dy))) {
          x++;
          continue;
        }
        const start = x;
        while (x < n && solid(x, y) && !solid(x, y + dy)) x++;
        const py = 16 - (dy < 0 ? y : y + 1) * s;
        out.push({
          from: [start * s, py, z0],
          to: [x * s, py, z1],
          faces: { [face]: { texture, uv: [start * s, y * s, x * s, (y + 1) * s], tintindex } },
        });
      }
    }
  }
  if (extrusions.size >= MAX_EXTRUSIONS) extrusions.clear();
  extrusions.set(key, out);
  return out;
}

/** Icons get a margin of 2/16 on every side: the game doesn't clip models to the slot. */
export const ICON_UNITS = 20;

async function render(server: string, item: IconInput, slot: number, holder: Holder | null): Promise<string | null> {
  const size = Math.round((slot * ICON_UNITS) / 16);
  const inset = (size - slot) / 2;
  let model = await getModel(server, modelId(item), item.trim?.material ?? null, item.model_state ?? null, item.id);
  // compasses, clocks and models that depend on who holds the item: ask again with the holder
  if (model?.holder && holder)
    model =
      (await getModel(server, modelId(item), item.trim?.material ?? null, item.model_state ?? null, item.id, holder)) ??
      model;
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
          {
            elements: special.elements,
            gui: special.gui,
            textures,
            tint: special.tint ?? (() => null),
            fit: special.fit,
          },
          size,
          ICON_UNITS,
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
    // 26.3+ beds are block models (head + foot), shown turned like the game's icon
    return renderBlock(
      { elements: model.elements, gui: model.gui ?? BLOCK_GUI, textures, tint: tintFor(model, item) },
      size,
      ICON_UNITS,
    ).toDataURL();
  }

  if (model.layers.length === 0) return null;
  const { canvas, ctx } = makeCanvas(size, size);
  const tint = tintFor(model, item);
  // every layer at once, drawn in order
  const images = await Promise.all(model.layers.map((layer) => loadAsset(server, layer)));
  for (const [i, img] of images.entries()) {
    if (!img) continue;
    const frame = Math.min(img.naturalWidth, img.naturalHeight);
    const { canvas: tmp, ctx: tctx } = makeCanvas(slot, slot);
    tctx.drawImage(img, 0, 0, img.naturalWidth, frame, 0, 0, slot, slot);
    tintCanvas(tmp, tint(i));
    ctx.drawImage(tmp, inset, inset);
  }
  return canvas.toDataURL();
}

/** Data URL of an item's inventory icon (cached). */
export async function itemIcon(
  server: string,
  item: IconInput,
  size = 64,
  holder: Holder | null = null,
): Promise<string | null> {
  // only items whose model depends on the holder (compass, clock, …) are drawn per holder
  let h = holder;
  if (h) {
    const base = await getModel(server, modelId(item), item.trim?.material ?? null, item.model_state ?? null, item.id);
    if (!base?.holder) h = null;
  }
  const key = `${iconKey(server, item, size)}|${h ? JSON.stringify(h) : ''}`;
  let p = icons.get(key);
  if (!p) {
    p = render(server, item, size, h).catch(() => null);
    icons.set(key, p);
    if (icons.size > 1024) {
      const oldest = icons.keys().next().value;
      if (oldest !== undefined) icons.delete(oldest);
    }
  }
  return p;
}
