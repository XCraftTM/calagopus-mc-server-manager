import { useEffect, useRef, useState } from 'react';
import { useServerStore } from '@/stores/server.ts';
import { assetUrl, skinUrl } from '../lib/api.ts';
import { hasHat, loadImage, makeCanvas } from '../lib/textures.ts';
import type { BlockElement } from '../lib/types.ts';
import { entityBox, renderBlock } from '../render/block.ts';

const DEFAULT_SKINS = ['steve', 'alex', 'ari', 'efe', 'kai', 'makena', 'noor', 'sunny', 'zuri'];

/** Java's UUID#hashCode, used by the game to pick a default skin. */
function uuidHash(uuid: string) {
  const hex = uuid.replace(/-/g, '');
  if (hex.length !== 32) return 0;
  const msb = BigInt(`0x${hex.slice(0, 16)}`);
  const lsb = BigInt(`0x${hex.slice(16)}`);
  const x = msb ^ lsb;
  return Number(BigInt.asIntN(32, (x >> 32n) ^ x));
}

function defaultSkin(uuid: string) {
  const h = Math.abs(uuidHash(uuid)) % (DEFAULT_SKINS.length * 2);
  const name = DEFAULT_SKINS[h % DEFAULT_SKINS.length];
  const slim = h >= DEFAULT_SKINS.length;
  return `assets/minecraft/textures/entity/player/${slim ? 'slim' : 'wide'}/${name}.png`;
}

/** Loads a player's skin, falling back to the default skin the game would assign. */
export function useSkin(uuid: string, name?: string | null, texture?: string | null) {
  const server = useServerStore((s) => s.server.uuid);
  const [img, setImg] = useState<HTMLImageElement | null>(null);
  useEffect(() => {
    let alive = true;
    loadImage(skinUrl(server, uuid, name, texture)).then(async (skin) => {
      const final =
        skin ??
        (await loadImage(assetUrl(server, defaultSkin(uuid)))) ??
        (await loadImage(assetUrl(server, 'assets/minecraft/textures/entity/steve.png')));
      if (alive) setImg(final);
    });
    return () => {
      alive = false;
    };
  }, [server, uuid, name, texture]);
  return img;
}

const heads = new Map<string, string>();

export function PlayerHead({
  uuid,
  name,
  texture,
  size = 32,
  className,
}: {
  uuid: string;
  name?: string | null;
  texture?: string | null;
  size?: number;
  className?: string;
}) {
  const skin = useSkin(uuid, name, texture);
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => {
    if (!skin) return;
    const key = skin.src;
    const cached = heads.get(key);
    if (cached) {
      setSrc(cached);
      return;
    }
    const k = skin.naturalWidth / 64;
    const { canvas, ctx } = makeCanvas(72, 72);
    ctx.drawImage(skin, 8 * k, 8 * k, 8 * k, 8 * k, 4, 4, 64, 64);
    if (skin.naturalHeight === skin.naturalWidth || hasHat(skin))
      ctx.drawImage(skin, 40 * k, 8 * k, 8 * k, 8 * k, 0, 0, 72, 72);
    const url = canvas.toDataURL();
    heads.set(key, url);
    setSrc(url);
  }, [skin]);
  return (
    <span className={`mcm-head ${className ?? ''}`} style={{ width: size, height: size }}>
      {src && <img src={src} alt={name ?? ''} width={size} height={size} draggable={false} />}
    </span>
  );
}

const isHat = (e: BlockElement) => e.faces.north?.uv?.[0] === (32 + 8) * 0.25 && e.faces.north?.uv?.[1] === 8 * 0.25;

function isSlim(skin: HTMLImageElement) {
  if (skin.naturalHeight < skin.naturalWidth) return false;
  const k = skin.naturalWidth / 64;
  const { ctx } = makeCanvas(skin.naturalWidth, skin.naturalHeight);
  ctx.drawImage(skin, 0, 0);
  return ctx.getImageData(Math.floor(54 * k), Math.floor(20 * k), 1, 1).data[3] === 0;
}

