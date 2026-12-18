// Armor and held items for the 3D player model (model space of components/Skin.tsx: feet at y=-8,
// head top at y=24, facing north, the player's right arm at x 12..16).
import { api } from '../lib/api.ts';
import { idPath } from '../lib/gameData.ts';
import { loadAsset, makeCanvas } from '../lib/textures.ts';
import type { BlockElement, BlockFace, DisplayTransform, Equipment, ItemView } from '../lib/types.ts';
import { entityBox, type TextureSource } from './block.ts';
import { hasGlint, type ItemGeometry, itemGeometry } from './item.ts';
import { armAngles } from './player.ts';

type V3 = [number, number, number];
type Slot = 'head' | 'chest' | 'legs' | 'feet';
/** `texture` is an asset path, or a generated texture's key with `canvas` set. */
type Layer = { texture: string; tint: number | null; glint: boolean; canvas?: HTMLCanvasElement };

export interface ArmorPiece {
  slot: Slot;
  layers: Layer[];
}

export interface Worn {
  armor: ArmorPiece[];
  head: ItemGeometry | null;
  mainHand: ItemGeometry | null;
  offHand: ItemGeometry | null;
  mainHandId: string | null;
  offHandId: string | null;
  /** Enchantment glint per held/head item. */
  itemGlint: { head: boolean; main: boolean; off: boolean };
  textures: Map<string, TextureSource>;
  glintTexture: HTMLImageElement | null;
}

// ---------------------------------------------------------------------------------------------
// armor textures

const ARMOR_RE = /^(leather|chainmail|iron|golden|diamond|netherite|copper)_(helmet|chestplate|leggings|boots)$/;
const LEATHER = 0xa06540;

/** Equipment asset of a worn item: the `equippable` component, else the vanilla material. */
function assetId(item: ItemView): string | null {
  const custom = /asset_id\s*:\s*"?([a-z0-9_.:/-]+)"?/.exec(item.extra?.['minecraft:equippable'] ?? '');
  if (custom) return custom[1].includes(':') ? custom[1] : `minecraft:${custom[1]}`;
  const name = idPath(item.id);
  if (name === 'turtle_helmet') return 'minecraft:turtle_scute';
  const m = ARMOR_RE.exec(name);
  if (!m) return null;
  return `minecraft:${m[1] === 'golden' ? 'gold' : m[1]}`;
}

type EquipmentAsset = { layers?: Record<string, { texture: string; dyeable?: { color_when_undyed?: number } }[]> };
const assets = new Map<string, Promise<EquipmentAsset | null>>();

/** 1.21.4+: `equipment/<id>.json`; 1.21.2–1.21.3: `models/equipment/<id>.json`; older: none. */
function equipmentAsset(server: string, id: string) {
  const key = `${server}|${id}`;
  let p = assets.get(key);
  if (!p) {
    const [ns, path] = id.includes(':') ? id.split(':') : ['minecraft', id];
    p = api
      .json<EquipmentAsset>(server, `assets/${ns}/equipment/${path}.json`)
      .catch(() => api.json<EquipmentAsset>(server, `assets/${ns}/models/equipment/${path}.json`))
      .catch(() => null);
    assets.set(key, p);
  }
  return p;
}

async function armorLayers(server: string, slot: Slot, item: ItemView): Promise<Layer[]> {
  const id = assetId(item);
  if (!id) return [];
  const glint = hasGlint(item);
  const layers = (await baseLayers(server, slot, item, id)).map((l) => ({ ...l, glint }));
  const trim = await trimLayer(server, slot, item, id).catch(() => null);
  return trim ? [...layers, trim] : layers;
}

