// Armor and held items for the 3D player model (model space of components/Skin.tsx: feet at y=-8,
// head top at y=24, facing north, the player's right arm at x 12..16).
import { api } from '../lib/api.ts';
import { idPath } from '../lib/gameData.ts';
import { loadAsset } from '../lib/textures.ts';
import type { BlockElement, BlockFace, Equipment, ItemView } from '../lib/types.ts';
import { entityBox } from './block.ts';
import { type ItemGeometry, itemGeometry } from './item.ts';

type V3 = [number, number, number];
type Slot = 'head' | 'chest' | 'legs' | 'feet';
type Layer = { texture: string; tint: number | null };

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
  textures: Map<string, HTMLImageElement>;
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
    const [ns, path] = id.split(':');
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
    mainHand ? itemGeometry(server, mainHand).catch(() => null) : null,
    equipment?.offhand ? itemGeometry(server, equipment.offhand).catch(() => null) : null,
  ]);

  const textures = new Map<string, HTMLImageElement>();
  await Promise.all(
    armor
      .flatMap((p) => p.layers)
      .map(async (l) => {
        const img = await loadAsset(server, l.texture);
        if (img) textures.set(l.texture, img);
      }),
  );
  for (const g of [head, main, off]) if (g) for (const [k, v] of g.textures) textures.set(k, v);
  return {
    armor: armor.map((p) => ({ ...p, layers: p.layers.filter((l) => textures.has(l.texture)) })),
    head: head && head.kind !== 'flat' ? head : null,
    mainHand: main,
    offHand: off,
    mainHandId: mainHand?.id ?? null,
    offHandId: equipment?.offhand?.id ?? null,
    textures,
  };
}

// ---------------------------------------------------------------------------------------------
// geometry

type M = number[];
const I: M = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0];
function mul(a: M, b: M): M {
  const r = new Array(12).fill(0);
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
const about = (o: V3, m: M) => chain(T(o[0], o[1], o[2]), m, T(-o[0], -o[1], -o[2]));
/** Mirror across the body's centre plane (right hand → left hand). */
const MIRROR: M = [-1, 0, 0, 16, 0, 1, 0, 0, 0, 0, 1, 0];

function place(elements: BlockElement[], m: M, tintBase: number): BlockElement[] {
  return elements.map((e) => {
    const faces: BlockElement['faces'] = {};
    for (const [k, f] of Object.entries(e.faces) as [keyof BlockElement['faces'], BlockFace][]) {
      if (!f) continue;
      faces[k] = f.tintindex !== undefined && f.tintindex >= 0 ? { ...f, tintindex: tintBase + f.tintindex } : f;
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
function armorElements(piece: ArmorPiece, pose: number, tint: (t: number | null) => number): BlockElement[] {
  const out: BlockElement[] = [];
  for (const layer of piece.layers) {
    const tex = layer.texture;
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

const TOOL_RE =
  /_(sword|pickaxe|axe|shovel|hoe|spear)$|^(stick|blaze_rod|breeze_rod|bone|fishing_rod|carrot_on_a_stick|warped_fungus_on_a_stick|trident|mace|bamboo|debug_stick)$/;

/** Placement of an item model (0..16) in the right hand, before the arm swing. */
function handPlacement(g: ItemGeometry, id: string, armX: number): M {
  if (g.special === 'shield') {
    // plate along the outside of the arm, front facing out, handle in the fist
    const basis: M = [0, 0, 1, 0, 0, 1, 0, 0, -1, 0, 0, 0];
    return chain(T(armX + 1, 4, 7), basis, S(0.85), T(-8, -4, -5));
  }
  if (g.kind !== 'flat') return chain(T(armX, 1, 5), RY(45), S(0.375), T(-8, -8, -8));
  // flat items stand in the arm's plane: texture right → forward, up → up, front → outwards
  const basis: M = [0, 0, 1, 0, 0, 1, 0, 0, -1, 0, 0, 0];
  if (TOOL_RE.test(idPath(id))) return chain(T(armX, 3, 7), basis, S(0.8), T(-4, -4, -8));
  return chain(T(armX, 2, 4), basis, S(0.55), T(-8, -8, -8));
}

/** Everything the player wears or holds, as elements to add to the player model. */
export function wornElements(
  worn: Worn,
  pose: number,
  slim: boolean,
): { elements: BlockElement[]; tint: (i: number) => number | null } {
  const tints: (number | null)[] = [];
  const tintIndex = (color: number | null) => {
    tints.push(color);
    return tints.length - 1;
  };
  const elements: BlockElement[] = [];
  for (const piece of worn.armor) elements.push(...armorElements(piece, pose, tintIndex));

  const addItem = (g: ItemGeometry, m: M) => {
    const base = tints.length;
    let max = -1;
    for (const e of g.elements)
      for (const f of Object.values(e.faces)) if (f?.tintindex !== undefined) max = Math.max(max, f.tintindex);
    for (let i = 0; i <= max; i++) tints.push(g.tint(i));
    elements.push(...place(g.elements, m, base));
  };

  if (worn.head) {
    const isHead = worn.head.special === 'head' || worn.head.special === 'player_head';
    // skulls sit just around the head, blocks are drawn at 10/16 of a block around it
    addItem(
      worn.head,
      isHead ? chain(T(8, 20, 8), S(1.1875), T(-8, -4, -8)) : chain(T(8, 20, 8), S(0.625), T(-8, -8, -8)),
    );
  }
  const armX = slim ? 13.5 : 14;
  if (worn.mainHand && worn.mainHandId)
    addItem(worn.mainHand, chain(about([14, 15, 8], RX(-pose)), handPlacement(worn.mainHand, worn.mainHandId, armX)));
  if (worn.offHand && worn.offHandId)
    addItem(
      worn.offHand,
      chain(about([2, 15, 8], RX(pose)), MIRROR, handPlacement(worn.offHand, worn.offHandId, armX)),
    );
  return { elements, tint: (i) => tints[i] ?? null };
}
