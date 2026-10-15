// Geometry for items the game draws with entity models ("special" item models), built from the
// entity textures. Pure: no network, so it can be rendered anywhere.
import type { BlockElement, BlockFace } from '../lib/types.ts';
import { entityBox } from './block.ts';

type Uv = [number, number, number, number];

/** Pixel rect on a 64×64 entity texture → UV in the 0..16 model space. */
const r = (x: number, y: number, w: number, h: number, size = 64): Uv => {
  const k = 16 / size;
  return [x * k, y * k, (x + w) * k, (y + h) * k];
};
const flipV = ([u0, v0, u1, v1]: Uv): Uv => [u0, v1, u1, v0];
const flipH = ([u0, v0, u1, v1]: Uv): Uv => [u1, v0, u0, v1];
const face = (texture: string, uv: Uv, rotation = 0): BlockFace => ({ texture, uv, rotation });

/** Shield: a 12×22×1 plate (texture offset 0,0) with a 2×6×6 handle behind it (26,0). */
export function shieldElements(tex: string): BlockElement[] {
  return [
    {
      from: [2, -7, 8],
      to: [14, 15, 9],
      faces: {
        south: face(tex, r(1, 1, 12, 22)),
        north: face(tex, r(14, 1, 12, 22)),
        west: face(tex, r(0, 1, 1, 22)),
        east: face(tex, r(13, 1, 1, 22)),
        up: face(tex, r(1, 0, 12, 1)),
        down: face(tex, r(13, 0, 12, 1)),
      },
    },
    entityBox([7, 1, 2], [9, 7, 8], tex, 26, 0, 64, [2, 6, 6]),
  ];
}

/**
 * Bed (before 26.3 beds were block models): head and foot halves are 16×16×6 boxes lying flat
 * (texture offsets 0,0 and 0,22) on four 3×3×3 legs.
 */
export function bedElements(tex: string): BlockElement[] {
  const half = (z0: number, v: number, end: 'north' | 'south'): BlockElement => ({
    from: [0, 3, z0],
    to: [16, 9, z0 + 16],
    faces: {
      up: face(tex, r(6, v + 6, 16, 16)),
      down: face(tex, flipV(r(28, v + 6, 16, 16))),
      west: face(tex, r(0, v + 6, 6, 16), 90),
      east: face(tex, flipH(r(22, v + 6, 6, 16)), 270),
      ...(end === 'north' ? { north: face(tex, flipV(r(6, v, 16, 6))) } : { south: face(tex, r(22, v, 16, 6)) }),
    },
  });
  const leg = (x: number, z: number, v: number) => entityBox([x, 0, z], [x + 3, 3, z + 3], tex, 50, v, 64, [3, 3, 3]);
  return [half(0, 0, 'north'), half(16, 22, 'south'), leg(0, 0, 6), leg(13, 0, 18), leg(0, 29, 0), leg(13, 29, 12)];
}

type V3 = [number, number, number];

/**
 * Block-entity models (chests, pots) are drawn y-up, while entityBox follows the entity convention
 * (model rotated 180° about Z). Unwrap the box at the rotated spot and rotate it back.
 */
function upright(from: V3, to: V3, tex: string, u: number, v: number, size: number, dims?: V3): BlockElement {
  const box = entityBox([16 - to[0], 16 - to[1], from[2]], [16 - from[0], 16 - from[1], to[2]], tex, u, v, size, dims);
  return { ...box, rotation: { origin: [8, 8, 8], axis: 'z', angle: 180 } };
}

/** Single chest: base 14×10×14, lid 14×5×14 and the latch, front facing south. */
export function chestElements(tex: string): BlockElement[] {
  return [
    upright([1, 0, 1], [15, 10, 15], tex, 0, 19, 64),
    upright([1, 9, 1], [15, 14, 15], tex, 0, 0, 64),
    upright([7, 7, 15], [9, 11, 16], tex, 0, 0, 64, [2, 4, 1]),
  ];
}

/**
 * Decorated pot: a 14×16×14 body whose four sides show the brick or sherd patterns
 * (`sides` in pot_decorations order: back, left, right, front), with a neck and rim on top.
 */
