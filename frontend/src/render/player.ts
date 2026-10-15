// The player model in entity space: feet at y=-8, head top at y=24, facing north (-z).
import { makeCanvas } from '../lib/textures.ts';
import type { BlockElement } from '../lib/types.ts';
import { entityBox } from './block.ts';

export const isHat = (e: BlockElement) =>
  e.faces.north?.uv?.[0] === (32 + 8) * 0.25 && e.faces.north?.uv?.[1] === 8 * 0.25;

export function isSlim(skin: HTMLImageElement) {
  if (skin.naturalHeight < skin.naturalWidth) return false;
  const k = skin.naturalWidth / 64;
  const { ctx } = makeCanvas(skin.naturalWidth, skin.naturalHeight);
  ctx.drawImage(skin, 0, 0);
  return ctx.getImageData(Math.floor(54 * k), Math.floor(20 * k), 1, 1).data[3] === 0;
}

/**
 * The arms' swing about x: `pose` back and forth, or, holding something, the game's item pose (half
 * the swing, raised 18° forward).
 */
export function armAngles(pose: number, holding: { right: boolean; left: boolean }) {
  return { right: holding.right ? 18 - pose / 2 : -pose, left: holding.left ? 18 + pose / 2 : pose };
}

export function playerElements(
  skin: string,
  legacy: boolean,
  slim: boolean,
  pose: number,
  holding = { right: false, left: false },
): BlockElement[] {
  const aw = slim ? 3 : 4;
  const arms = armAngles(pose, holding);
  // model space: feet at y=-8, head top at y=24, facing north (-z)
  const rot = (origin: [number, number, number], angle: number) => ({ origin, axis: 'x' as const, angle });
  const tex = 64;
  const parts: BlockElement[] = [
    entityBox([4, 16, 4], [12, 24, 12], skin, 0, 0, tex),
    entityBox([4, 4, 6], [12, 16, 10], skin, 16, 16, tex),
    { ...entityBox([12, 4, 6], [12 + aw, 16, 10], skin, 40, 16, tex), rotation: rot([14, 15, 8], arms.right) },
    {
      ...entityBox([4 - aw, 4, 6], [4, 16, 10], skin, legacy ? 40 : 32, legacy ? 16 : 48, tex),
      rotation: rot([2, 15, 8], arms.left),
    },
    { ...entityBox([8, -8, 6], [12, 4, 10], skin, 0, 16, tex), rotation: rot([10, 4, 8], pose) },
    {
      ...entityBox([4, -8, 6], [8, 4, 10], skin, legacy ? 0 : 16, legacy ? 16 : 48, tex),
      rotation: rot([6, 4, 8], -pose),
    },
  ];
  if (!legacy) {
    const o = 0.25;
    parts.push(
      entityBox([4 - 0.5, 16 - 0.5, 4 - 0.5], [12 + 0.5, 24 + 0.5, 12 + 0.5], skin, 32, 0, tex, [8, 8, 8]),
      entityBox([4 - o, 4 - o, 6 - o], [12 + o, 16 + o, 10 + o], skin, 16, 32, tex, [8, 12, 4]),
      {
        ...entityBox([12 - o, 4 - o, 6 - o], [12 + aw + o, 16 + o, 10 + o], skin, 40, 32, tex, [aw, 12, 4]),
        rotation: rot([14, 15, 8], arms.right),
      },
      {
        ...entityBox([4 - aw - o, 4 - o, 6 - o], [4 + o, 16 + o, 10 + o], skin, 48, 48, tex, [aw, 12, 4]),
        rotation: rot([2, 15, 8], arms.left),
      },
      {
        ...entityBox([8 - o, -8 - o, 6 - o], [12 + o, 4 + o, 10 + o], skin, 0, 32, tex, [4, 12, 4]),
        rotation: rot([10, 4, 8], pose),
      },
      {
        ...entityBox([4 - o, -8 - o, 6 - o], [8 + o, 4 + o, 10 + o], skin, 0, 48, tex, [4, 12, 4]),
        rotation: rot([6, 4, 8], -pose),
      },
    );
  } else {
    parts.push(entityBox([4 - 0.5, 16 - 0.5, 4 - 0.5], [12 + 0.5, 24 + 0.5, 12 + 0.5], skin, 32, 0, tex, [8, 8, 8]));
  }
  // the head box UVs assume a 64-wide texture; legacy 64×32 skins use v up to 32 → same coords
  return parts;
}