async function baseLayers(server: string, slot: Slot, item: ItemView, id: string): Promise<Omit<Layer, 'glint'>[]> {
  const legs = slot === 'legs';
  const type = legs ? 'humanoid_leggings' : 'humanoid';
  const asset = await equipmentAsset(server, id);
  const defs = asset?.layers?.[type];
  if (defs?.length) {
    return defs.map((l) => {
      const [ns, path] = l.texture.includes(':') ? l.texture.split(':') : ['minecraft', l.texture];
      const undyed = l.dyeable?.color_when_undyed;
      return {
        texture: `assets/${ns}/textures/entity/equipment/${type}/${path}.png`,
        tint: l.dyeable ? (item.dyed_color ?? undyed ?? LEATHER) & 0xffffff : null,
      };
    });
  }
  // pre-1.21.2 armor textures
  const material = idPath(id) === 'turtle_scute' ? 'turtle' : idPath(id);
  const base = `assets/minecraft/textures/models/armor/${material}_layer_${legs ? 2 : 1}`;
  if (material === 'leather')
    return [
      { texture: `${base}.png`, tint: (item.dyed_color ?? LEATHER) & 0xffffff },
      { texture: `${base}_overlay.png`, tint: null },
    ];
  return [{ texture: `${base}.png`, tint: null }];
}

export async function loadWorn(server: string, equipment: Equipment | null, mainHand: ItemView | null): Promise<Worn> {
  const slots: Slot[] = ['head', 'chest', 'legs', 'feet'];
  const armor = (
    await Promise.all(
      slots.map(async (slot) => {
        const item = equipment?.[slot];
        return item ? { slot, layers: await armorLayers(server, slot, item) } : null;
      }),
    )
  ).filter((p): p is ArmorPiece => !!p && p.layers.length > 0);

  // a non-armor item on the head (pumpkin, skull, any block) is drawn as its model
  const headItem = equipment?.head && !armor.some((p) => p.slot === 'head') ? equipment.head : null;
  const [head, main, off] = await Promise.all([
    headItem ? itemGeometry(server, headItem).catch(() => null) : null,
    mainHand ? itemGeometry(server, mainHand, 'thirdperson_righthand').catch(() => null) : null,
    equipment?.offhand ? itemGeometry(server, equipment.offhand, 'thirdperson_lefthand').catch(() => null) : null,
  ]);

  const textures = new Map<string, TextureSource>();
  await Promise.all(
    armor
      .flatMap((p) => p.layers)
      .map(async (l) => {
        const img = l.canvas ?? (await loadAsset(server, l.texture));
        if (img) textures.set(l.texture, img);
      }),
  );
  const itemGlint = {
    head: !!headItem && hasGlint(headItem),
    main: !!mainHand && hasGlint(mainHand),
    off: !!equipment?.offhand && hasGlint(equipment.offhand),
  };
  const anyGlint =
    itemGlint.head || itemGlint.main || itemGlint.off || armor.some((p) => p.layers.some((l) => l.glint));
  for (const g of [head, main, off]) if (g) for (const [k, v] of g.textures) textures.set(k, v);
  return {
    armor: armor.map((p) => ({ ...p, layers: p.layers.filter((l) => textures.has(l.texture)) })),
    head: head && head.kind !== 'flat' ? head : null,
    mainHand: main,
    offHand: off,
    mainHandId: mainHand?.id ?? null,
    offHandId: equipment?.offhand?.id ?? null,
    itemGlint,
    textures,
    glintTexture: anyGlint ? await loadAsset(server, GLINT) : null,
  };
}

// ---------------------------------------------------------------------------------------------
// armor trims: grayscale pattern textures recoloured from the key palette to the material's palette

const split = (id: string) => (id.includes(':') ? id.split(':', 2) : ['minecraft', id]);

/** The first of several possible paths that exists (all asked for at once, in one batch). */
async function firstImage(server: string, paths: string[]): Promise<[string, HTMLImageElement] | null> {
  const images = await Promise.all(paths.map((p) => loadAsset(server, p)));
  const i = images.findIndex(Boolean);
  return i < 0 ? null : [paths[i], images[i]!];
}

function pixels(img: HTMLImageElement) {
  const { ctx } = makeCanvas(img.naturalWidth, img.naturalHeight);
  ctx.drawImage(img, 0, 0);
  return ctx.getImageData(0, 0, img.naturalWidth, img.naturalHeight);
}