export function potElements(base: string, sides: string[]): BlockElement[] {
  const side = (i: number) => face(sides[i] ?? sides[0], [1, 0, 15, 16]);
  // neck and rim parts are flipped upside down (rotated 180° about X) in the vanilla model
  const flipped = (el: BlockElement, y: number): BlockElement => ({
    ...el,
    rotation: { origin: [8, y, 8], axis: 'y', angle: 180 },
  });
  return [
    {
      from: [1, 0, 1],
      to: [15, 16, 15],
      faces: {
        north: side(0),
        west: side(1),
        east: side(2),
        south: side(3),
        up: face(base, [7, 6.5, 14, 13.5]),
        down: face(base, [0, 6.5, 7, 13.5]),
      },
    },
    flipped(entityBox([5, 16, 5], [11, 17, 11], base, 0, 5, 32, [6, 1, 6]), 16.5),
    flipped(entityBox([4.1, 17, 4.1], [11.9, 20, 11.9], base, 0, 0, 32, [8, 3, 8]), 18.5),
  ];
}

/** Mirrored box (vanilla `.mirror()`): faces flipped horizontally, east and west swapped. */
export function mirrorBox(el: BlockElement): BlockElement {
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

/**
 * A box from a vanilla entity model (y down, `addBox(x, y, z, w, h, d)` at texture offset u/v),
 * in our space: x and y flipped (like the rendered entity), shifted by `at`.
 */
function vanillaBox(
  x: number,
  y: number,
  z: number,
  w: number,
  h: number,
  d: number,
  tex: string,
  u: number,
  v: number,
  size: number,
  at: V3,
  mirror = false,
): BlockElement {
  const box = entityBox(
    [at[0] - x - w, at[1] - y - h, at[2] + z],
    [at[0] - x, at[1] - y, at[2] + z + d],
    tex,
    u,
    v,
    size,
    [w, h, d],
  );
  return mirror ? mirrorBox(box) : box;
}

/**
 * Ender dragon head (vanilla DragonHeadModel on the 256×256 dragon texture): head, snout, jaw,
 * two scales and nostrils, turned like the other heads (snout towards +z).
 */
export function dragonHeadElements(tex: string): BlockElement[] {
  const at: V3 = [8, 8, 10];
  const S = 256;
  return asItem([
    vanillaBox(-6, -1, -24, 12, 5, 16, tex, 176, 44, S, at),
    vanillaBox(-8, -8, -10, 16, 16, 16, tex, 112, 30, S, at),
    vanillaBox(-5, -12, -4, 2, 4, 6, tex, 0, 0, S, at, true),
    vanillaBox(-5, -3, -22, 2, 2, 4, tex, 112, 0, S, at, true),
    vanillaBox(3, -12, -4, 2, 4, 6, tex, 0, 0, S, at),
    vanillaBox(3, -3, -22, 2, 2, 4, tex, 112, 0, S, at),
    // jaw: offset (0, 4, -8) from the head
    vanillaBox(-6, 4, -24, 12, 4, 16, tex, 176, 65, S, at),
  ]);
}

/** Dye colours as the game tints banner layers with them. */
export const DYE_COLORS: Record<string, number> = {
  white: 0xf9fffe,
  orange: 0xf9801d,
  magenta: 0xc74ebd,
  light_blue: 0x3ab3da,
  yellow: 0xfed83d,
  lime: 0x80c71f,
  pink: 0xf38baa,
  gray: 0x474f52,
  light_gray: 0x9d9d97,
  cyan: 0x169c9c,
  purple: 0x8932b8,
  blue: 0x3c44aa,
  brown: 0x835432,
  green: 0x5e7c16,
  red: 0xb02e26,
  black: 0x1d1d21,
};

/**
 * `entityBox` lays a box out like the game's entity models turned 180° about z (upright, front
 * towards -z). Items show block entities turned 180° about x instead (front towards +z): the same
 * plus half a turn about the vertical axis.
 */
export const HALF_TURN = [-1, 0, 0, 16, 0, 1, 0, 0, 0, 0, -1, 16];
export function asItem(elements: BlockElement[]): BlockElement[] {
  return elements.map((el) => ({ ...el, matrix: HALF_TURN }));
}

/** A box given in the game's entity model space (pixels, y down), upright like `entityBox` expects. */
function entityPart(from: V3, to: V3, tex: string, u: number, v: number, scale: number, at: V3): BlockElement {
  return entityBox(
    [at[0] - to[0] * scale, at[1] - to[1] * scale, at[2] + from[2] * scale],
    [at[0] - from[0] * scale, at[1] - from[1] * scale, at[2] + to[2] * scale],
    tex,
    u,
    v,
    64,
    [to[0] - from[0], to[1] - from[1], to[2] - from[2]],
  );
}

/**
 * Standing banner as the game builds it (item: 2/3 size): a 2×42 pole, a 20×2 bar and the 20×40
 * cloth hanging from it, then one coloured copy of the cloth per layer (the base colour first, then
 * the patterns), each tinted through its tint index.
 */
export function bannerElements(base: string, layers: { texture: string }[]): BlockElement[] {
  const scale = 2 / 3;
  const at: V3 = [8, 0, 8];
  const flag = (texture: string) => entityPart([-10, -44, -2], [10, -4, -1], texture, 0, 0, scale, at);
  const tinted = (el: BlockElement, index: number): BlockElement => ({
    ...el,
    faces: Object.fromEntries(
      Object.entries(el.faces).map(([name, f]) => [name, f ? { ...f, tintindex: index } : f]),
    ) as BlockElement['faces'],
  });
  return asItem([
    entityPart([-1, -42, -1], [1, 0, 1], base, 44, 0, scale, at),
    entityPart([-10, -44, -1], [10, -42, 1], base, 0, 42, scale, at),
    flag(base),
    ...layers.map((l, i) => tinted(flag(l.texture), i)),
  ]);
}

/** The copper golem statue in its standing pose (the item's default), from the game's model. */
export function copperGolemElements(tex: string): BlockElement[] {
  const at: V3 = [8, 0, 8];
  const box = (from: V3, to: V3, u: number, v: number) => entityPart(from, to, tex, u, v, 1, at);
  return asItem([
    box([-4, -11, -3], [4, -5, 3], 0, 15), // body
    box([-4, -16, -5], [4, -11, 5], 0, 0), // head
    box([-1, -13, -6], [1, -10, -4], 56, 0), // nose
    box([-1, -20, -1], [1, -16, 1], 37, 8), // antenna
    box([-2, -24, -2], [2, -20, 2], 37, 0), // antenna tip
    box([-7, -12, -2], [-4, -2, 2], 36, 16), // right arm
    box([4, -12, -2], [7, -2, 2], 50, 16), // left arm
    box([-4, -5, -2], [0, 0, 2], 0, 27), // right leg
    box([0, -5, -2], [4, 0, 2], 16, 27), // left leg
  ]);
}

/** Half a turn about y at the origin: with `vanillaBox`'s flip of x and y, the game's `scale(1, -1, -1)`. */
const TURN_Y = [-1, 0, 0, 0, 0, 1, 0, 0, 0, 0, -1, 0];
const inItemFrame = (els: BlockElement[]) => els.map((e) => ({ ...e, matrix: TURN_Y }));

/**
 * The shield as the game draws it held (ShieldModel under `scale(1, -1, -1)` at the item's origin, which
 * its third-person transforms expect): the 12×22×1 plate and the 2×6×6 handle.
 */
export function shieldHandElements(tex: string): BlockElement[] {
  const o: V3 = [0, 0, 0];
  return inItemFrame([
    vanillaBox(-6, -11, -2, 12, 22, 1, tex, 0, 0, 64, o),
    vanillaBox(-1, -3, -1, 2, 6, 6, tex, 26, 0, 64, o),
  ]);
}

/** The trident held (TridentModel on its 32×32 texture, in the same frame as the shield). */
export function tridentElements(tex: string): BlockElement[] {
  const o: V3 = [0, 0, 0];
  return inItemFrame([
    vanillaBox(-0.5, 2, -0.5, 1, 25, 1, tex, 0, 6, 32, o),
    vanillaBox(-1.5, 0, -0.5, 3, 2, 1, tex, 4, 0, 32, o),
    vanillaBox(-2.5, -3, -0.5, 1, 4, 1, tex, 4, 3, 32, o),
    vanillaBox(-0.5, -4, -0.5, 1, 4, 1, tex, 0, 0, 32, o),
    vanillaBox(1.5, -3, -0.5, 1, 4, 1, tex, 4, 3, 32, o, true),
  ]);
}
