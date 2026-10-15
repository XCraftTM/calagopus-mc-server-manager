import { Progress, Text } from '@mantine/core';
import { useQuery } from '@tanstack/react-query';
import { useEffect, useMemo, useRef, useState } from 'react';
import Alert from '@/elements/feedback/Alert.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import Switch from '@/elements/input/Switch.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import { Modal } from '@/elements/modals/Modal.tsx';
import { useServerStore } from '@/stores/server.ts';
import { viewFromSpec } from '../../components/ItemBuilder.tsx';
import ItemIcon from '../../components/ItemIcon.tsx';
import McText, { optimalWrap, textWidth, useBitmapFont } from '../../components/McText.tsx';
import NineSliceBox from '../../components/NineSlice.tsx';
import { api, assetUrl, qk } from '../../lib/api.ts';
import { useGameLang } from '../../lib/gameData.ts';
import { useServerUuid } from '../../lib/hooks.ts';
import { formatDateTime } from '../../lib/locale.ts';
import { flatten, plainText } from '../../lib/text.ts';
import { loadAsset, makeCanvas } from '../../lib/textures.ts';
import type { AdvancementDef, AdvancementProgress } from '../../lib/types.ts';
import { useExtTranslations } from '../../translations.ts';

/** Smallest advancement window; on short screens the page scrolls rather than going below this. */
const MIN_VIEWPORT = 200;

/** Everything is drawn at twice the game's GUI scale. */
const S = 2;
const COL = 28 * S;
const ROW = 27 * S;
const NODE = 26 * S;
const PAD = 12 * S;
const SPRITES = 'assets/minecraft/textures/gui/sprites/advancements/';
const TAB_ORDER = ['story', 'nether', 'end', 'adventure', 'husbandry'];

interface Node {
  def: AdvancementDef;
  progress: AdvancementProgress | undefined;
  done: boolean;
  children: Node[];
  depth: number;
  row: number;
  parent: Node | null;
}

/** `2026-10-12 07:50:09 +0200` (the game's format) → local date string. */
function parseMcDate(value: string) {
  const m = value.match(/^(\d{4}-\d{2}-\d{2}) (\d{2}:\d{2}:\d{2}) ([+-]\d{2})(\d{2})$/);
  const d = m ? new Date(`${m[1]}T${m[2]}${m[3]}:${m[4]}`) : new Date(value);
  return Number.isNaN(d.getTime()) ? value : formatDateTime(d);
}

const tabOf = (id: string) => id.split(':')[1]?.split('/')[0] ?? id;

/** Vanilla only reveals advancements next to ones you've earned (up to two levels ahead). */
function vanillaVisible(n: Node) {
  if (n.done) return true;
  if (n.def.hidden) return false;
  return !n.parent || n.parent.done || !!n.parent.parent?.done;
}

/** Tidy tree: leaves take consecutive rows, parents sit centred next to their children. */
function layout(root: Node) {
  let next = 0;
  const place = (n: Node, depth: number) => {
    n.depth = depth;
    if (n.children.length === 0) {
      n.row = next++;
      return;
    }
    for (const c of n.children) place(c, depth + 1);
    n.row = (n.children[0].row + n.children[n.children.length - 1].row) / 2;
  };
  place(root, 0);
  const all: Node[] = [];
  const walk = (n: Node) => {
    all.push(n);
    n.children.forEach(walk);
  };
  walk(root);
  return all;
}

/** Crops the advancement window frame out of window.png for a CSS border-image. */
function useWindowFrame(server: string) {
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    loadAsset(server, 'assets/minecraft/textures/gui/advancements/window.png').then((img) => {
      if (!img) return;
      const k = img.naturalWidth / 256;
      const { canvas, ctx } = makeCanvas(252 * k, 140 * k);
      ctx.drawImage(img, 0, 0, 252 * k, 140 * k, 0, 0, 252 * k, 140 * k);
      setUrl(canvas.toDataURL());
    });
  }, [server]);
  return url;
}

