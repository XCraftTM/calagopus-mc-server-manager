import { useEffect, useMemo, useRef, useState } from 'react';
import { useServerStore } from '@/stores/server.ts';
import { assetUrl, base, getAssetVersion } from '../lib/api.ts';
import { useGameLang } from '../lib/gameData.ts';
import { colorHex, flatten, lines, type Segment, type Style } from '../lib/text.ts';
import { loadAsset, loadImage, makeCanvas } from '../lib/textures.ts';
import type { TextComponent } from '../lib/types.ts';

/** One glyph from a bitmap sheet: the source cell, its size in game units and its advance. */
interface Glyph {
  img: HTMLImageElement;
  sx: number;
  sy: number;
  sw: number;
  sh: number;
  /** drawn size and placement in font units (8 = one line of ASCII) */
  width: number;
  height: number;
  ascent: number;
  advance: number;
}

/**
 * The game's font as `font/default.json` describes it since 1.13: bitmap sheets (ASCII, accented,
 * non-Latin European, …) with their character rows, plus `space` advances. The first provider that
 * has a character wins, like in the game; characters only the Unifont fallback covers are drawn
 * with a system font.
 */
export interface BitmapFont {
  glyphs: Map<number, Glyph>;
  spaces: Map<number, number>;
}

type Provider = {
  type: string;
  id?: string;
  file?: string;
  height?: number;
  ascent?: number;
  chars?: string[];
  advances?: Record<string, number>;
};

const fonts = new Map<string, Promise<BitmapFont | null>>();

const FONT = 'assets/minecraft/font/default.json';
const ASCII = 'assets/minecraft/textures/font/ascii.png';

const resourcePath = (id: string, kind: string, ext: string) => {
  const [ns, path] = id.includes(':') ? id.split(':') : ['minecraft', id];
  return `assets/${ns}/${kind}/${path}${ext}`;
};

/** The game's own file, without texture or resource packs. */
const vanillaUrl = (server: string, path: string) => `${assetUrl(server, path)}&vanilla=true`;

/** Every provider of the game font, `reference`s followed by the server (one request). */
async function providers(server: string, vanilla: boolean): Promise<Provider[]> {
  const v = getAssetVersion();
  const url = `${base(server)}/assets/font?${vanilla ? 'vanilla=true&' : ''}${v ? `v=${v}` : ''}`;
  const json = await fetch(url, { credentials: 'same-origin' })
    .then((r) => (r.ok ? (r.json() as Promise<{ providers?: Provider[] }>) : null))
    .catch(() => null);
  return json?.providers ?? [];
}

function addSheet(font: BitmapFont, img: HTMLImageElement, rows: string[], height: number, ascent: number) {
  const cps = rows.map((r) => [...r].map((c) => c.codePointAt(0)!));
  const cols = Math.max(1, ...cps.map((r) => r.length));
  const cw = img.naturalWidth / cols;
  const ch = img.naturalHeight / cps.length;
  if (!cw || !ch) return;
  const { canvas, ctx } = makeCanvas(img.naturalWidth, img.naturalHeight);
  ctx.drawImage(img, 0, 0);
  const data = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
  const k = height / ch;
  cps.forEach((row, r) =>
    row.forEach((cp, c) => {
      if (cp === 0 || font.glyphs.has(cp) || font.spaces.has(cp)) return;
      const sx = Math.round(c * cw),
        sy = Math.round(r * ch);
      let max = -1;
      for (let x = Math.ceil(cw) - 1; x >= 0 && max < 0; x--) {
        for (let y = 0; y < ch; y++) {
          if (data[((sy + y) * canvas.width + sx + x) * 4 + 3] > 0) {
            max = x;
            break;
          }
        }
      }
      if (max < 0) return;
      // vanilla: advance = round(width × scale) + 1
      font.glyphs.set(cp, {
        img,
        sx,
        sy,
        sw: max + 1,
        sh: ch,
        width: (max + 1) * k,
        height,
        ascent,
        advance: Math.floor(0.5 + (max + 1) * k) + 1,
      });
    }),
  );
}

