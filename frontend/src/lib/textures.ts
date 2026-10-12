import { assetUrl } from './api.ts';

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

export const loadAsset = (server: string, path: string) => loadImage(assetUrl(server, path));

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