function Frame({ node }: { node: Node }) {
  const server = useServerStore((s) => s.server.uuid);
  const kind = node.def.frame === 'goal' || node.def.frame === 'challenge' ? node.def.frame : 'task';
  return (
    <span className='mcm-adv-node-frame'>
      <img
        src={assetUrl(server, `${SPRITES}${kind}_frame_${node.done ? 'obtained' : 'unobtained'}.png`)}
        alt=''
        draggable={false}
      />
      {node.def.icon && <ItemIcon item={viewFromSpec({ id: node.def.icon, count: 1 })} size={16 * S} />}
    </span>
  );
}

/** The hover widget: coloured title box with the frame, description box below, like the game. */
function Popup({
  node,
  x,
  y,
  flip,
  room,
}: {
  node: Node;
  x: number;
  y: number;
  flip: boolean;
  /** font units of space beside the node; the description uses it before it wraps */
  room: number;
}) {
  const server = useServerStore((s) => s.server.uuid);
  const { t } = useExtTranslations();
  const got = Object.keys(node.progress?.criteria ?? {}).length;
  const dates = Object.values(node.progress?.criteria ?? {})
    .filter(Boolean)
    .sort();
  // 200×26 sprites with 10 px borders, drawn seamlessly
  const sprite = (name: string) => assetUrl(server, `${SPRITES}${name}.png`);
  const descColor = node.def.frame === 'challenge' ? 'light_purple' : 'green';
  // vanilla AdvancementWidget: wrap the description near the title's width (29 = frame + gaps,
  // plus room for the "n/m" progress), choosing the most even split
  const font = useBitmapFont();
  const lang = useGameLang();
  const wrap = useMemo(() => {
    if (!font) return undefined;
    const digits = String(node.def.requirements).length;
    const progress = node.def.requirements > 1 ? textWidth(font, flatten(`  ${'0'.repeat(digits * 2)}/`, lang)) : 0;
    const vanilla = 29 + textWidth(font, flatten(node.def.title, lang)) + progress;
    // the game wraps near the title's width; with room to the side, use it (up to a readable width)
    const target = Math.max(vanilla, Math.min(room, 240));
    return optimalWrap(font, flatten(node.def.description, lang, { color: descColor }), target);
  }, [font, lang, node, descColor, room]);
  return (
    <div className={`mcm-adv-popup ${flip ? 'mcm-adv-popup-left' : ''}`} style={{ left: x, top: y }}>
      <NineSliceBox
        className='mcm-adv-popup-title'
        src={sprite(node.done ? 'box_obtained' : 'box_unobtained')}
        spriteWidth={200}
        border={10}
        scale={S}
      >
        <McText component={node.def.title} base={{ color: 'white' }} scale={S} />
        {!node.done && node.def.requirements > 1 && (
          <span className='mcm-adv-popup-progress'>
            <McText component={`${got}/${node.def.requirements}`} base={{ color: 'white' }} scale={S} />
          </span>
        )}
      </NineSliceBox>
      <NineSliceBox className='mcm-adv-popup-desc' src={sprite('title_box')} spriteWidth={200} border={10} scale={S}>
        <McText component={node.def.description} base={{ color: descColor }} scale={S} wrap={wrap} />
        {node.done && dates.length > 0 && (
          <Text size='xs' c='dimmed' mt={4}>
            {t('advancements.completedOn', { date: parseMcDate(dates[dates.length - 1]) })}
          </Text>
        )}
      </NineSliceBox>
      <span className='mcm-adv-popup-frame'>
        <Frame node={node} />
      </span>
    </div>
  );
}

