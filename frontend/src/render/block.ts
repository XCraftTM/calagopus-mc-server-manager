import { makeCanvas, tintCanvas } from '../lib/textures.ts';
import type { BlockElement, BlockFace } from '../lib/types.ts';

type V3 = [number, number, number];
type FaceName = 'north' | 'south' | 'east' | 'west' | 'up' | 'down';

export interface BlockRenderInput {
  elements: BlockElement[];
  gui: { rotation?: number[]; translation?: number[]; scale?: number[] } | null;
  textures: Map<string, TextureSource>;
  /** tint color per tintindex (0xRRGGBB) */
  tint: (index: number) => number | null;
  /**
   * Centre the drawn model and scale it to cover this share of the icon (models whose display
   * transform doesn't fit our projection, such as beds).
   */
  fit?: number;
}

/** Images, or generated canvases (recoloured trims; `data-volatile` ones change every frame and aren't cached). */
export type TextureSource = HTMLImageElement | HTMLCanvasElement;

const canvasIds = new WeakMap<HTMLCanvasElement, number>();
let nextCanvasId = 0;
function sourceKey(img: TextureSource) {
  if (img instanceof HTMLImageElement) return img.src;
  let id = canvasIds.get(img);
  if (id === undefined) {
    id = nextCanvasId++;
    canvasIds.set(img, id);
  }
  return `canvas:${id}`;
}

const DEG = Math.PI / 180;

/** Cropped, tinted and shaded face textures (shared across renders). */
const tiles = new Map<string, HTMLCanvasElement>();

function rotX(v: V3, a: number): V3 {
  const c = Math.cos(a),
    s = Math.sin(a);
  return [v[0], v[1] * c - v[2] * s, v[1] * s + v[2] * c];
}
function rotY(v: V3, a: number): V3 {
  const c = Math.cos(a),
    s = Math.sin(a);
  return [v[0] * c + v[2] * s, v[1], -v[0] * s + v[2] * c];
}
function rotZ(v: V3, a: number): V3 {
  const c = Math.cos(a),
    s = Math.sin(a);
  return [v[0] * c - v[1] * s, v[0] * s + v[1] * c, v[2]];
}

function defaultUv(face: FaceName, f: V3, t: V3): [number, number, number, number] {
  switch (face) {
    case 'down':
      return [f[0], 16 - t[2], t[0], 16 - f[2]];
    case 'up':
      return [f[0], f[2], t[0], t[2]];
    case 'north':
      return [16 - t[0], 16 - t[1], 16 - f[0], 16 - f[1]];
    case 'south':
      return [f[0], 16 - t[1], t[0], 16 - f[1]];
    case 'west':
      return [f[2], 16 - t[1], t[2], 16 - f[1]];
    case 'east':
      return [16 - t[2], 16 - t[1], 16 - f[2], 16 - f[1]];
  }
}

/** Texture corners (top-left, top-right, bottom-right, bottom-left) in model space. */
function corners(face: FaceName, f: V3, t: V3): [V3, V3, V3, V3] {
  const [x0, y0, z0] = f;
  const [x1, y1, z1] = t;
  switch (face) {
    case 'up':
      return [
        [x0, y1, z0],
        [x1, y1, z0],
        [x1, y1, z1],
        [x0, y1, z1],
      ];
    case 'down':
      return [
        [x0, y0, z1],
        [x1, y0, z1],
        [x1, y0, z0],
        [x0, y0, z0],
      ];
    case 'north':
      return [
        [x1, y1, z0],
        [x0, y1, z0],
        [x0, y0, z0],
        [x1, y0, z0],
      ];
    case 'south':
      return [
        [x0, y1, z1],
        [x1, y1, z1],
        [x1, y0, z1],
        [x0, y0, z1],
      ];
    case 'west':
      return [
        [x0, y1, z0],
        [x0, y1, z1],
        [x0, y0, z1],
        [x0, y0, z0],
      ];
    case 'east':
      return [
        [x1, y1, z1],
        [x1, y1, z0],
        [x1, y0, z0],
        [x1, y0, z1],
      ];
  }
}

const SHADE: Record<FaceName, number> = { up: 1, down: 0.5, north: 0.8, south: 0.8, west: 0.6, east: 0.6 };

