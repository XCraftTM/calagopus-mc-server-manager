import { axiosInstance } from '@/api/axios.ts';
import { assetUrl, base, getAssetVersion } from './api.ts';

const images = new Map<string, Promise<HTMLImageElement | null>>();

export function loadImage(url: string): Promise<HTMLImageElement | null> {
  let p = images.get(url);
  if (!p) {
    p = new Promise((resolve) => {
      const img = new Image();
      img.decoding = 'async';
      img.onload = () => resolve(img);
      img.onerror = () => resolve(null);
      img.src = url;
    });
    images.set(url, p);
  }
  return p;
}

/**
 * Textures of the asset stack, fetched in batches: grids of item icons need hundreds at once and
 * one request each runs into the panel's rate limit.
 */
const BATCH = 200;
const assets = new Map<string, Promise<HTMLImageElement | null>>();
const waiting = new Map<string, Map<string, (img: HTMLImageElement | null) => void>>();
let flushTimer = 0;

function decode(base64: string, path: string) {
  const bytes = Uint8Array.from(atob(base64), (c) => c.charCodeAt(0));
  const type = path.endsWith('.png') ? 'image/png' : 'application/octet-stream';
  return loadImage(URL.createObjectURL(new Blob([bytes], { type })));
}

async function fetchBatch(server: string, entries: [string, (img: HTMLImageElement | null) => void][]) {
  try {
    const { data } = await axiosInstance.post<{ files: Record<string, string | null> }>(
      `${base(server)}/assets/files`,
      { paths: entries.map(([p]) => p) },
    );
    // decoded side by side, not one after another
    for (const [path, done] of entries) {
      const file = data.files[path];
      if (file === undefined) loadImage(assetUrl(server, path)).then(done);
      else if (file) decode(file, path).then(done);
      else done(null);
    }
  } catch {
    // one at a time like before
    for (const [path, done] of entries) loadImage(assetUrl(server, path)).then(done);
  }
}

function flush() {
  flushTimer = 0;
  for (const [server, pending] of waiting) {
    const entries = [...pending.entries()];
    for (let i = 0; i < entries.length; i += BATCH) void fetchBatch(server, entries.slice(i, i + BATCH));
  }
  waiting.clear();
}

/** Textures that came with another answer (item models): kept, so nobody asks for them again. */
export function seedAssets(server: string, files: Record<string, string | null>) {
  for (const [path, file] of Object.entries(files)) {
    const key = `${server}|${getAssetVersion()}|${path}`;
    if (!assets.has(key)) assets.set(key, file ? decode(file, path) : Promise.resolve(null));
  }
}

/** Paths already loaded or loading for this server (so answers can leave them out). */
export function knownAssets(server: string, limit = 400): string[] {
  const prefix = `${server}|${getAssetVersion()}|`;
  const out: string[] = [];
  for (const key of assets.keys()) {
    if (key.startsWith(prefix)) out.push(key.slice(prefix.length));
    if (out.length >= limit) break;
  }
  return out;
}

export function loadAsset(server: string, path: string): Promise<HTMLImageElement | null> {
  const key = `${server}|${getAssetVersion()}|${path}`;
  let p = assets.get(key);
  if (!p) {
    p = new Promise((resolve) => {
      let pending = waiting.get(server);
      if (!pending) {
        pending = new Map();
        waiting.set(server, pending);
      }
      pending.set(path, resolve);
      if (!flushTimer) flushTimer = window.setTimeout(flush, 16);
    });
    assets.set(key, p);
  }
  return p;
}

/**
 * Animated textures are vertical strips; the first square frame is used. Returns the source rect
 * scaled so that UVs in 0..16 map onto the texture.
 */
export function frameOf(img: HTMLImageElement) {
  const size = Math.min(img.naturalWidth, img.naturalHeight);
  return { w: img.naturalWidth, h: size, scale: img.naturalWidth / 16 };
}

/** Multiplies RGB channels of a canvas region by a color (0xRRGGBB) and brightness. */
export function tintCanvas(canvas: HTMLCanvasElement, color: number | null, brightness = 1) {
  if ((color === null || color === 0xffffff) && brightness === 1) return;
  const ctx = canvas.getContext('2d', { willReadFrequently: true });
  if (!ctx) return;
  const data = ctx.getImageData(0, 0, canvas.width, canvas.height);
  const r = color === null ? 1 : ((color >> 16) & 255) / 255;
  const g = color === null ? 1 : ((color >> 8) & 255) / 255;
  const b = color === null ? 1 : (color & 255) / 255;
  for (let i = 0; i < data.data.length; i += 4) {
    data.data[i] = data.data[i] * r * brightness;
    data.data[i + 1] = data.data[i + 1] * g * brightness;
    data.data[i + 2] = data.data[i + 2] * b * brightness;
  }
  ctx.putImageData(data, 0, 0);
}

export function makeCanvas(w: number, h: number) {
  const c = document.createElement('canvas');
  c.width = Math.max(1, Math.round(w));
  c.height = Math.max(1, Math.round(h));
  const ctx = c.getContext('2d')!;
  ctx.imageSmoothingEnabled = false;
  return { canvas: c, ctx };
}

/** The game ignores a legacy skin's hat layer when it is completely opaque ("Notch transparency hack"). */
export function hasHat(skin: HTMLImageElement) {
  const k = skin.naturalWidth / 64;
  const { ctx } = makeCanvas(skin.naturalWidth, skin.naturalHeight);
  ctx.drawImage(skin, 0, 0);
  const data = ctx.getImageData(32 * k, 0, 32 * k, 16 * k).data;
  for (let i = 3; i < data.length; i += 4) if (data[i] < 128) return true;
  return false;
}
