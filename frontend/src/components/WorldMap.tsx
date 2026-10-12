import { faCrosshairs, faMinus, faPlus } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import ActionIcon from '@/elements/buttons/ActionIcon.tsx';
import Tooltip from '@/elements/overlays/Tooltip.tsx';
import { useServerStore } from '@/stores/server.ts';
import { tileUrl } from '../lib/api.ts';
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
  initialZoom?: number;
  height?: number | string;
  onPick?: (x: number, z: number) => void;
  pickLabel?: string;
}

const MIN_ZOOM = 1 / 16;
const MAX_ZOOM = 8;

/** Pan & zoom map of region tiles (1 px = 1 block at zoom 1). */
export default function WorldMap({
  dimension,
  regions,
  markers,
  center,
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

  useEffect(() => {
    if (center) setView((v) => ({ ...v, x: center[0], z: center[1] }));
  }, [center?.[0], center?.[1], dimension]);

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
  const [loaded, setLoaded] = useState<Set<string>>(() => new Set());
  const markLoaded = useCallback((key: string) => {
    setLoaded((prev) => {
      if (prev.has(key)) return prev;
      const next = new Set(prev);
      next.add(key);
      return next;
    });
  }, []);
  const loadedVisible = visible.filter((r) => loaded.has(`${r.x},${r.z},${r.modified}`)).length;
  const loading = visible.length - loadedVisible;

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
          // keep the world point that started under the fingers under their midpoint
          setView({ zoom, x: p.wx - (mx - rect.width / 2) / zoom, z: p.wz - (my - rect.height / 2) / zoom });
          return;
        }

        const d = drag.current;
        if (!d) return;
        const dx = e.clientX - d.sx,
          dy = e.clientY - d.sy;
        if (Math.abs(dx) + Math.abs(dy) > 3) d.moved = true;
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
      {visible.map((r) => {
        const pos = toScreen(r.x * 512, r.z * 512);
        return (
          <img
            key={`${r.x},${r.z},${r.modified}`}
            className='mcm-map-tile'
            src={tileUrl(server, dimension, r.x, r.z, r.modified)}
            alt=''
            draggable={false}
            loading='lazy'
            onLoad={() => markLoaded(`${r.x},${r.z},${r.modified}`)}
            onError={() => markLoaded(`${r.x},${r.z},${r.modified}`)}
            style={{
              left: pos.left,
              top: pos.top,
              width: 512 * view.zoom,
              height: 512 * view.zoom,
              imageRendering: view.zoom >= 1 ? 'pixelated' : 'auto',
            }}
          />
        );
      })}
      {markers.map((m) => {
        const pos = toScreen(m.x, m.z);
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
            onClick={() => setView((v) => ({ ...v, x: center[0], z: center[1] }))}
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