function elementRotate(v: V3, rot: BlockElement['rotation']): V3 {
  if (!rot || !rot.angle) return v;
  const o = rot.origin;
  let p: V3 = [v[0] - o[0], v[1] - o[1], v[2] - o[2]];
  const a = rot.angle * DEG;
  p = rot.axis === 'x' ? rotX(p, a) : rot.axis === 'y' ? rotY(p, a) : rotZ(p, a);
  if (rot.rescale) {
    const s = 1 / Math.cos(Math.abs(rot.angle) * DEG);
    if (rot.axis !== 'x') p[0] *= s;
    if (rot.axis !== 'y') p[1] *= s;
    if (rot.axis !== 'z') p[2] *= s;
  }
  return [p[0] + o[0], p[1] + o[1], p[2] + o[2]];
}

function applyMatrix(v: V3, m: number[] | undefined): V3 {
  if (!m) return v;
  return [
    m[0] * v[0] + m[1] * v[1] + m[2] * v[2] + m[3],
    m[4] * v[0] + m[5] * v[1] + m[6] * v[2] + m[7],
    m[8] * v[0] + m[9] * v[1] + m[10] * v[2] + m[11],
  ];
}

const det = (m: number[]) =>
  m[0] * (m[5] * m[10] - m[6] * m[9]) - m[1] * (m[4] * m[10] - m[6] * m[8]) + m[2] * (m[4] * m[9] - m[5] * m[8]);

type ScreenPoint = { x: number; y: number; z: number };

/** One visible face projected to the screen: its corners in texture order and its texture crop. */
export interface ProjectedFace {
  /** top-left, top-right, bottom-right, bottom-left of the texture crop; z grows towards the viewer */
  corners: [ScreenPoint, ScreenPoint, ScreenPoint, ScreenPoint];
  depth: number;
  img: TextureSource;
  /** crop of the texture in its pixels */
  crop: [number, number, number, number];
  tint: number | null;
  shade: number;
}

/**
 * Projects a model's visible faces to a `size` × `size` screen, as the game's item display
 * transform shows it (the viewer looks at -Z with +Y up).
 */