/** Readable details (phones, narrow screens): the game's popup text is too small there. */
function DetailModal({ node, onClose }: { node: Node | null; onClose: () => void }) {
  const { t } = useExtTranslations();
  const lang = useGameLang();
  const criteria = Object.entries(node?.progress?.criteria ?? {}).sort((a, b) => a[1].localeCompare(b[1]));
  const got = criteria.length;
  const last = criteria[criteria.length - 1]?.[1];
  return (
    <Modal
      className='mcm-root'
      opened={!!node}
      onClose={onClose}
      title={
        node && (
          <Group gap='sm' wrap='nowrap'>
            <Frame node={node} />
            <Text fw={600}>{plainText(node.def.title, lang)}</Text>
          </Group>
        )
      }
    >
      {node && (
        <Stack gap='sm'>
          <Text c={node.def.frame === 'challenge' ? 'grape.4' : 'green.5'}>
            {plainText(node.def.description, lang)}
          </Text>
          {node.done ? (
            last && (
              <Text size='sm' c='dimmed'>
                {t('advancements.completedOn', { date: parseMcDate(last) })}
              </Text>
            )
          ) : (
            <Stack gap={4}>
              <Progress value={(got / Math.max(1, node.def.requirements)) * 100} />
              <Text size='sm' c='dimmed'>
                {t('advancements.criteria', { got, total: node.def.requirements })}
              </Text>
            </Stack>
          )}
          {node.def.requirements > 1 && criteria.length > 0 && (
            <Stack gap={2}>
              {criteria.map(([name, date]) => (
                <Group key={name} justify='space-between' wrap='nowrap'>
                  <Text size='sm'>{name.replace(/^minecraft:/, '')}</Text>
                  <Text size='xs' c='dimmed'>
                    {parseMcDate(date)}
                  </Text>
                </Group>
              ))}
            </Stack>
          )}
        </Stack>
      )}
    </Modal>
  );
}