const trims = new Map<string, HTMLCanvasElement>();

function recolor(texture: HTMLImageElement, key: HTMLImageElement, palette: HTMLImageElement) {
  const k = pixels(key).data;
  const p = pixels(palette).data;
  const map = new Map<number, number>();
  for (let i = 0; i < Math.min(k.length, p.length); i += 4) {
    map.set((k[i] << 16) | (k[i + 1] << 8) | k[i + 2], i);
  }
  const { canvas, ctx } = makeCanvas(texture.naturalWidth, texture.naturalHeight);
  ctx.drawImage(texture, 0, 0);
  const img = ctx.getImageData(0, 0, canvas.width, canvas.height);
  const d = img.data;
  for (let i = 0; i < d.length; i += 4) {
    if (d[i + 3] === 0) continue;
    const at = map.get((d[i] << 16) | (d[i + 1] << 8) | d[i + 2]);
    if (at === undefined) continue;
    d[i] = p[at];
    d[i + 1] = p[at + 1];
    d[i + 2] = p[at + 2];
  }
  ctx.putImageData(img, 0, 0);
  return canvas;
}

/**
 * Trim layer: 1.21.2+ `trims/entity/<layer>/<pattern>`, 1.20–1.21.1 `trims/models/armor/<pattern>[_leggings]`;
 * palettes in `palettes/` since 26.3, `trims/color_palettes/` before. A trim of the armor's own material uses
 * the `_darker` palette.
 */
async function trimLayer(server: string, slot: Slot, item: ItemView, armorAsset: string): Promise<Layer | null> {
  if (!item.trim) return null;
  const legs = slot === 'legs';
  const type = legs ? 'humanoid_leggings' : 'humanoid';
  const [pns, pattern] = split(item.trim.pattern);
  const [mns, material] = split(item.trim.material);
  const names = idPath(armorAsset) === material ? [`${material}_darker`, material] : [material];
  const [texture, key, palette] = await Promise.all([
    firstImage(server, [
      `assets/${pns}/textures/trims/entity/${type}/${pattern}.png`,
      `assets/${pns}/textures/trims/models/armor/${pattern}${legs ? '_leggings' : ''}.png`,
    ]),
    firstImage(server, [
      'assets/minecraft/textures/palettes/trim_base.png',
      'assets/minecraft/textures/trims/color_palettes/trim_palette.png',
    ]),
    firstImage(
      server,
      names.flatMap((n) => [
        `assets/${mns}/textures/palettes/trim/${n}.png`,
        `assets/${mns}/textures/trims/color_palettes/${n}.png`,
      ]),
    ),
  ]);
  if (!texture || !key || !palette) return null;
  const id = `trim|${server}|${texture[0]}|${palette[0]}`;
  let canvas = trims.get(id);
  if (!canvas) {
    canvas = recolor(texture[1], key[1], palette[1]);
    trims.set(id, canvas);
  }
  return { texture: id, tint: null, glint: false, canvas };
}

// ---------------------------------------------------------------------------------------------
// enchantment glint: the game scrolls a glint texture over the model's texture space and adds it

const GLINT = 'assets/minecraft/textures/misc/enchanted_glint_armor.png';
const GLINT_SUFFIX = '#glint';
const glintCanvases = new Map<string, { out: HTMLCanvasElement; layer: HTMLCanvasElement }>();

const sizeOf = (t: TextureSource) =>
  t instanceof HTMLImageElement ? [t.naturalWidth, t.naturalHeight] : [t.width, t.height];

