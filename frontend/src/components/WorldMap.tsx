import { faCrosshairs, faMinus, faPlus } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { type ReactNode, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { axiosInstance } from '@/api/axios.ts';
import ActionIcon from '@/elements/buttons/ActionIcon.tsx';
import Tooltip from '@/elements/overlays/Tooltip.tsx';
import { useServerStore } from '@/stores/server.ts';
import { tileUrl } from '../lib/api.ts';
import { usePrefersReducedMotion } from '../lib/browser.ts';
import type { RegionInfo } from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';

export interface MapMarker {
  id: string;
  x: number;
  z: number;
  label: string;
  yaw?: number | null;
  icon: ReactNode;
  onClick?: () => void;
  highlight?: boolean;
}

interface Props {
  dimension: string;
  regions: RegionInfo[];
  markers: MapMarker[];
  center?: [number, number];
  /** bumping this forces re-centering even if the user manually panned away */
  focusKey?: number;
  initialZoom?: number;
  height?: number | string;
  onPick?: (x: number, z: number) => void;
  pickLabel?: string;
}

const MIN_ZOOM = 1 / 16;
const MAX_ZOOM = 8;
/** Tiles fetched at once (the server renders a few at a time anyway). */
const CONCURRENCY = 6;
/** Decoded tiles kept in memory (bytes of RGBA). */
const MAX_BYTES = 256 * 1024 * 1024;

const TILE_RETRY_MS = 15_000;
type Tile = { bitmap: ImageBitmap | null; failed: boolean; retryAt?: number; used: number; bytes: number };

/** Smallest server-side tile size that still covers the screen pixels a region takes up. */
function scaleFor(zoom: number) {
  const px = 512 * zoom * (window.devicePixelRatio || 1);
  let s = 1;
  while (s < 16 && 512 / (s * 2) >= px) s *= 2;
  return s;
}

/**
 * Region tiles drawn on one canvas. Tiles load nearest to the middle of the view first, at most a
 * few at a time; ones scrolled out of view before they arrive are cancelled. Decoding happens off
 * the main thread (createImageBitmap), and zoomed out the server sends smaller tiles.
 */
function useTiles(server: string, dimension: string, visible: RegionInfo[], center: [number, number], zoom: number) {
  const tiles = useRef(new Map<string, Tile>());
  /** region → keys of its loaded tiles (any scale or version), for fallbacks while loading */
  const byRegion = useRef(new Map<string, Set<string>>());
  const inflight = useRef(new Map<string, AbortController>());
  const bytes = useRef(0);
  const [tick, setTick] = useState(0);
  const frame = useRef(0);
  const bump = useCallback(() => {
    if (frame.current) return;
    frame.current = requestAnimationFrame(() => {
      frame.current = 0;
      setTick((t) => t + 1);
    });
  }, []);

  const scale = scaleFor(zoom);
  const keyOf = (r: RegionInfo, s: number) => `${dimension}|${r.x}|${r.z}|${r.modified}|${s}`;
  const regionKey = (r: RegionInfo) => `${dimension}|${r.x}|${r.z}`;

  const evict = () => {
    if (bytes.current <= MAX_BYTES) return;
    const keep = new Set(visible.map((r) => keyOf(r, scale)));
    const order = [...tiles.current.entries()].filter(([k]) => !keep.has(k)).sort((a, b) => a[1].used - b[1].used);
    for (const [k, t] of order) {
      if (bytes.current <= MAX_BYTES * 0.8) break;
      t.bitmap?.close();
      bytes.current -= t.bytes;
      tiles.current.delete(k);
      const rk = k.split('|').slice(0, 3).join('|');
      byRegion.current.get(rk)?.delete(k);
    }
  };

  // what to fetch: visible tiles at the current scale, nearest to the middle first
  const wanted = useMemo(() => {
    const [cx, cz] = center;
    return visible
      .map((r) => ({ r, d: Math.hypot(r.x * 512 + 256 - cx, r.z * 512 + 256 - cz) }))
      .sort((a, b) => a.d - b.d)
      .map(({ r }) => r);
  }, [visible, center[0], center[1]]);

  const schedule = useRef<() => void>(() => undefined);
  schedule.current = () => {
    const want = new Map(wanted.map((r) => [keyOf(r, scale), r]));
    // cancel what is no longer on screen
    for (const [k, c] of inflight.current) {
      if (!want.has(k)) {
        c.abort();
        inflight.current.delete(k);
      }
    }
    const now = performance.now();
    for (const [k, r] of want) {
      if (inflight.current.size >= CONCURRENCY) break;
      if (inflight.current.has(k)) continue;
      const existing = tiles.current.get(k);
      if (existing && (!existing.failed || (existing.retryAt ?? Infinity) > now)) continue;
      const controller = new AbortController();
      inflight.current.set(k, controller);
      const s = scale;
      axiosInstance
        .get<Blob>(`${tileUrl(server, dimension, r.x, r.z, r.modified)}&scale=${s}`, {
          responseType: 'blob',
          signal: controller.signal,
        })
        .then((res) => createImageBitmap(res.data))
        .then(
          (bitmap) => {
            const size = bitmap.width * bitmap.height * 4;
            tiles.current.set(k, { bitmap, failed: false, used: performance.now(), bytes: size });
            bytes.current += size;
            const rk = regionKey(r);
            if (!byRegion.current.has(rk)) byRegion.current.set(rk, new Set());
            byRegion.current.get(rk)!.add(k);
            evict();
          },
          () => {
            if (controller.signal.aborted) return;
            // allow transient tile failures to retry after a short cooldown
            tiles.current.set(k, {
              bitmap: null,
              failed: true,
              retryAt: performance.now() + TILE_RETRY_MS,
              used: performance.now(),
              bytes: 0,
            });
          },
        )
        .finally(() => {
          if (inflight.current.get(k) === controller) inflight.current.delete(k);
          bump();
          schedule.current();
        });
    }
  };

  useEffect(() => {
    schedule.current();
  }, [wanted, scale, server, dimension]);

  useEffect(
    () => () => {
      for (const c of inflight.current.values()) c.abort();
      inflight.current.clear();
      for (const t of tiles.current.values()) t.bitmap?.close();
      tiles.current.clear();
      byRegion.current.clear();
      bytes.current = 0;
      if (frame.current) cancelAnimationFrame(frame.current);
    },
    [],
  );

  /** The best loaded bitmap for a region: the current scale, else the closest other one. */
  const bitmapFor = (r: RegionInfo): ImageBitmap | null => {
    const exact = tiles.current.get(keyOf(r, scale));
    if (exact?.bitmap) {
      exact.used = performance.now();
      return exact.bitmap;
    }
    const keys = byRegion.current.get(regionKey(r));
    if (!keys?.size) return null;
    let best: { t: Tile; score: number } | null = null;
    for (const k of keys) {
      const t = tiles.current.get(k);
      if (!t?.bitmap) continue;
      const parts = k.split('|');
      const s = Number(parts[4]);
      // same version first, then the nearest scale (sharper preferred)
      const score =
        (Number(parts[3]) === r.modified ? 0 : 100) + Math.abs(Math.log2(s / scale)) + (s > scale ? 0.5 : 0);
      if (!best || score < best.score) best = { t, score };
    }
    if (best) best.t.used = performance.now();
    return best?.t.bitmap ?? null;
  };

  const done = visible.filter((r) => tiles.current.has(keyOf(r, scale))).length;
  return { bitmapFor, done, tick };
}

/** Pan & zoom map of region tiles (1 px = 1 block at zoom 1). */
export default function WorldMap({
  dimension,
  regions,
  markers,
  center,
  focusKey,
  initialZoom = 1,
  height = 520,
  onPick,
  pickLabel,
}: Props) {
  const { t } = useExtTranslations();
  const server = useServerStore((s) => s.server.uuid);
  const ref = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ w: 800, h: 520 });
  const [view, setView] = useState({ x: center?.[0] ?? 0, z: center?.[1] ?? 0, zoom: initialZoom });
  const [cursor, setCursor] = useState<[number, number] | null>(null);
  const [pick, setPick] = useState<[number, number] | null>(null);
  const drag = useRef<{ sx: number; sy: number; x: number; z: number; moved: boolean } | null>(null);
  // active pointers (mouse, pen, every finger) for panning and pinch zoom
  const pointers = useRef(new Map<number, { x: number; y: number }>());
  const pinch = useRef<{ dist: number; zoom: number; wx: number; wz: number } | null>(null);
  const pinched = useRef(false);
  const viewRef = useRef(view);
  viewRef.current = view;

  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setSize({ w: el.clientWidth, h: el.clientHeight }));
    ro.observe(el);
    setSize({ w: el.clientWidth, h: el.clientHeight });
    return () => ro.disconnect();
  }, []);

  // following a moving centre (the Location tab): short moves glide like the heads do, so the
  // followed head stays put on screen; once the user pans or zooms away we stop snapping back until
  // they recenter, switch dimensions, or pick an explicit focus target
  const followed = useRef<{ dimension: string; focusKey: number | undefined } | null>(null);
  const userPanned = useRef(false);
  const reduceMotion = usePrefersReducedMotion();
  useEffect(() => {
    if (!center) return;
    const from = viewRef.current;
    const sameDimension = followed.current?.dimension === dimension;
    const focusChanged = followed.current?.focusKey !== focusKey;
    followed.current = { dimension, focusKey };
    if (!sameDimension || focusChanged) {
      userPanned.current = false;
    } else if (userPanned.current) {
      return;
    }
    if (!sameDimension || focusChanged || reduceMotion || Math.hypot(center[0] - from.x, center[1] - from.z) > 64) {
      setView((v) => ({ ...v, x: center[0], z: center[1] }));
      return;
    }
    const start = performance.now();
    let raf = 0;
    const step = () => {
      if (userPanned.current) return;
      const t = Math.min(1, (performance.now() - start) / GLIDE_MS);
      setView((v) => ({ ...v, x: from.x + (center[0] - from.x) * t, z: from.z + (center[1] - from.z) * t }));
      if (t < 1) raf = requestAnimationFrame(step);
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  }, [center?.[0], center?.[1], dimension, focusKey, reduceMotion]);

  const toWorld = useCallback(
    (px: number, py: number): [number, number] => [
      view.x + (px - size.w / 2) / view.zoom,
      view.z + (py - size.h / 2) / view.zoom,
    ],
    [view, size],
  );
  const toScreen = (x: number, z: number) => ({
    left: (x - view.x) * view.zoom + size.w / 2,
    top: (z - view.z) * view.zoom + size.h / 2,
  });

  // non-passive wheel listener so the page doesn't scroll while zooming
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const rect = el.getBoundingClientRect();
      const px = e.clientX - rect.left,
        py = e.clientY - rect.top;
      setView((v) => {
        const factor = Math.exp(-e.deltaY * 0.0015);
        const zoom = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, v.zoom * factor));
        const wx = v.x + (px - el.clientWidth / 2) / v.zoom;
        const wz = v.z + (py - el.clientHeight / 2) / v.zoom;
        return { zoom, x: wx - (px - el.clientWidth / 2) / zoom, z: wz - (py - el.clientHeight / 2) / zoom };
      });
    };
    el.addEventListener('wheel', onWheel, { passive: false });
    return () => el.removeEventListener('wheel', onWheel);
  }, []);

  const visible = useMemo(() => {
    const [x0, z0] = toWorld(0, 0);
    const [x1, z1] = toWorld(size.w, size.h);
    return regions.filter((r) => r.x * 512 + 512 >= x0 && r.x * 512 <= x1 && r.z * 512 + 512 >= z0 && r.z * 512 <= z1);
  }, [regions, toWorld, size]);

  // tiles are rendered on demand by the server: show how many of the visible ones have arrived
  const { bitmapFor, done: loadedVisible, tick } = useTiles(server, dimension, visible, [view.x, view.z], view.zoom);
  const loading = visible.length - loadedVisible;

  const canvas = useRef<HTMLCanvasElement>(null);
  useLayoutEffect(() => {
    const el = canvas.current;
    if (!el) return;
    const dpr = window.devicePixelRatio || 1;
    const w = Math.round(size.w * dpr),
      h = Math.round(size.h * dpr);
    if (el.width !== w || el.height !== h) {
      el.width = w;
      el.height = h;
    }
    const ctx = el.getContext('2d');
    if (!ctx) return;
    ctx.clearRect(0, 0, w, h);
    const tile = 512 * view.zoom * dpr;
    for (const r of visible) {
      const bitmap = bitmapFor(r);
      if (!bitmap) continue;
      // whole device pixels on both edges, so neighbouring tiles meet without seams
      const x0 = Math.round(((r.x * 512 - view.x) * view.zoom + size.w / 2) * dpr);
      const y0 = Math.round(((r.z * 512 - view.z) * view.zoom + size.h / 2) * dpr);
      const x1 = Math.round(x0 + tile);
      const y1 = Math.round(y0 + tile);
      ctx.imageSmoothingEnabled = tile < bitmap.width;
      ctx.drawImage(bitmap, x0, y0, x1 - x0, y1 - y0);
    }
  }, [visible, view, size, tick, dimension]);

  const zoomBy = (f: number) => setView((v) => ({ ...v, zoom: Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, v.zoom * f)) }));

  return (
    <div
      ref={ref}
      className='mcm-map'
      style={{ height }}
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture?.(e.pointerId);
        const rect = e.currentTarget.getBoundingClientRect();
        pointers.current.set(e.pointerId, { x: e.clientX - rect.left, y: e.clientY - rect.top });
        const v = viewRef.current;
        if (pointers.current.size === 1) {
          pinched.current = false;
          drag.current = { sx: e.clientX, sy: e.clientY, x: v.x, z: v.z, moved: false };
        } else if (pointers.current.size === 2) {
          // second finger: switch from panning to pinching around the midpoint
          const [a, b] = [...pointers.current.values()];
          const mx = (a.x + b.x) / 2,
            my = (a.y + b.y) / 2;
          pinch.current = {
            dist: Math.max(1, Math.hypot(a.x - b.x, a.y - b.y)),
            zoom: v.zoom,
            wx: v.x + (mx - rect.width / 2) / v.zoom,
            wz: v.z + (my - rect.height / 2) / v.zoom,
          };
          pinched.current = true;
          drag.current = null;
        }
      }}
      onPointerMove={(e) => {
        const rect = e.currentTarget.getBoundingClientRect();
        const px = e.clientX - rect.left,
          py = e.clientY - rect.top;
        if (e.pointerType === 'mouse') setCursor(toWorld(px, py));
        if (pointers.current.has(e.pointerId)) pointers.current.set(e.pointerId, { x: px, y: py });

        const p = pinch.current;
        if (p && pointers.current.size >= 2) {
          const [a, b] = [...pointers.current.values()];
          const mx = (a.x + b.x) / 2,
            my = (a.y + b.y) / 2;
          const zoom = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, (p.zoom * Math.hypot(a.x - b.x, a.y - b.y)) / p.dist));
          userPanned.current = true;
          // keep the world point that started under the fingers under their midpoint
          setView({ zoom, x: p.wx - (mx - rect.width / 2) / zoom, z: p.wz - (my - rect.height / 2) / zoom });
          return;
        }

        const d = drag.current;
        if (!d) return;
        const dx = e.clientX - d.sx,
          dy = e.clientY - d.sy;
        if (Math.abs(dx) + Math.abs(dy) > 3) {
          d.moved = true;
          userPanned.current = true;
        }
        setView((v) => ({ ...v, x: d.x - dx / v.zoom, z: d.z - dy / v.zoom }));
      }}
      onPointerUp={(e) => {
        pointers.current.delete(e.pointerId);
        if (pointers.current.size === 1) {
          // one finger left after a pinch: keep panning from where it is, without a jump
          pinch.current = null;
          const rect = e.currentTarget.getBoundingClientRect();
          const [rest] = [...pointers.current.values()];
          const v = viewRef.current;
          drag.current = { sx: rest.x + rect.left, sy: rest.y + rect.top, x: v.x, z: v.z, moved: true };
          return;
        }
        if (pointers.current.size > 1) return;
        pinch.current = null;
        const d = drag.current;
        drag.current = null;
        if (d && !d.moved && !pinched.current && onPick) {
          const rect = e.currentTarget.getBoundingClientRect();
          const [x, z] = toWorld(e.clientX - rect.left, e.clientY - rect.top);
          setPick([Math.floor(x), Math.floor(z)]);
          onPick(Math.floor(x) + 0.5, Math.floor(z) + 0.5);
        }
      }}
      onPointerCancel={(e) => {
        pointers.current.delete(e.pointerId);
        if (pointers.current.size < 2) pinch.current = null;
        if (pointers.current.size === 0) drag.current = null;
      }}
      onPointerLeave={() => setCursor(null)}
    >
      {loading > 0 && (
        <div
          className='mcm-map-progress'
          role='progressbar'
          aria-valuenow={loadedVisible}
          aria-valuemax={visible.length}
        >
          <span className='mcm-map-progress-bar' style={{ width: `${(loadedVisible / visible.length) * 100}%` }} />
          <span className='mcm-map-progress-label'>
            {t('map.loading', { done: String(loadedVisible), total: String(visible.length) })}
          </span>
        </div>
      )}
      <canvas ref={canvas} className='mcm-map-canvas' style={{ width: size.w, height: size.h }} />
      <MarkerLayer markers={markers} view={view} size={size} />
      {pick && onPick && (
        <span className='mcm-map-pick' style={toScreen(pick[0] + 0.5, pick[1] + 0.5)} title={pickLabel}>
          <FontAwesomeIcon icon={faCrosshairs} />
        </span>
      )}
      {regions.length === 0 && <div className='mcm-map-empty'>{t('map.noRegions', {})}</div>}
      <div className='mcm-map-controls' onPointerDown={(e) => e.stopPropagation()}>
        <ActionIcon variant='default' onClick={() => zoomBy(2)} aria-label={t('map.zoomIn', {})}>
          <FontAwesomeIcon icon={faPlus} />
        </ActionIcon>
        <ActionIcon variant='default' onClick={() => zoomBy(0.5)} aria-label={t('map.zoomOut', {})}>
          <FontAwesomeIcon icon={faMinus} />
        </ActionIcon>
        {center && (
          <ActionIcon
            variant='default'
            onClick={() => {
              userPanned.current = false;
              setView((v) => ({ ...v, x: center[0], z: center[1] }));
            }}
            aria-label={t('map.recenter', {})}
          >
            <FontAwesomeIcon icon={faCrosshairs} />
          </ActionIcon>
        )}
      </div>
      <div className='mcm-map-coords'>
        {cursor
          ? `X ${Math.floor(cursor[0])}  Z ${Math.floor(cursor[1])}`
          : `X ${Math.floor(view.x)}  Z ${Math.floor(view.z)}`}{' '}
        · {Math.round(view.zoom * 100)}%
      </div>
    </div>
  );
}