export default function AdvancementsTab({ uuid }: { uuid: string }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const lang = useGameLang();
  const frame = useWindowFrame(server);
  const { data, isLoading, error } = useQuery({
    queryKey: qk(server, 'advancements', uuid),
    queryFn: () => api.advancements(server, uuid),
  });
  const [vanilla, setVanilla] = useState(false);
  const [tab, setTab] = useState<string | null>(null);
  const [offset, setOffset] = useState({ x: 0, y: 0 });
  const [hover, setHover] = useState<Node | null>(null);
  const [detail, setDetail] = useState<Node | null>(null);
  const pointerType = useRef('mouse');
  const viewport = useRef<HTMLDivElement>(null);
  // the window fills the rest of the page, down to its end, without making the page scroll
  const [fitHeight, setFitHeight] = useState<number | null>(null);
  const [size, setSize] = useState({ w: 800, h: 420 });
  const drag = useRef<{ x: number; y: number; ox: number; oy: number } | null>(null);
  // zoom: mouse wheel around the cursor, two-finger pinch around the fingers
  const [zoom, setZoom] = useState(1);
  const view = useRef({ offset, zoom });
  view.current = { offset, zoom };
  const pointers = useRef(new Map<number, { x: number; y: number }>());
  const pinch = useRef<{ dist: number; zoom: number; mx: number; my: number; ox: number; oy: number } | null>(null);

  useEffect(() => {
    const el = viewport.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setSize({ w: el.clientWidth, h: el.clientHeight }));
    ro.observe(el);
    return () => ro.disconnect();
  }, [data]);

  useEffect(() => {
    const el = viewport.current;
    if (!el) return;
    const scroller = (() => {
      for (let n = el.parentElement; n; n = n.parentElement) {
        const o = getComputedStyle(n).overflowY;
        if (o === 'auto' || o === 'scroll') return n;
      }
      return (document.scrollingElement ?? document.documentElement) as HTMLElement;
    })();
    let frame = 0;
    const fit = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        const viewportTop = el.getBoundingClientRect().top;
        const visibleBottom =
          scroller === document.scrollingElement || scroller === document.documentElement
            ? window.innerHeight
            : scroller.getBoundingClientRect().bottom;
        // first guess: everything to the bottom of the screen, then take back what still overflows
        // (the help text, the page padding and footer below the window)
        let h = visibleBottom - viewportTop;
        el.style.height = `${Math.max(MIN_VIEWPORT, h)}px`;
        const overflow = scroller.scrollHeight - scroller.clientHeight;
        if (overflow > 0) h -= overflow;
        const final = Math.max(MIN_VIEWPORT, Math.floor(h));
        el.style.height = `${final}px`;
        setFitHeight(final);
      });
    };
    fit();
    window.addEventListener('resize', fit);
    return () => {
      cancelAnimationFrame(frame);
      window.removeEventListener('resize', fit);
    };
  }, [data]);

  // build one tree per tab (tab = the root advancement)
  const trees = useMemo(() => {
    if (!data) return [];
    const progress = new Map(data.progress.map((p) => [p.id, p]));
    const nodes = new Map<string, Node>();
    for (const def of data.definitions) {
      const p = progress.get(def.id);
      nodes.set(def.id, { def, progress: p, done: !!p?.done, children: [], depth: 0, row: 0, parent: null });
    }
    const roots: Node[] = [];
    for (const n of nodes.values()) {
      const parent = n.def.parent ? nodes.get(n.def.parent) : undefined;
      if (parent) {
        n.parent = parent;
        parent.children.push(n);
      } else if (!n.def.parent) {
        roots.push(n);
      }
    }
    // children in definition order, like the game
    const prune = (n: Node): Node | null => {
      if (vanilla ? !vanillaVisible(n) : n.def.hidden && !n.done) return null;
      n.children = n.children
        .sort((a, b) => a.def.id.localeCompare(b.def.id))
        .map(prune)
        .filter((c): c is Node => !!c);
      return n;
    };
    return roots
      .map((r) => prune(r))
      .filter((r): r is Node => !!r)
      .sort((a, b) => (TAB_ORDER.indexOf(tabOf(a.def.id)) + 1 || 99) - (TAB_ORDER.indexOf(tabOf(b.def.id)) + 1 || 99))
      .map((root) => ({ root, nodes: layout(root) }));
  }, [data, vanilla]);

  const current = trees.find((tr) => tr.root.def.id === tab) ?? trees[0];
  const width = current ? Math.max(...current.nodes.map((n) => n.depth)) * COL + NODE + PAD * 2 : 0;
  const height = current ? Math.max(...current.nodes.map((n) => n.row)) * ROW + NODE + PAD * 2 : 0;

  const clamp = (x: number, y: number, z = zoom) => {
    const w = width * z,
      h = height * z;
    return {
      x: w <= size.w ? Math.round((size.w - w) / 2) : Math.min(0, Math.max(size.w - w, x)),
      y: h <= size.h ? Math.round((size.h - h) / 2) : Math.min(0, Math.max(size.h - h, y)),
    };
  };
  const clampRef = useRef(clamp);
  clampRef.current = clamp;

  /** Zooms to `z`, keeping the viewport point (px, py) over the same spot of the tree. */
  const zoomAt = (z: number, px: number, py: number, from = view.current) => {
    const next = Math.min(2.5, Math.max(0.4, z));
    const k = next / from.zoom;
    setZoom(next);
    setOffset(clampRef.current(px - (px - from.offset.x) * k, py - (py - from.offset.y) * k, next));
  };
  const zoomAtRef = useRef(zoomAt);
  zoomAtRef.current = zoomAt;

  // wheel needs a non-passive listener to keep the page from scrolling
  useEffect(() => {
    const el = viewport.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const r = el.getBoundingClientRect();
      setHover(null);
      zoomAtRef.current(view.current.zoom * Math.exp(-e.deltaY * 0.0015), e.clientX - r.left, e.clientY - r.top);
    };
    el.addEventListener('wheel', onWheel, { passive: false });
    return () => el.removeEventListener('wheel', onWheel);
  }, [data]);

  // start each tab at its root, like the game
  useEffect(() => {
    if (!current) return;
    const rootY = current.root.row * ROW + PAD + NODE / 2;
    setOffset(clamp(0, size.h / 2 - rootY * zoom));
  }, [current?.root.def.id, width, height, size.w, size.h]);

  if (isLoading) return <Spinner.Centered />;
  if (error || !data) return <Alert color='red'>{t('advancements.failed', {})}</Alert>;
  if (!current) return <Alert color='gray'>{t('advancements.empty', {})}</Alert>;

  const total = data.definitions.filter((d) => !d.hidden).length || data.progress.length;
  const doneCount = data.progress.filter((p) => p.done && data.definitions.some((d) => d.id === p.id)).length;
  const pos = (n: Node) => ({ x: n.depth * COL + PAD, y: n.row * ROW + PAD });

  // space next to the hovered node (popups open towards the wider side), in font units at this zoom,
  // minus the popup's own padding and frame
  const hoverX = hover ? pos(hover).x * zoom + offset.x : 0;
  const popupFlip = hoverX > size.w / 2;
  const popupRoom = Math.floor((popupFlip ? hoverX + NODE * zoom : size.w - hoverX) / (S * zoom)) - 50;

  // the game's connector: right from the parent, down/up, right into the child (black outline, white core)
  const lines = current.nodes
    .filter((n) => n.parent)
    .map((n) => {
      const p = pos(n.parent!);
      const c = pos(n);
      const px = p.x + NODE / 2,
        py = p.y + NODE / 2,
        jx = p.x + NODE + 4 * S,
        cx = c.x + NODE / 2,
        cy = c.y + NODE / 2;
      return `M${px},${py} H${jx} V${cy} H${cx}`;
    })
    .join(' ');

  return (
    <Stack>
      {/* one compact row, so the advancement window gets the height */}
      <Group gap='md' wrap='wrap'>
        <Text fw={600} size='sm'>
          {t('advancements.progress', { done: String(doneCount), total: String(total) })}
        </Text>
        <Progress className='flex-1 min-w-[120px]' value={total ? (doneCount / total) * 100 : 0} />
        <Switch
          size='sm'
          label={t('advancements.vanillaVisibility', {})}
          checked={vanilla}
          onChange={(e) => setVanilla(e.currentTarget.checked)}
        />
      </Group>

      <div className='mcm-adv-screen'>
        <div className='mcm-adv-tabs' role='tablist'>
          {trees.map((tr, i) => {
            const selected = tr.root.def.id === current.root.def.id;
            const pos = i === 0 ? 'left' : 'middle';
            return (
              <button
                key={tr.root.def.id}
                type='button'
                role='tab'
                aria-selected={selected}
                title={plainText(tr.root.def.title, lang)}
                className={`mcm-adv-tab ${selected ? 'mcm-adv-tab-selected' : ''}`}
                style={{
                  backgroundImage: `url(${assetUrl(server, `${SPRITES}tab_above_${pos}${selected ? '_selected' : ''}.png`)})`,
                }}
                onClick={() => setTab(tr.root.def.id)}
              >
                {tr.root.def.icon && <ItemIcon item={viewFromSpec({ id: tr.root.def.icon, count: 1 })} size={16 * S} />}
              </button>
            );
          })}
        </div>
        <div
          className='mcm-adv-window'
          style={
            frame
              ? {
                  // 18/9/9/9 px of the 252×140 window, as percentages (HD packs)
                  borderImage: `url(${frame}) ${(1800 / 140).toFixed(3)}% ${(900 / 252).toFixed(3)}% ${(900 / 140).toFixed(3)}% ${(900 / 252).toFixed(3)}% / ${18 * S}px ${9 * S}px ${9 * S}px ${9 * S}px stretch`,
                }
              : undefined
          }
        >
          <div className='mcm-adv-window-title'>
            <McText component={current.root.def.title} base={{ color: 'dark_gray' }} scale={S} shadow={false} />
          </div>
          <div
            ref={viewport}
            className='mcm-adv-viewport'
            style={{
              ...(fitHeight ? { height: fitHeight } : {}),
              backgroundImage: current.root.def.background
                ? `url(${assetUrl(server, current.root.def.background)})`
                : undefined,
              backgroundPosition: `${offset.x}px ${offset.y}px`,
              backgroundSize: `${32 * zoom}px ${32 * zoom}px`,
            }}
            onPointerDown={(e) => {
              pointers.current.set(e.pointerId, { x: e.clientX, y: e.clientY });
              drag.current = { x: e.clientX, y: e.clientY, ox: offset.x, oy: offset.y };
              if (pointers.current.size === 2) {
                const [a, b] = [...pointers.current.values()];
                const r = e.currentTarget.getBoundingClientRect();
                pinch.current = {
                  dist: Math.hypot(a.x - b.x, a.y - b.y) || 1,
                  zoom,
                  mx: (a.x + b.x) / 2 - r.left,
                  my: (a.y + b.y) / 2 - r.top,
                  ox: offset.x,
                  oy: offset.y,
                };
                drag.current = null;
                setHover(null);
              }
            }}
            onPointerMove={(e) => {
              if (pointers.current.has(e.pointerId)) pointers.current.set(e.pointerId, { x: e.clientX, y: e.clientY });
              const pz = pinch.current;
              if (pz && pointers.current.size >= 2) {
                e.currentTarget.setPointerCapture?.(e.pointerId);
                const [a, b] = [...pointers.current.values()];
                const r = e.currentTarget.getBoundingClientRect();
                const mx = (a.x + b.x) / 2 - r.left,
                  my = (a.y + b.y) / 2 - r.top;
                const z = pz.zoom * (Math.hypot(a.x - b.x, a.y - b.y) / pz.dist);
                // zoom around the starting midpoint, then follow the fingers
                zoomAt(z, pz.mx, pz.my, { offset: { x: pz.ox + mx - pz.mx, y: pz.oy + my - pz.my }, zoom: pz.zoom });
                return;
              }
              const d = drag.current;
              if (!d) return;
              if (e.pointerType === 'mouse' && e.buttons === 0) {
                // released outside before the drag started
                drag.current = null;
                return;
              }
              // capture only once it's a drag, so taps still reach the advancement buttons
              if (!e.currentTarget.hasPointerCapture?.(e.pointerId)) {
                if (Math.hypot(e.clientX - d.x, e.clientY - d.y) < 5) return;
                e.currentTarget.setPointerCapture?.(e.pointerId);
              }
              setHover(null);
              setOffset(clamp(d.ox + e.clientX - d.x, d.oy + e.clientY - d.y));
            }}
            onPointerUp={(e) => {
              pointers.current.delete(e.pointerId);
              if (pointers.current.size < 2) pinch.current = null;
              drag.current = null;
            }}
            onPointerCancel={(e) => {
              pointers.current.delete(e.pointerId);
              if (pointers.current.size < 2) pinch.current = null;
              drag.current = null;
            }}
          >
            <div
              className='mcm-adv-content'
              style={{
                width,
                height,
                transform: `translate(${offset.x}px, ${offset.y}px) scale(${zoom})`,
                transformOrigin: '0 0',
              }}
            >
              <svg className='mcm-adv-lines' width={width} height={height} aria-hidden='true'>
                <path d={lines} stroke='#000' strokeWidth={3 * S} fill='none' strokeLinecap='square' />
                <path d={lines} stroke='#fff' strokeWidth={S} fill='none' strokeLinecap='square' />
              </svg>
              {current.nodes.map((n) => {
                const p = pos(n);
                return (
                  <button
                    key={n.def.id}
                    type='button'
                    className={`mcm-adv-node ${hover === n ? 'mcm-adv-node-hover' : ''}`}
                    style={{ left: p.x, top: p.y }}
                    aria-label={plainText(n.def.title, lang)}
                    onPointerEnter={(e) => e.pointerType === 'mouse' && !drag.current && setHover(n)}
                    onPointerLeave={(e) => e.pointerType === 'mouse' && setHover((h) => (h === n ? null : h))}
                    onPointerDown={(e) => {
                      pointerType.current = e.pointerType;
                    }}
                    onClick={() => {
                      // touch and narrow screens get a readable modal instead of the in-game popup
                      if (pointerType.current !== 'mouse' || size.w < 640) {
                        setHover(null);
                        setDetail(n);
                      } else {
                        setHover((h) => (h === n ? null : n));
                      }
                    }}
                    onFocus={() => pointerType.current === 'mouse' && size.w >= 640 && setHover(n)}
                    onBlur={() => setHover((h) => (h === n ? null : h))}
                  >
                    <Frame node={n} />
                  </button>
                );
              })}
              {hover && current.nodes.includes(hover) && (
                <Popup node={hover} x={pos(hover).x} y={pos(hover).y} flip={popupFlip} room={popupRoom} />
              )}
            </div>
          </div>
        </div>
      </div>
      <Text size='xs' c='dimmed'>
        {t('advancements.help', {})}
      </Text>
      <DetailModal node={detail} onClose={() => setDetail(null)} />
    </Stack>
  );
}
