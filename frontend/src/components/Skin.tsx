import { useEffect, useMemo, useRef, useState } from 'react';
import { useServerStore } from '@/stores/server.ts';
import { assetUrl, skinUrl } from '../lib/api.ts';
import { usePrefersReducedMotion } from '../lib/browser.ts';
import { hasHat, loadImage, makeCanvas } from '../lib/textures.ts';
import type { Equipment, ItemView } from '../lib/types.ts';
import type { TextureSource } from '../render/block.ts';
import { renderModel } from '../render/gl.ts';
import { isHat, isSlim, playerElements } from '../render/player.ts';
import { glintTextures, loadWorn, type Worn, wornElements } from '../render/worn.ts';

const DEFAULT_SKINS = ['steve', 'alex', 'ari', 'efe', 'kai', 'makena', 'noor', 'sunny', 'zuri'];

/** Java's UUID#hashCode, used by the game to pick a default skin. */
function uuidHash(uuid: string) {
  const hex = uuid.replace(/-/g, '');
  if (!/^[0-9a-f]{32}$/i.test(hex)) return 0;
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

/** Interactive 3D player model with its armor and held items; drag to rotate. */
export function PlayerModel({
  uuid,
  name,
  texture,
  size = 280,
  equipment,
  mainHand,
}: {
  uuid: string;
  name?: string | null;
  texture?: string | null;
  size?: number;
  equipment?: Equipment | null;
  mainHand?: ItemView | null;
}) {
  const server = useServerStore((s) => s.server.uuid);
  const skin = useSkin(uuid, name, texture);
  const [worn, setWorn] = useState<Worn | null>(null);
  const wornKey = [equipment?.head, equipment?.chest, equipment?.legs, equipment?.feet, equipment?.offhand, mainHand]
    .map((i) => i?.raw ?? '')
    .join('\n');
  const ref = useRef<HTMLCanvasElement>(null);
  const [yaw, setYaw] = useState(212);
  const [pitch, setPitch] = useState(18);
  const [pose, setPose] = useState(0);
  // animation clock for the enchantment glint (only ticks while something glints)
  const [clock, setClock] = useState(0);
  const glinting = useRef(false);
  const drag = useRef<{ x: number; y: number; yaw: number; pitch: number } | null>(null);

  // the idle swing and the glint only run while the model can be seen, and not at all when the system
  // asks for less motion (the model stands still, the glint shows its first frame)
  const reduceMotion = usePrefersReducedMotion();
  const [onScreen, setOnScreen] = useState(true);
  useEffect(() => {
    const target = ref.current;
    if (!target || typeof IntersectionObserver === 'undefined') return;
    const observer = new IntersectionObserver(([entry]) => setOnScreen(entry.isIntersecting));
    observer.observe(target);
    return () => observer.disconnect();
  }, []);
  useEffect(() => {
    if (reduceMotion) {
      setPose(0);
      return;
    }
    if (!onScreen) return;
    let raf = 0;
    const start = performance.now();
    let last = 0;
    const loop = (now: number) => {
      // ~24 fps is plenty for the idle swing
      if (now - last > 40) {
        last = now;
        setPose(Math.round(Math.sin((now - start) / 900) * 120) / 10);
        if (glinting.current) setClock(now);
      }
      raf = requestAnimationFrame(loop);
    };
    raf = requestAnimationFrame(loop);
    return () => cancelAnimationFrame(raf);
  }, [reduceMotion, onScreen]);

  useEffect(() => {
    if (!equipment && !mainHand) {
      setWorn(null);
      return;
    }
    let alive = true;
    loadWorn(server, equipment ?? null, mainHand ?? null)
      .then((w) => alive && setWorn(w))
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [server, wornKey]);

  const slim = useMemo(() => (skin ? isSlim(skin) : false), [skin]);

  useEffect(() => {
    if (!skin || !ref.current) return;
    const legacy = skin.naturalHeight * 2 === skin.naturalWidth;
    const body = playerElements(skin.src, legacy, slim, pose, { right: !!worn?.mainHand, left: !!worn?.offHand });
    const extra = worn ? wornElements(worn, pose, slim) : null;
    const textures = new Map<string, TextureSource>([[skin.src, skin], ...(worn?.textures ?? [])]);
    glinting.current = !!extra?.glint.length;
    if (worn && extra?.glint.length) for (const [k, v] of glintTextures(worn, extra.glint, clock)) textures.set(k, v);
    const canvas = renderModel(
      {
        elements: [...(legacy && !hasHat(skin) ? body.filter((e) => !isHat(e)) : body), ...(extra?.elements ?? [])],
        gui: { rotation: [pitch, -yaw, 0], translation: [0, 0, 0], scale: [0.43, 0.43, 0.43] },
        textures,
        tint: extra?.tint ?? (() => null),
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
  }, [skin, slim, worn, yaw, pitch, pose, clock, size]);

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