/** How long a head takes to glide to its next position (about the time between position updates). */
const GLIDE_MS = 280;
type Pose = { x: number; z: number; yaw: number | null };

/**
 * Markers that glide from where they were to where they are now (in world coordinates, so panning and
 * zooming stay instant). Big jumps (teleports, another dimension) are not animated. Only this layer
 * redraws while heads move.
 */
function MarkerLayer({
  markers,
  view,
  size,
}: {
  markers: MapMarker[];
  view: { x: number; z: number; zoom: number };
  size: { w: number; h: number };
}) {
  const glides = useRef(new Map<string, { from: Pose; to: Pose; start: number }>());
  // with less motion asked for, heads jump to each new position
  const reduceMotion = usePrefersReducedMotion();
  const [, setFrame] = useState(0);
  const now = performance.now();
  const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
  const current = (id: string, at: number): Pose | null => {
    const g = glides.current.get(id);
    if (!g) return null;
    const t = Math.min(1, (at - g.start) / GLIDE_MS);
    const yaw =
      g.from.yaw === null || g.to.yaw === null
        ? g.to.yaw
        : // the shorter way round
          g.from.yaw + (((((g.to.yaw - g.from.yaw) % 360) + 540) % 360) - 180) * t;
    return { x: lerp(g.from.x, g.to.x, t), z: lerp(g.from.z, g.to.z, t), yaw };
  };
  useEffect(() => {
    const at = performance.now();
    const ids = new Set<string>();
    for (const m of markers) {
      ids.add(m.id);
      const to: Pose = { x: m.x, z: m.z, yaw: m.yaw ?? null };
      const g = glides.current.get(m.id);
      if (g && g.to.x === to.x && g.to.z === to.z && g.to.yaw === to.yaw) continue;
      const from = current(m.id, at);
      const far = !from || reduceMotion || Math.hypot(from.x - to.x, from.z - to.z) > 64;
      glides.current.set(m.id, { from: far ? to : from, to, start: at });
    }
    for (const id of glides.current.keys()) if (!ids.has(id)) glides.current.delete(id);
    // redraw every frame until every head has arrived
    let raf = 0;
    const tick = () => {
      setFrame((f) => f + 1);
      const t = performance.now();
      if ([...glides.current.values()].some((g) => t - g.start < GLIDE_MS)) raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [markers]);
  return (
    <>
      {markers.map((marker) => {
        const pose = current(marker.id, now);
        const m = pose ? { ...marker, x: pose.x, z: pose.z, yaw: pose.yaw } : marker;
        const pos = { left: (m.x - view.x) * view.zoom + size.w / 2, top: (m.z - view.z) * view.zoom + size.h / 2 };

        if (pos.left < -40 || pos.top < -40 || pos.left > size.w + 40 || pos.top > size.h + 40) return null;
        return (
          <Tooltip key={m.id} label={`${m.label} (${Math.floor(m.x)}, ${Math.floor(m.z)})`}>
            <button
              type='button'
              className={`mcm-marker ${m.highlight ? 'mcm-marker-highlight' : ''}`}
              style={{ left: pos.left, top: pos.top }}
              onPointerDown={(e) => e.stopPropagation()}
              onClick={(e) => {
                e.stopPropagation();
                m.onClick?.();
              }}
            >
              {m.yaw !== null && m.yaw !== undefined && (
                <span className='mcm-marker-heading' style={{ transform: `rotate(${m.yaw + 180}deg)` }} />
              )}
              {m.icon}
            </button>
          </Tooltip>
        );
      })}
    </>
  );
}
