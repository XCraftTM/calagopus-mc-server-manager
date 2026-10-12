import type { Lang } from './gameData.ts';
import type { TextComponent, TextComponentObject } from './types.ts';

export interface Style {
  color?: string;
  bold?: boolean;
  italic?: boolean;
  underlined?: boolean;
  strikethrough?: boolean;
  obfuscated?: boolean;
}

export interface Segment extends Style {
  text: string;
}

export const NAMED_COLORS: Record<string, string> = {
  black: '#000000',
  dark_blue: '#0000AA',
  dark_green: '#00AA00',
  dark_aqua: '#00AAAA',
  dark_red: '#AA0000',
  dark_purple: '#AA00AA',
  gold: '#FFAA00',
  gray: '#AAAAAA',
  dark_gray: '#555555',
  blue: '#5555FF',
  green: '#55FF55',
  aqua: '#55FFFF',
  red: '#FF5555',
  light_purple: '#FF55FF',
  yellow: '#FFFF55',
  white: '#FFFFFF',
};

const CODE_COLORS = '0123456789abcdef';
const CODE_NAMES = Object.keys(NAMED_COLORS);

export function colorHex(color: string | undefined, fallback = '#FFFFFF') {
  if (!color) return fallback;
  if (color.startsWith('#')) return color;
  return NAMED_COLORS[color] ?? fallback;
}

/** Splits legacy `§` formatting codes. */
export function parseLegacy(text: string, base: Style): Segment[] {
  if (!text.includes('§')) return [{ ...base, text }];
  const out: Segment[] = [];
  let style: Style = { ...base };
  let buf = '';
  for (let i = 0; i < text.length; i++) {
    if (text[i] === '§' && i + 1 < text.length) {
      if (buf) out.push({ ...style, text: buf });
      buf = '';
      const code = text[++i].toLowerCase();
      const ci = CODE_COLORS.indexOf(code);
      if (ci >= 0) style = { color: CODE_NAMES[ci] };
      else if (code === 'l') style = { ...style, bold: true };
      else if (code === 'o') style = { ...style, italic: true };
      else if (code === 'n') style = { ...style, underlined: true };
      else if (code === 'm') style = { ...style, strikethrough: true };
      else if (code === 'k') style = { ...style, obfuscated: true };
      else if (code === 'r') style = { ...base };
      continue;
    }
    buf += text[i];
  }
  if (buf) out.push({ ...style, text: buf });
  return out;
}

function format(template: string, args: string[]) {
  let i = 0;
  return template.replace(/%(?:(\d+)\$)?([sd%])/g, (_m, idx, kind) => {
    if (kind === '%') return '%';
    const n = idx ? Number(idx) - 1 : i++;
    return args[n] ?? '';
  });
}

/** Flattens a text component into styled segments (styles inherit to children). */
export function flatten(component: TextComponent | null | undefined, lang: Lang | null, base: Style = {}): Segment[] {
  if (component === null || component === undefined) return [];
  if (typeof component === 'string') return parseLegacy(component, base);
  if (Array.isArray(component)) {
    if (component.length === 0) return [];
    // first element is the parent of the rest
    const [first, ...rest] = component;
    const firstStyle = typeof first === 'object' && !Array.isArray(first) ? inherit(base, first) : base;
    return [...flatten(first, lang, base), ...rest.flatMap((c) => flatten(c, lang, firstStyle))];
  }
  const c = component as TextComponentObject;
  const style = inherit(base, c);
  let own: Segment[] = [];
  if (typeof c.text === 'string' || typeof c.text === 'number') {
    own = parseLegacy(String(c.text), style);
  } else if (typeof c.translate === 'string') {
    const args = (c.with ?? []).map((w) =>
      flatten(w, lang)
        .map((s) => s.text)
        .join(''),
    );
    const template = lang?.[c.translate] ?? c.fallback ?? c.translate;
    own = parseLegacy(format(template, args), style);
  } else if (typeof c.keybind === 'string') {
    own = [{ ...style, text: String(c.keybind) }];
  } else if (typeof c.selector === 'string') {
    own = [{ ...style, text: String(c.selector) }];
  } else if (c.score && typeof c.score === 'object') {
    own = [{ ...style, text: String((c.score as { value?: unknown }).value ?? '') }];
  }
  const extra = (c.extra ?? []).flatMap((e) => flatten(e, lang, style));
  return [...own, ...extra];
}

function inherit(base: Style, c: TextComponentObject): Style {
  const pick = (k: keyof Style) => (c[k] !== undefined ? Boolean(c[k]) : base[k]);
  return {
    color: typeof c.color === 'string' ? c.color : base.color,
    bold: pick('bold') as boolean | undefined,
    italic: pick('italic') as boolean | undefined,
    underlined: pick('underlined') as boolean | undefined,
    strikethrough: pick('strikethrough') as boolean | undefined,
    obfuscated: pick('obfuscated') as boolean | undefined,
  };
}

export const plainText = (component: TextComponent | null | undefined, lang: Lang | null) =>
  flatten(component, lang)
    .map((s) => s.text)
    .join('');

/** Splits segments into lines on `\n`. */
export function lines(segments: Segment[]): Segment[][] {
  const out: Segment[][] = [[]];
  for (const s of segments) {
    const parts = s.text.split('\n');
    parts.forEach((p, i) => {
      if (i > 0) out.push([]);
      if (p) out[out.length - 1].push({ ...s, text: p });
    });
  }
  return out;
}