function loadFont(server: string, vanilla = false) {
  // keyed by URL: it changes with the viewer's texture packs
  const key = vanilla ? vanillaUrl(server, FONT) : assetUrl(server, FONT);
  const image = (path: string) => (vanilla ? loadImage(vanillaUrl(server, path)) : loadAsset(server, path));
  let p = fonts.get(key);
  if (!p) {
    p = (async () => {
      const font: BitmapFont = { glyphs: new Map(), spaces: new Map() };
      const list = await providers(server, vanilla);
      // every sheet at once; applied in the providers' order (the first one that has a character wins)
      const sheets = await Promise.all(
        list.map((pr) =>
          pr.type === 'bitmap' && pr.file && pr.chars ? image(resourcePath(pr.file, 'textures', '')) : null,
        ),
      );
      for (const [i, pr] of list.entries()) {
        if (pr.type === 'space') {
          for (const [ch, adv] of Object.entries(pr.advances ?? {})) {
            const cp = ch.codePointAt(0);
            if (cp !== undefined && !font.glyphs.has(cp) && !font.spaces.has(cp)) font.spaces.set(cp, adv);
          }
        } else if (sheets[i] && pr.chars) {
          addSheet(font, sheets[i]!, pr.chars, pr.height ?? 8, pr.ascent ?? 7);
        }
      }
      if (font.glyphs.size === 0) {
        // before 1.13 (no font definitions): the 16×16 ASCII sheet, printable ASCII only
        const img = await image(ASCII);
        if (!img) return null;
        const rows = Array.from({ length: 16 }, (_, r) =>
          Array.from({ length: 16 }, (_, c) => {
            const cp = r * 16 + c;
            return cp >= 33 && cp < 127 ? String.fromCodePoint(cp) : '\u0000';
          }).join(''),
        );
        addSheet(font, img, rows, 8, 7);
      }
      if (!font.spaces.has(32)) font.spaces.set(32, 4);
      return font;
    })();
    fonts.set(key, p);
  }
  return p;
}

const MAX_TINTED = 64;
const tinted = new Map<string, HTMLCanvasElement>();

function tintedAtlas(img: HTMLImageElement, color: string) {
  const key = `${img.src}|${color}`;
  const hit = tinted.get(key);
  if (hit) {
    // LRU touch
    tinted.delete(key);
    tinted.set(key, hit);
    return hit;
  }
  const { canvas, ctx } = makeCanvas(img.naturalWidth, img.naturalHeight);
  ctx.drawImage(img, 0, 0);
  ctx.globalCompositeOperation = 'source-in';
  ctx.fillStyle = color;
  ctx.fillRect(0, 0, canvas.width, canvas.height);
  if (tinted.size >= MAX_TINTED) {
    const oldestKey = tinted.keys().next().value;
    if (oldestKey !== undefined) {
      const old = tinted.get(oldestKey);
      tinted.delete(oldestKey);
      if (old) old.width = old.height = 0;
    }
  }
  tinted.set(key, canvas);
  return canvas;
}

function shadowOf(hex: string) {
  const n = parseInt(hex.slice(1), 16);
  const r = ((n >> 16) & 255) >> 2,
    g = ((n >> 8) & 255) >> 2,
    b = (n & 255) >> 2;
  return `rgb(${r},${g},${b})`;
}

const OBF = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789';

/** Advance of one character in font units (system-font fallback: 6). */
function advance(font: BitmapFont, cp: number) {
  return font.spaces.get(cp) ?? font.glyphs.get(cp)?.advance ?? 6;
}

function measure(font: BitmapFont, s: Segment) {
  let w = 0;
  for (const ch of s.text) w += advance(font, ch.codePointAt(0)!) + (s.bold ? 1 : 0);
  return w;
}

export function textWidth(font: BitmapFont, segs: Segment[]) {
  return segs.reduce((a, s) => a + measure(font, s), 0);
}

