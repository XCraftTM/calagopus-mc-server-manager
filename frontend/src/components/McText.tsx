import { useEffect, useMemo, useRef, useState } from 'react';
import { useServerStore } from '@/stores/server.ts';
import { assetUrl } from '../lib/api.ts';
import { useGameLang } from '../lib/gameData.ts';
import { colorHex, flatten, lines, type Segment, type Style } from '../lib/text.ts';
import { loadAsset, makeCanvas } from '../lib/textures.ts';
import type { TextComponent } from '../lib/types.ts';

/** The game's ASCII bitmap font: 16×16 grid of glyphs, widths measured from the pixels. */
export interface BitmapFont {
  img: HTMLImageElement;
  cell: number;
  widths: number[];
}

const fonts = new Map<string, Promise<BitmapFont | null>>();

const FONT = 'assets/minecraft/textures/font/ascii.png';

function loadFont(server: string) {
  // keyed by URL: it changes with the viewer's texture packs
  const key = assetUrl(server, FONT);
  let p = fonts.get(key);
  if (!p) {
    p = loadAsset(server, FONT).then((img) => {
      if (!img) return null;
      const cell = img.naturalWidth / 16;
      const { canvas, ctx } = makeCanvas(img.naturalWidth, img.naturalHeight);
      ctx.drawImage(img, 0, 0);
      const data = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
      const widths: number[] = [];
      for (let ch = 0; ch < 256; ch++) {
        const cx = (ch % 16) * cell,
          cy = Math.floor(ch / 16) * cell;
        let max = -1;
        for (let x = 0; x < cell; x++) {
          for (let y = 0; y < cell; y++) {
            if (data[((cy + y) * canvas.width + cx + x) * 4 + 3] > 0) {
              max = Math.max(max, x);
              break;
            }
          }
        }
        // advance in the game's 8-unit glyph grid (HD fonts have bigger cells)
        widths.push(ch === 32 ? 4 : max < 0 ? 0 : Math.ceil(((max + 1) * 8) / cell) + 1);
      }
      return { img, cell, widths };
    });
    fonts.set(key, p);
  }
  return p;
}

const tinted = new Map<string, HTMLCanvasElement>();

function tintedAtlas(font: BitmapFont, color: string) {
  const key = `${font.img.src}|${color}`;
  let c = tinted.get(key);
  if (!c) {
    const { canvas, ctx } = makeCanvas(font.img.naturalWidth, font.img.naturalHeight);
    ctx.drawImage(font.img, 0, 0);
    ctx.globalCompositeOperation = 'source-in';
    ctx.fillStyle = color;
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    c = canvas;
    tinted.set(key, c);
  }
  return c;
}

function shadowOf(hex: string) {
  const n = parseInt(hex.slice(1), 16);
  const r = ((n >> 16) & 255) >> 2,
    g = ((n >> 8) & 255) >> 2,
    b = (n & 255) >> 2;
  return `rgb(${r},${g},${b})`;
}

const OBF = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789';

function measure(font: BitmapFont, s: Segment) {
  let w = 0;
  for (const ch of s.text) {
    const code = ch.codePointAt(0)!;
    const base = code < 256 && font.widths[code] > 1 ? font.widths[code] : 6;
    w += base + (s.bold ? 1 : 0);
  }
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

/** The game font (null while loading). */
export function useBitmapFont() {
  const server = useServerStore((s) => s.server.uuid);
  const [font, setFont] = useState<BitmapFont | null>(null);
  useEffect(() => {
    let alive = true;
    loadFont(server).then((f) => alive && setFont(f));
    return () => {
      alive = false;
    };
  }, [server]);
  return font;
}

/** Draws lines of segments onto a canvas at `scale` screen pixels per font pixel (one font pixel = cell/8). */
function draw(font: BitmapFont, rows: Segment[][], scale: number, shadow: boolean, lineGap: number, tight = false) {
  const unit = font.cell / 8;
  // tight: just the glyphs (8 px + 1 px shadow), e.g. for stack counts
  const lineH = tight ? 9 : 10;
  const widths = rows.map((r) => r.reduce((a, s) => a + measure(font, s), 0));
  const w = Math.max(1, ...widths);
  const h = rows.length * lineH + (rows.length > 1 ? lineGap : 0);
  const { canvas, ctx } = makeCanvas((w + (tight ? 0 : 3)) * scale, (h + (tight ? 0 : 1)) * scale);
  rows.forEach((row, ri) => {
    let x = 0;
    const y = ri * lineH + (ri > 0 ? lineGap : 0);
    for (const s of row) {
      const color = colorHex(s.color);
      for (const ch of s.text) {
        let code = ch.codePointAt(0)!;
        if (s.obfuscated && code !== 32) code = OBF.charCodeAt(Math.floor(Math.random() * OBF.length));
        const inFont = code < 256 && font.widths[code] > 1;
        const adv = (inFont ? font.widths[code] : 6) + (s.bold ? 1 : 0);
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
          if (inFont) {
            const atlas = tintedAtlas(font, c);
            const sx = (code % 16) * font.cell,
              sy = Math.floor(code / 16) * font.cell;
            ctx.drawImage(atlas, sx, sy, font.cell, font.cell, 0, 0, 8 * scale, 8 * scale);
            if (s.bold) ctx.drawImage(atlas, sx, sy, font.cell, font.cell, scale, 0, 8 * scale, 8 * scale);
          } else {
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
  void unit;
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
}: Props) {
  const lang = useGameLang();
  const font = useBitmapFont();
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
    const canvas = draw(font, wrap ? wrapRows(font, rows, wrap) : rows, scale, shadow, firstLineGap, tight);
    canvas.style.imageRendering = 'pixelated';
    canvas.style.display = 'block';
    canvas.setAttribute('aria-hidden', 'true');
    ref.current.replaceChildren(canvas);
  }, [font, rows, scale, shadow, firstLineGap, tight, tick, wrap]);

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