function playerElements(skin: string, legacy: boolean, slim: boolean, pose: number): BlockElement[] {
  const aw = slim ? 3 : 4;
  // model space: feet at y=-8, head top at y=24, facing north (-z)
  const rot = (origin: [number, number, number], angle: number) => ({ origin, axis: 'x' as const, angle });
  const tex = 64;
  const parts: BlockElement[] = [
    entityBox([4, 16, 4], [12, 24, 12], skin, 0, 0, tex),
    entityBox([4, 4, 6], [12, 16, 10], skin, 16, 16, tex),
    { ...entityBox([12, 4, 6], [12 + aw, 16, 10], skin, 40, 16, tex), rotation: rot([14, 15, 8], -pose) },
    {
      ...entityBox([4 - aw, 4, 6], [4, 16, 10], skin, legacy ? 40 : 32, legacy ? 16 : 48, tex),
      rotation: rot([2, 15, 8], pose),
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
        rotation: rot([14, 15, 8], -pose),
      },
      {
        ...entityBox([4 - aw - o, 4 - o, 6 - o], [4 + o, 16 + o, 10 + o], skin, 48, 48, tex, [aw, 12, 4]),
        rotation: rot([2, 15, 8], pose),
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

/** Interactive 3D player model; drag to rotate. */
export function PlayerModel({
  uuid,
  name,
  texture,
  size = 280,
}: {
  uuid: string;
  name?: string | null;
  texture?: string | null;
  size?: number;
}) {
  const skin = useSkin(uuid, name, texture);
  const ref = useRef<HTMLCanvasElement>(null);
  const [yaw, setYaw] = useState(212);
  const [pitch, setPitch] = useState(18);
  const [pose, setPose] = useState(0);
  const drag = useRef<{ x: number; y: number; yaw: number; pitch: number } | null>(null);

  useEffect(() => {
    let raf = 0;
    const start = performance.now();
    let last = 0;
    const loop = (now: number) => {
      // ~24 fps is plenty for the idle swing
      if (now - last > 40) {
        last = now;
        setPose(Math.round(Math.sin((now - start) / 900) * 120) / 10);
      }
      raf = requestAnimationFrame(loop);
    };
    raf = requestAnimationFrame(loop);
    return () => cancelAnimationFrame(raf);
  }, []);

  useEffect(() => {
    if (!skin || !ref.current) return;
    const legacy = skin.naturalHeight * 2 === skin.naturalWidth;
    const elements = playerElements(skin.src, legacy, isSlim(skin), pose);
    const textures = new Map([[skin.src, skin]]);
    const canvas = renderBlock(
      {
        elements: legacy && !hasHat(skin) ? elements.filter((e) => !isHat(e)) : elements,
        gui: { rotation: [pitch, yaw, 0], translation: [0, 0, 0], scale: [0.46, 0.46, 0.46] },
        textures,
        tint: () => null,
      },
      size * (window.devicePixelRatio > 1 ? 2 : 1),
    );
    const target = ref.current;
    target.width = canvas.width;
    target.height = canvas.height;
    const ctx = target.getContext('2d')!;
    ctx.imageSmoothingEnabled = false;
    ctx.clearRect(0, 0, target.width, target.height);
    ctx.drawImage(canvas, 0, 0);
  }, [skin, yaw, pitch, pose, size]);

  return (
    <canvas
      ref={ref}
      className='mcm-player-model'
      style={{ width: size, height: size, cursor: 'grab', touchAction: 'none' }}
      onPointerDown={(e) => {
        (e.target as HTMLElement).setPointerCapture(e.pointerId);
        drag.current = { x: e.clientX, y: e.clientY, yaw, pitch };
      }}
      onPointerMove={(e) => {
        if (!drag.current) return;
        setYaw(drag.current.yaw - (e.clientX - drag.current.x) * 0.8);
        setPitch(Math.max(-60, Math.min(60, drag.current.pitch + (e.clientY - drag.current.y) * 0.5)));
      }}
      onPointerUp={() => {
        drag.current = null;
      }}
    />
  );
}