export function projectFaces(input: BlockRenderInput, size: number, units = 16): ProjectedFace[] {
  const rot = input.gui?.rotation ?? [30, 225, 0];
  const scale = input.gui?.scale ?? [0.625, 0.625, 0.625];
  const trans = input.gui?.translation ?? [0, 0, 0];
  const px = size / units;

  const transform = (v: V3): V3 => {
    // the game's item display transform: scale, then rotate (Z, then Y, then X; right-handed),
    // then move; the viewer looks at -Z with +Y up
    let p: V3 = [(v[0] - 8) * scale[0], (v[1] - 8) * scale[1], (v[2] - 8) * scale[2]];
    p = rotZ(p, (rot[2] ?? 0) * DEG);
    p = rotY(p, (rot[1] ?? 0) * DEG);
    p = rotX(p, (rot[0] ?? 0) * DEG);
    return [p[0] + trans[0], p[1] + trans[1], p[2] + trans[2]];
  };
  // a negative GUI scale mirrors the model
  const mirrored = Math.sign(scale[0] * scale[1] * scale[2]) || 1;
  const toScreen = (v: V3): ScreenPoint => ({ x: size / 2 + v[0] * px, y: size / 2 - v[1] * px, z: v[2] * px });

  const out: ProjectedFace[] = [];
  for (const el of input.elements) {
    for (const [name, face] of Object.entries(el.faces) as [FaceName, BlockFace][]) {
      if (!face || !face.texture) continue;
      const img = input.textures.get(face.texture);
      if (!img) continue;
      const model = corners(name, el.from, el.to).map((c) => applyMatrix(elementRotate(c, el.rotation), el.matrix));
      const pts = model.map(transform).map(toScreen);
      // back-face culling: faces seen from outside wind clockwise on screen (mirroring flips that)
      const area = (pts[1].x - pts[0].x) * (pts[2].y - pts[0].y) - (pts[1].y - pts[0].y) * (pts[2].x - pts[0].x);
      if (area * (el.matrix && det(el.matrix) < 0 ? -mirrored : mirrored) <= 1e-6) continue;

      const r = ((face.rotation ?? 0) / 90) & 3;
      // rotate which corner the texture's top-left maps to
      let [tl, tr, br, bl] = [0, 1, 2, 3].map((i) => pts[(i + r) % 4]);
      let [u0, v0, u1, v1] = face.uv ?? defaultUv(name, el.from, el.to);
      if (u0 > u1) {
        // mirrored horizontally
        [u0, u1] = [u1, u0];
        [tl, tr, br, bl] = [tr, tl, bl, br];
      }
      if (v0 > v1) {
        // mirrored vertically
        [v0, v1] = [v1, v0];
        [tl, tr, br, bl] = [bl, br, tr, tl];
      }
      const image = img instanceof HTMLImageElement;
      const fw = image ? img.naturalWidth : img.width;
      const s = fw / 16;
      // animated textures are frames stacked vertically; show the first
      const frameH = Math.min(image ? img.naturalHeight : img.height, fw);
      const sx = u0 * s,
        sy = Math.min(v0 * s, frameH - 1);
      const sw = Math.max(1, (u1 - u0) * s),
        sh = Math.max(1, Math.min((v1 - v0) * s, frameH - sy));
      out.push({
        corners: [tl, tr, br, bl],
        depth: pts.reduce((a, p) => a + p.z, 0) / 4,
        img,
        crop: [sx, sy, sw, sh],
        tint: face.tintindex !== undefined && face.tintindex >= 0 ? input.tint(face.tintindex) : null,
        shade: el.shade === false ? 1 : SHADE[name],
      });
    }
  }
  if (input.fit && out.length) {
    // corner objects are shared between faces, so moving each once moves every face
    const all = new Set(out.flatMap((q) => q.corners));
    const xs = [...all].map((p) => p.x),
      ys = [...all].map((p) => p.y);
    const [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
    const k = (size * input.fit) / Math.max(x1 - x0, y1 - y0, 1e-6);
    for (const p of all) {
      p.x = size / 2 + (p.x - (x0 + x1) / 2) * k;
      p.y = size / 2 + (p.y - (y0 + y1) / 2) * k;
      p.z *= k;
    }
  }
  return out;
}

/** Renders a block model as Minecraft draws it in inventories. */
export function renderBlock(input: BlockRenderInput, size: number, units = 16): HTMLCanvasElement {
  const { canvas, ctx } = makeCanvas(size, size);
  // painter's algorithm: back to front
  const faces = projectFaces(input, size, units).sort((a, b) => a.depth - b.depth);
  for (const { corners: c, img, crop, tint, shade } of faces) {
    const [A, B, , C] = c;
    const [sx, sy, sw, sh] = crop;
    const volatile = !(img instanceof HTMLImageElement) && img.dataset.volatile !== undefined;
    const key = `${sourceKey(img)}|${sx},${sy},${sw},${sh}|${tint}|${shade}`;
    let tile = volatile ? undefined : tiles.get(key);
    if (!tile) {
      const made = makeCanvas(sw, sh);
      made.ctx.drawImage(img, sx, sy, sw, sh, 0, 0, made.canvas.width, made.canvas.height);
      tintCanvas(made.canvas, tint, shade);
      tile = made.canvas;
      if (!volatile) {
        if (tiles.size > 4000) tiles.clear();
        tiles.set(key, tile);
      }
    }
    ctx.save();
    // slight overdraw hides seams between faces
    const ex = 1.0 + 0.6 / Math.max(1, Math.hypot(B.x - A.x, B.y - A.y));
    const ey = 1.0 + 0.6 / Math.max(1, Math.hypot(C.x - A.x, C.y - A.y));
    ctx.setTransform((B.x - A.x) * ex, (B.y - A.y) * ex, (C.x - A.x) * ey, (C.y - A.y) * ey, A.x, A.y);
    ctx.imageSmoothingEnabled = false;
    ctx.drawImage(tile, 0, 0, tile.width, tile.height, 0, 0, 1, 1);
    ctx.restore();
  }
  return canvas;
}

/** Box with Minecraft entity-model UV unwrapping (u, v = texture origin in pixels; w, h, d = box size). */
export function entityBox(
  from: V3,
  to: V3,
  texture: string,
  u: number,
  v: number,
  texSize: number,
  dims?: V3,
): BlockElement {
  const [w, h, d] = dims ?? [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
  const k = 16 / texSize;
  const rect = (x: number, y: number, rw: number, rh: number): [number, number, number, number] => [
    x * k,
    y * k,
    (x + rw) * k,
    (y + rh) * k,
  ];
  return {
    from,
    to,
    faces: {
      up: { texture, uv: rect(u + d, v, w, d) },
      down: { texture, uv: rect(u + d + w, v, w, d) },
      east: { texture, uv: rect(u, v + d, d, h) },
      north: { texture, uv: rect(u + d, v + d, w, h) },
      west: { texture, uv: rect(u + d + w, v + d, d, h) },
      south: { texture, uv: rect(u + d + w + d, v + d, w, h) },
    },
  };
}
