// Text the way server owners write it: legacy color codes (`&a`, `§l`, `&#RRGGBB`, Spigot's
// `&x&R&R&G&G&B&B`) and, where enabled, MiniMessage tags (`<red>`, `<bold>`, `<#ff8800>`,
// `<gradient:red:blue>`, `<rainbow>`, `</red>`, `<reset>`, `<newline>`). Parsed here into the game's
// text components; click and hover events are deliberately not supported.
import { flatten, MAX_DEPTH, NAMED_COLORS, type Segment } from './text.ts';
import type { TextComponent, TextComponentObject } from './types.ts';

export interface Style {
  color?: string;
  bold?: boolean;
  italic?: boolean;
  underlined?: boolean;
  strikethrough?: boolean;
  obfuscated?: boolean;
}

type Flag = 'bold' | 'italic' | 'underlined' | 'strikethrough' | 'obfuscated';
const FLAGS: Flag[] = ['bold', 'italic', 'underlined', 'strikethrough', 'obfuscated'];

const LEGACY_COLORS: Record<string, string> = {
  '0': 'black',
  '1': 'dark_blue',
  '2': 'dark_green',
  '3': 'dark_aqua',
  '4': 'dark_red',
  '5': 'dark_purple',
  '6': 'gold',
  '7': 'gray',
  '8': 'dark_gray',
  '9': 'blue',
  a: 'green',
  b: 'aqua',
  c: 'red',
  d: 'light_purple',
  e: 'yellow',
  f: 'white',
};
const LEGACY_FLAGS: Record<string, Flag> = {
  k: 'obfuscated',
  l: 'bold',
  m: 'strikethrough',
  n: 'underlined',
  o: 'italic',
};
const COLOR_CODES = Object.fromEntries(Object.entries(LEGACY_COLORS).map(([k, v]) => [v, k]));
const FLAG_CODES = Object.fromEntries(Object.entries(LEGACY_FLAGS).map(([k, v]) => [v, k])) as Record<Flag, string>;

const MM_FLAGS: Record<string, Flag> = {
  bold: 'bold',
  b: 'bold',
  italic: 'italic',
  i: 'italic',
  em: 'italic',
  underlined: 'underlined',
  u: 'underlined',
  strikethrough: 'strikethrough',
  st: 'strikethrough',
  obfuscated: 'obfuscated',
  obf: 'obfuscated',
};

interface Piece {
  text: string;
  style: Style;
  /** characters inside a gradient/rainbow tag are recoloured afterwards */
  gradient?: number;
}

interface Gradient {
  colors: number[] | 'rainbow';
}

const hexToInt = (h: string) => Number.parseInt(h.replace('#', ''), 16);
const intToHex = (n: number) => `#${(n & 0xffffff).toString(16).padStart(6, '0').toUpperCase()}`;