/** Word-wraps rows to `width` font units, keeping styles (like the game's StringSplitter). */
export function wrapRows(font: BitmapFont, rows: Segment[][], width: number): Segment[][] {
  const out: Segment[][] = [];
  for (const row of rows) {
    let line: Segment[] = [];
    let lineW = 0;
    const push = (seg: Segment) => {
      const last = line[line.length - 1];
      if (last && last.text && JSON.stringify({ ...last, text: '' }) === JSON.stringify({ ...seg, text: '' })) {
        line[line.length - 1] = { ...last, text: last.text + seg.text };
      } else line.push(seg);
    };
    for (const seg of row) {
      // words keep their trailing space; a space at a line end is dropped
      for (const word of seg.text.split(/(?<= )/)) {
        const piece = { ...seg, text: word };
        const w = measure(font, { ...piece, text: word.trimEnd() });
        if (lineW > 0 && lineW + w > width) {
          if (line.length)
            line[line.length - 1] = { ...line[line.length - 1], text: line[line.length - 1].text.trimEnd() };
          out.push(line);
          line = [];
          lineW = 0;
        }
        push(piece);
        lineW += measure(font, piece);
      }
    }
    out.push(line);
  }
  return out;
}

/** Vanilla's findOptimalLines: the wrap width near `target` whose longest line is closest to it. */
export function optimalWrap(font: BitmapFont, segs: Segment[], target: number) {
  let best = target;
  let bestScore = Number.MAX_VALUE;
  for (const off of [0, 10, -10, 25, -25]) {
    const rows = wrapRows(font, lines(segs), target - off);
    const score = Math.abs(Math.max(...rows.map((r) => textWidth(font, r))) - target);
    if (score <= 10) return target - off;
    if (score < bestScore) {
      bestScore = score;
      best = target - off;
    }
  }
  return best;
}

/** The game font (null while loading); `vanilla` without texture or resource packs. */
export function useBitmapFont(vanilla = false) {
  const server = useServerStore((s) => s.server.uuid);
  const [font, setFont] = useState<BitmapFont | null>(null);
  useEffect(() => {
    let alive = true;
    loadFont(server, vanilla).then((f) => alive && setFont(f));
    return () => {
      alive = false;
    };
  }, [server, vanilla]);
  return font;
}

/** Draws lines of segments onto a canvas at `scale` screen pixels per font pixel (one font pixel = cell/8). */
function draw(font: BitmapFont, rows: Segment[][], scale: number, shadow: boolean, lineGap: number, tight = false) {
  // tight: just the glyphs (8 px + 1 px shadow), e.g. for stack counts
  const lineH = tight ? 9 : 10;
  const widths = rows.map((r) => r.reduce((a, s) => a + measure(font, s), 0));
  const w = Math.max(1, ...widths);
  // accented capitals reach above the line (ascent > 7), like in the game
  let rise = 0;
  if (!tight)
    for (const r of rows)
      for (const s of r)
        for (const ch of s.text) rise = Math.max(rise, (font.glyphs.get(ch.codePointAt(0)!)?.ascent ?? 7) - 7);
  const h = rows.length * lineH + (rows.length > 1 ? lineGap : 0) + rise;
  // trim the empty space after the last line and glyph: glyph (8) + shadow (1) is the bottom edge,
  // unless the last line is underlined; the last advance already leaves room for the shadow
  const last = rows[rows.length - 1] ?? [];
  const bottom = tight ? 0 : last.some((s) => s.underlined) ? 1 : -(lineH - 9);
  const right = tight ? 0 : rows.some((r) => r.some((s) => s.italic)) ? 2 : 0;
  const { canvas, ctx } = makeCanvas((w + right) * scale, (h + bottom) * scale);
  rows.forEach((row, ri) => {
    let x = 0;
    const y = rise + ri * lineH + (ri > 0 ? lineGap : 0);
    for (const s of row) {
      const color = colorHex(s.color);
      for (const ch of s.text) {
        let code = ch.codePointAt(0)!;
        if (s.obfuscated && code !== 32) code = OBF.charCodeAt(Math.floor(Math.random() * OBF.length));
        const glyph = font.glyphs.get(code);
        const adv = advance(font, code) + (s.bold ? 1 : 0);
        const passes: [string, number][] = shadow
          ? [
              [shadowOf(color), 1],
              [color, 0],
            ]
          : [[color, 0]];
        for (const [c, off] of passes) {
          ctx.save();
          // draw every glyph in its own local space so italics slant around the glyph, not the canvas
          ctx.translate((x + off) * scale, (y + off) * scale);
          ctx.fillStyle = c;
          if (s.underlined) ctx.fillRect(-scale, 9 * scale, (adv + 1) * scale, scale);
          if (s.strikethrough) ctx.fillRect(-scale, 3.5 * scale, (adv + 1) * scale, scale);
          if (s.italic) ctx.transform(1, 0, -0.25, 1, 2 * scale, 0);
          if (glyph) {
            const atlas = tintedAtlas(glyph.img, c);
            const top = (7 - glyph.ascent) * scale;
            const dw = glyph.width * scale,
              dh = glyph.height * scale;
            ctx.drawImage(atlas, glyph.sx, glyph.sy, glyph.sw, glyph.sh, 0, top, dw, dh);
            if (s.bold) ctx.drawImage(atlas, glyph.sx, glyph.sy, glyph.sw, glyph.sh, scale, top, dw, dh);
          } else if (!font.spaces.has(code)) {
            ctx.font = `${8 * scale}px monospace`;
            ctx.textBaseline = 'top';
            ctx.fillText(ch, 0, 0);
          }
          ctx.restore();
        }
        x += adv;
      }
    }
  });
  return canvas;
}