/** Glinted copies of the textures named by `keys` (`<texture>#glint`) for the time `now` (ms). */
export function glintTextures(worn: Worn, keys: string[], now: number): Map<string, TextureSource> {
  const out = new Map<string, TextureSource>();
  const glint = worn.glintTexture;
  if (!glint) return out;
  // vanilla: offset by millis × 8 (default glint speed), 110 s / 30 s periods, rotated 10°, magnified by 1/0.16
  const t = now * 8;
  const fx = (t % 110000) / 110000;
  const fy = (t % 30000) / 30000;
  for (const key of keys) {
    const base = worn.textures.get(key.slice(0, -GLINT_SUFFIX.length));
    if (!base) continue;
    const [w, h] = sizeOf(base);
    let c = glintCanvases.get(key);
    if (!c || c.out.width !== w || c.out.height !== h) {
      c = { out: makeCanvas(w, h).canvas, layer: makeCanvas(w, h).canvas };
      c.out.dataset.volatile = '';
      glintCanvases.set(key, c);
    }
    const lctx = c.layer.getContext('2d')!;
    lctx.globalCompositeOperation = 'source-over';
    lctx.clearRect(0, 0, w, h);
    lctx.imageSmoothingEnabled = true;
    const pattern = lctx.createPattern(glint, 'repeat');
    if (!pattern) continue;
    pattern.setTransform(
      new DOMMatrix()
        .scale(w / 0.16)
        .rotate(-10)
        .translate(fx, -fy)
        .scale(1 / glint.naturalWidth),
    );
    lctx.fillStyle = pattern;
    lctx.fillRect(0, 0, w, h);
    lctx.globalCompositeOperation = 'destination-in';
    lctx.drawImage(base, 0, 0);

    const ctx = c.out.getContext('2d')!;
    ctx.globalCompositeOperation = 'source-over';
    ctx.globalAlpha = 1;
    ctx.clearRect(0, 0, w, h);
    ctx.drawImage(base, 0, 0);
    ctx.globalCompositeOperation = 'lighter';
    ctx.globalAlpha = 0.75;
    ctx.drawImage(c.layer, 0, 0);
    out.set(key, c.out);
  }
  return out;
}

// ---------------------------------------------------------------------------------------------
// geometry

type M = number[];
const I: M = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0];
function mul(a: M, b: M): M {
  const r: M = Array.from({ length: 12 }, () => 0);
  for (let i = 0; i < 3; i++) {
    for (let j = 0; j < 4; j++) {
      r[i * 4 + j] = a[i * 4] * b[j] + a[i * 4 + 1] * b[4 + j] + a[i * 4 + 2] * b[8 + j] + (j === 3 ? a[i * 4 + 3] : 0);
    }
  }
  return r;
}
const chain = (...ms: M[]) => ms.reduce(mul, I);
const T = (x: number, y: number, z: number): M => [1, 0, 0, x, 0, 1, 0, y, 0, 0, 1, z];
const S = (s: number): M => [s, 0, 0, 0, 0, s, 0, 0, 0, 0, s, 0];
const RX = (deg: number): M => {
  const c = Math.cos((deg * Math.PI) / 180),
    s = Math.sin((deg * Math.PI) / 180);
  return [1, 0, 0, 0, 0, c, -s, 0, 0, s, c, 0];
};
const RY = (deg: number): M => {
  const c = Math.cos((deg * Math.PI) / 180),
    s = Math.sin((deg * Math.PI) / 180);
  return [c, 0, s, 0, 0, 1, 0, 0, -s, 0, c, 0];
};
const RZ = (deg: number): M => {
  const c = Math.cos((deg * Math.PI) / 180),
    s = Math.sin((deg * Math.PI) / 180);
  return [c, -s, 0, 0, s, c, 0, 0, 0, 0, 1, 0];
};
const SC = (x: number, y: number, z: number): M => [x, 0, 0, 0, 0, y, 0, 0, 0, 0, z, 0];
const about = (o: V3, m: M) => chain(T(o[0], o[1], o[2]), m, T(-o[0], -o[1], -o[2]));

function place(elements: BlockElement[], m: M, tintBase: number, glint: Set<string> | null): BlockElement[] {
  return elements.map((e) => {
    const faces: BlockElement['faces'] = {};
    for (const [k, f] of Object.entries(e.faces) as [keyof BlockElement['faces'], BlockFace][]) {
      if (!f) continue;
      let face = f.tintindex !== undefined && f.tintindex >= 0 ? { ...f, tintindex: tintBase + f.tintindex } : f;
      if (glint && face.texture) {
        glint.add(face.texture + GLINT_SUFFIX);
        face = { ...face, texture: face.texture + GLINT_SUFFIX };
      }
      faces[k] = face;
    }
    return { ...e, faces, matrix: e.matrix ? mul(m, e.matrix) : m };
  });
}