function colorValue(name: string): string | null {
  const n = name
    .toLowerCase()
    .replace(/^grey$/, 'gray')
    .replace('dark_grey', 'dark_gray');
  if (/^#[0-9a-f]{6}$/i.test(n)) return n.toUpperCase();
  return n in NAMED_COLORS ? n : null;
}

function colorInt(c: string): number {
  if (c.startsWith('#')) return hexToInt(c);
  const hex = NAMED_COLORS[c as keyof typeof NAMED_COLORS];
  return hex ? hexToInt(hex) : 0xffffff;
}

function lerp(a: number, b: number, t: number) {
  const ch = (s: number) => {
    const x = (a >> s) & 255,
      y = (b >> s) & 255;
    return Math.round(x + (y - x) * t) << s;
  };
  return ch(16) | ch(8) | ch(0);
}

function hsv(h: number) {
  const f = (n: number) => {
    const k = (n + h * 6) % 6;
    return Math.round(255 * (1 - Math.max(0, Math.min(k, 4 - k, 1))));
  };
  return (f(5) << 16) | (f(3) << 8) | f(1);
}

/** Parses formatted text into a text component (`base` applies to all of it, e.g. `italic: false`). */
export function parseFormatted(input: string, { miniMessage = true, base = {} as Style } = {}): TextComponentObject {
  const pieces: Piece[] = [];
  const gradients: Gradient[] = [];
  // MiniMessage scopes: [tag name, style before it, gradient before it]
  const stack: { tag: string; style: Style; gradient?: number }[] = [];
  let style: Style = {};
  let gradient: number | undefined;
  let text = '';

  const flush = () => {
    if (text) pieces.push({ text, style: { ...style }, gradient });
    text = '';
  };

  for (let i = 0; i < input.length; i++) {
    const ch = input[i];
    // legacy codes
    if ((ch === '&' || ch === '§') && i + 1 < input.length) {
      const code = input[i + 1].toLowerCase();
      const hex = input.slice(i + 2, i + 8);
      if (code === '#' && /^[0-9a-f]{6}$/i.test(hex)) {
        flush();
        style = { color: `#${hex.toUpperCase()}` };
        i += 7;
        continue;
      }
      // Spigot hex: &x&R&R&G&G&B&B
      if (code === 'x') {
        const m = /^([&§][0-9a-f]){6}/i.exec(input.slice(i + 2));
        if (m) {
          flush();
          style = { color: `#${m[0].replace(/[&§]/g, '').toUpperCase()}` };
          i += 13;
          continue;
        }
      }
      if (code in LEGACY_COLORS) {
        flush();
        // like the game: a colour resets the formatting
        style = { color: LEGACY_COLORS[code] };
        i++;
        continue;
      }
      if (code in LEGACY_FLAGS) {
        flush();
        style = { ...style, [LEGACY_FLAGS[code]]: true };
        i++;
        continue;
      }
      if (code === 'r') {
        flush();
        style = {};
        i++;
        continue;
      }
    }
    // MiniMessage
    if (miniMessage && ch === '\\' && input[i + 1] === '<') {
      text += '<';
      i++;
      continue;
    }
    if (miniMessage && ch === '<') {
      const end = input.indexOf('>', i);
      const raw = end > i ? input.slice(i + 1, end) : '';
      if (raw && !raw.includes('<')) {
        const closing = raw.startsWith('/');
        const body = closing ? raw.slice(1) : raw;
        const [name, ...args] = body.split(':');
        const tag = name.toLowerCase();
        let handled = true;
        if (closing) {
          // close the innermost matching scope (and everything opened inside it)
          const at = stack.map((s) => s.tag).lastIndexOf(tag);
          if (at >= 0) {
            flush();
            style = stack[at].style;
            gradient = stack[at].gradient;
            stack.length = at;
          } else if (tag === '' && stack.length) {
            flush();
            const top = stack.pop()!;
            style = top.style;
            gradient = top.gradient;
          } else {
            handled = false;
          }
        } else if (tag === 'reset') {
          flush();
          style = {};
          gradient = undefined;
          stack.length = 0;
        } else if (tag === 'newline' || tag === 'br') {
          text += '\n';
        } else {
          const color =
            tag === 'color' || tag === 'colour' || tag === 'c' ? colorValue(args[0] ?? '') : colorValue(tag);
          const negated = tag.startsWith('!') ? MM_FLAGS[tag.slice(1)] : undefined;
          if (color) {
            flush();
            stack.push({ tag, style, gradient });
            style = { ...style, color };
          } else if (MM_FLAGS[tag] || negated) {
            flush();
            stack.push({ tag, style, gradient });
            style = { ...style, [MM_FLAGS[tag] ?? negated!]: !negated };
          } else if (tag === 'gradient' || tag === 'rainbow') {
            flush();
            stack.push({ tag, style, gradient });
            const colors = args
              .map(colorValue)
              .filter((c): c is string => !!c)
              .map(colorInt);
            gradients.push({
              colors: tag === 'rainbow' ? 'rainbow' : colors.length >= 2 ? colors : [0xffffff, 0x000000],
            });
            gradient = gradients.length - 1;
          } else {
            handled = false;
          }
        }
        if (handled) {
          i = end;
          continue;
        }
      }
    }
    text += ch;
  }
  flush();

  // gradients: one colour per character across all pieces of the gradient
  const out: Piece[] = [];
  for (let g = 0; g < gradients.length; g++) {
    const inside = pieces.filter((p) => p.gradient === g);
    const total = inside.reduce((a, p) => a + [...p.text].length, 0);
    let n = 0;
    for (const p of inside) {
      const chars = [...p.text];
      (p as Piece & { split?: Piece[] }).split = chars.map((c) => {
        const spec = gradients[g].colors;
        const i = n++;
        // gradients run end to end; a rainbow spreads the hues over the characters (like Adventure)
        const t = total > 1 ? i / (total - 1) : 0;
        let rgb: number;
        if (spec === 'rainbow') rgb = hsv(total > 0 ? i / total : 0);
        else {
          const pos = t * (spec.length - 1);
          const k = Math.min(spec.length - 2, Math.floor(pos));
          rgb = lerp(spec[k], spec[k + 1], pos - k);
        }
        return { text: c, style: { ...p.style, color: intToHex(rgb) } };
      });
    }
  }
  for (const p of pieces) out.push(...((p as Piece & { split?: Piece[] }).split ?? [p]));

  // merge neighbours with the same style
  const merged: Piece[] = [];
  for (const p of out) {
    const last = merged[merged.length - 1];
    if (last && JSON.stringify(last.style) === JSON.stringify(p.style)) last.text += p.text;
    else merged.push({ text: p.text, style: { ...p.style } });
  }
  const root: TextComponentObject = { text: '', ...base };
  root.extra = merged.map((p) => {
    const c: TextComponentObject = { text: p.text };
    if (p.style.color) c.color = p.style.color;
    for (const f of FLAGS) if (p.style[f] !== undefined) c[f] = p.style[f];
    return c;
  });
  if (root.extra.length === 0) delete root.extra;
  return root;
}

/** Plain text of formatted input (for logs and length checks). */
export function plainFormatted(input: string, miniMessage = true): string {
  const c = parseFormatted(input, { miniMessage });
  return (c.extra ?? []).map((e) => (typeof e === 'string' ? e : ((e as TextComponentObject).text ?? ''))).join('');
}

const SIMPLE_KEYS = new Set([
  'text',
  'color',
  'bold',
  'italic',
  'underlined',
  'strikethrough',
  'obfuscated',
  'extra',
  'type',
]);

/** Whether a component is only styled text (no translations, click/hover events, fonts, …). */
export function isSimpleComponent(c: TextComponent | null | undefined, depth = 0): boolean {
  if (c === null || c === undefined || typeof c === 'string') return true;
  // anything else (numbers, absurd nesting, `extra` that is no list) is kept as it is, not rewritten
  if (typeof c !== 'object' || depth > MAX_DEPTH) return false;
  if (Array.isArray(c)) return c.every((e) => isSimpleComponent(e, depth + 1));
  const o = c as Record<string, unknown>;
  if (!Object.keys(o).every((k) => SIMPLE_KEYS.has(k))) return false;
  if (o.type !== undefined && o.type !== 'text') return false;
  if (o.text !== undefined && typeof o.text !== 'string') return false;
  if (o.extra === undefined || o.extra === null) return true;
  return Array.isArray(o.extra) && isSimpleComponent(o.extra as TextComponent[], depth + 1);
}

/**
 * A simple component as `&` codes, for editing (`base` = the style the text has without codes,
 * e.g. italic for item names).
 */
export function toLegacyCodes(c: TextComponent | null | undefined, base: Style = {}): string {
  const segs: Segment[] = flatten(c, null, {});
  let out = '';
  let cur: Style = { ...base };
  for (const s of segs) {
    const want: Style = { color: s.color ?? undefined };
    for (const f of FLAGS) if (s[f]) want[f] = true;
    const dropsFlag = FLAGS.some((f) => cur[f] && !want[f]);
    if (want.color !== cur.color || dropsFlag) {
      if (want.color) out += want.color.startsWith('#') ? `&${want.color}` : `&${COLOR_CODES[want.color] ?? 'f'}`;
      else out += '&r';
      cur = { color: want.color };
    }
    for (const f of FLAGS) {
      if (want[f] && !cur[f]) {
        out += `&${FLAG_CODES[f]}`;
        cur[f] = true;
      }
    }
    out += s.text;
  }
  return out;
}