interface Props {
  component?: TextComponent | null;
  segments?: Segment[];
  base?: Style;
  scale?: number;
  shadow?: boolean;
  className?: string;
  /** extra gap below the first line (tooltips) */
  firstLineGap?: number;
  /** no line spacing or padding around the text */
  tight?: boolean;
  /** word-wrap at this many font units */
  wrap?: number;
  /** the game's own font, not the one of a texture or resource pack */
  vanilla?: boolean;
  /** lines after wrapping that are drawn (the server list shows two MOTD lines) */
  maxLines?: number;
}

/** Renders Minecraft text with the game's font; falls back to styled HTML until the font has loaded. */
export default function McText({
  component,
  segments,
  base,
  scale = 2,
  shadow = true,
  className,
  firstLineGap = 0,
  tight = false,
  wrap,
  vanilla = false,
  maxLines,
}: Props) {
  const lang = useGameLang();
  const font = useBitmapFont(vanilla);
  const ref = useRef<HTMLSpanElement>(null);
  const segs = useMemo(() => segments ?? flatten(component, lang, base), [segments, component, lang, base]);
  const rows = useMemo(() => lines(segs), [segs]);
  const obfuscated = segs.some((s) => s.obfuscated);
  const [tick, setTick] = useState(0);

  useEffect(() => {
    if (!obfuscated) return;
    const t = window.setInterval(() => setTick((v) => v + 1), 80);
    return () => window.clearInterval(t);
  }, [obfuscated]);

  useEffect(() => {
    if (!font || !ref.current) return;
    const wrapped = wrap ? wrapRows(font, rows, wrap) : rows;
    const canvas = draw(font, maxLines ? wrapped.slice(0, maxLines) : wrapped, scale, shadow, firstLineGap, tight);
    canvas.style.imageRendering = 'pixelated';
    canvas.style.display = 'block';
    canvas.setAttribute('aria-hidden', 'true');
    ref.current.replaceChildren(canvas);
  }, [font, rows, scale, shadow, firstLineGap, tight, tick, wrap, maxLines]);

  const label = segs.map((s) => s.text).join('');
  if (!font) {
    return (
      <span className={className} style={{ fontFamily: 'monospace', whiteSpace: 'pre' }}>
        {segs.map((s, i) => (
          <span
            key={i}
            style={{
              color: colorHex(s.color),
              fontWeight: s.bold ? 700 : undefined,
              fontStyle: s.italic ? 'italic' : undefined,
              textDecoration:
                [s.underlined && 'underline', s.strikethrough && 'line-through'].filter(Boolean).join(' ') || undefined,
            }}
          >
            {s.text}
          </span>
        ))}
      </span>
    );
  }
  return <span ref={ref} className={className} role='img' aria-label={label} style={{ display: 'inline-block' }} />;
}