function mirrored(el: BlockElement): BlockElement {
  const flip = (f?: BlockFace): BlockFace | undefined =>
    f?.uv ? { ...f, uv: [f.uv[2], f.uv[1], f.uv[0], f.uv[3]] } : f;
  const f = el.faces;
  return {
    ...el,
    faces: {
      up: flip(f.up),
      down: flip(f.down),
      north: flip(f.north),
      south: flip(f.south),
      east: flip(f.west),
      west: flip(f.east),
    },
  };
}

function box(from: V3, to: V3, grow: number, tex: string, u: number, v: number, dims: V3, tint: number): BlockElement {
  const el = entityBox(
    [from[0] - grow, from[1] - grow, from[2] - grow],
    [to[0] + grow, to[1] + grow, to[2] + grow],
    tex,
    u,
    v,
    64,
    dims,
  );
  for (const f of Object.values(el.faces)) if (f) f.tintindex = tint;
  return el;
}

const swing = (origin: V3, angle: number) => ({ origin, axis: 'x' as const, angle });

/** Humanoid armor (vanilla HumanoidArmorModel: outer layer +1.0, leggings +0.5, legs 0.1 less). */
function armorElements(
  piece: ArmorPiece,
  pose: number,
  tint: (t: number | null) => number,
  glint: Set<string>,
): BlockElement[] {
  const out: BlockElement[] = [];
  for (const layer of piece.layers) {
    const tex = layer.glint ? layer.texture + GLINT_SUFFIX : layer.texture;
    if (layer.glint) glint.add(tex);
    const t = tint(layer.tint);
    const g = piece.slot === 'legs' ? 0.5 : 1;
    const body = () => box([4, 4, 6], [12, 16, 10], g, tex, 16, 16, [8, 12, 4], t);
    const legs = () => [
      { ...box([8, -8, 6], [12, 4, 10], g - 0.1, tex, 0, 16, [4, 12, 4], t), rotation: swing([10, 4, 8], pose) },
      {
        ...mirrored(box([4, -8, 6], [8, 4, 10], g - 0.1, tex, 0, 16, [4, 12, 4], t)),
        rotation: swing([6, 4, 8], -pose),
      },
    ];
    switch (piece.slot) {
      case 'head':
        out.push(
          box([4, 16, 4], [12, 24, 12], 1, tex, 0, 0, [8, 8, 8], t),
          box([4, 16, 4], [12, 24, 12], 1.5, tex, 32, 0, [8, 8, 8], t),
        );
        break;
      case 'chest':
        out.push(
          body(),
          { ...box([12, 4, 6], [16, 16, 10], 1, tex, 40, 16, [4, 12, 4], t), rotation: swing([14, 15, 8], -pose) },
          {
            ...mirrored(box([0, 4, 6], [4, 16, 10], 1, tex, 40, 16, [4, 12, 4], t)),
            rotation: swing([2, 15, 8], pose),
          },
        );
        break;
      case 'legs':
        out.push(body(), ...legs());
        break;
      case 'feet':
        out.push(...legs());
        break;
    }
  }
  return out;
}

/** The game's defaults when a model has no hand transform (item/generated, block/block). */
const FLAT_HAND: DisplayTransform = { rotation: [0, 0, 0], translation: [0, 3, 1], scale: [0.55, 0.55, 0.55] };
const BLOCK_HAND: DisplayTransform = { rotation: [75, 45, 0], translation: [0, 2.5, 0], scale: [0.375, 0.375, 0.375] };

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/**
 * A model's display transform like the game's `ItemTransform.apply`: translation (pixels, at most
 * 5 blocks), rotation X then Y then Z, scale (at most 4); in the left hand the translation's x and
 * the rotations about y and z turn the other way.
 */
function displayMatrix(d: DisplayTransform, left: boolean): M {
  const t = (d.translation ?? [0, 0, 0]).map((v) => clamp(v, -80, 80) / 16);
  const r = d.rotation ?? [0, 0, 0];
  const s = (d.scale ?? [1, 1, 1]).map((v) => clamp(v, -4, 4));
  const side = left ? -1 : 1;
  return chain(T(side * t[0], t[1], t[2]), RX(r[0]), RY(side * r[1]), RZ(side * r[2]), SC(s[0], s[1], s[2]));
}

/**
 * An item model (0..16) in a hand, as the game places it (`ItemInHandLayer`): at the arm's pivot,
 * turned -90° about x and 180° about y, moved 1/16 sideways, 2/16 down the arm and 10/16 forward,
 * then the model's own third-person transform, centred. The game's entity space (y down, the
 * player's right at -x, 16 pixels a block) maps onto this model space by flipping x and y around
 * (8, 16, 8); the arm swing turns about the drawn arm's shoulder.
 */
function handMatrix(g: ItemGeometry, left: boolean, slim: boolean, armAngle: number): M {
  // arm pivots (-5, 2, 0) and (5, 2, 0); slim arms hold items half a pixel further in
  const pivotX = left ? (slim ? 3.5 : 3) : slim ? 12.5 : 13;
  const fallback = g.kind === 'flat' ? FLAT_HAND : BLOCK_HAND;
  const d = (left ? (g.handLeft ?? g.hand) : g.hand) ?? fallback;
  return chain(
    about(left ? [2, 15, 8] : [14, 15, 8], RX(armAngle)),
    T(pivotX, 14, 8),
    SC(-16, -16, 16),
    RX(-90),
    RY(180),
    T(left ? -1 / 16 : 1 / 16, 0.125, -0.625),
    displayMatrix(d, left),
    T(-0.5, -0.5, -0.5),
    S(1 / 16),
  );
}

/** Everything the player wears or holds, as elements to add to the player model. */
export function wornElements(
  worn: Worn,
  pose: number,
  slim: boolean,
): { elements: BlockElement[]; tint: (i: number) => number | null; glint: string[] } {
  const tints: (number | null)[] = [];
  const tintIndex = (color: number | null) => {
    tints.push(color);
    return tints.length - 1;
  };
  const elements: BlockElement[] = [];
  const glint = new Set<string>();
  for (const piece of worn.armor) elements.push(...armorElements(piece, pose, tintIndex, glint));

  const addItem = (g: ItemGeometry, m: M, glinted: boolean) => {
    const base = tints.length;
    let max = -1;
    for (const e of g.elements)
      for (const f of Object.values(e.faces)) if (f?.tintindex !== undefined) max = Math.max(max, f.tintindex);
    for (let i = 0; i <= max; i++) tints.push(g.tint(i));
    elements.push(...place(g.elements, m, base, glinted ? glint : null));
  };

  if (worn.head) {
    const isHead = worn.head.special === 'head' || worn.head.special === 'player_head';
    // skulls sit just around the head, the dragon head is bigger, blocks are 10/16 of a block around it
    addItem(
      worn.head,
      isHead
        ? chain(T(8, 20, 8), S(1.1875), T(-8, -4, -8))
        : worn.head.special === 'dragon_head'
          ? chain(T(8, 21, 8), S(0.75), T(-8, -8, -8))
          : chain(T(8, 20, 8), S(0.625), T(-8, -8, -8)),
      worn.itemGlint.head,
    );
  }
  const arms = armAngles(pose, { right: !!worn.mainHand, left: !!worn.offHand });
  if (worn.mainHand && worn.mainHandId)
    addItem(worn.mainHand, handMatrix(worn.mainHand, false, slim, arms.right), worn.itemGlint.main);
  if (worn.offHand && worn.offHandId)
    addItem(worn.offHand, handMatrix(worn.offHand, true, slim, arms.left), worn.itemGlint.off);
  return { elements, tint: (i) => tints[i] ?? null, glint: [...glint] };
}
