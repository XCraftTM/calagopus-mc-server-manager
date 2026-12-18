import { useMemo } from 'react';
import { createPortal } from 'react-dom';
import { defaultMaxDamage, idPath, type Lang, roman, useGameLang } from '../lib/gameData.ts';
import { flatten, type Segment } from '../lib/text.ts';
import type { ItemView } from '../lib/types.ts';
import { potionEffects } from '../render/item.ts';
import McText from './McText.tsx';

const HARMFUL = new Set([
  'slowness',
  'mining_fatigue',
  'instant_damage',
  'nausea',
  'blindness',
  'hunger',
  'weakness',
  'poison',
  'wither',
  'unluck',
  'bad_omen',
  'darkness',
  'infested',
  'oozing',
  'weaving',
  'wind_charged',
  'raid_omen',
  'trial_omen',
]);

const SINGLE_LEVEL = new Set([
  'mending',
  'infinity',
  'silk_touch',
  'aqua_affinity',
  'flame',
  'multishot',
  'channeling',
  'binding_curse',
  'vanishing_curse',
]);

const RARITY_COLOR: Record<string, string> = {
  common: 'white',
  uncommon: 'yellow',
  rare: 'aqua',
  epic: 'light_purple',
};
const DEFAULT_RARITY: Record<string, string> = {
  enchanted_golden_apple: 'epic',
  golden_apple: 'rare',
  totem_of_undying: 'uncommon',
  nether_star: 'rare',
  elytra: 'epic',
  dragon_egg: 'epic',
  beacon: 'rare',
  conduit: 'rare',
  heavy_core: 'epic',
  mace: 'epic',
  enchanted_book: 'uncommon',
  experience_bottle: 'uncommon',
  heart_of_the_sea: 'uncommon',
  trident: 'rare',
  dragon_head: 'uncommon',
  command_block: 'epic',
  debug_stick: 'epic',
};

const line = (text: string, style: Partial<Segment> = {}): Segment[] => [{ text, ...style }];

function nameSegments(item: ItemView, lang: Lang | null): Segment[] {
  const path = idPath(item.id);
  let rarity = item.rarity ?? DEFAULT_RARITY[path] ?? 'common';
  if (item.enchantments.length > 0)
    rarity = { common: 'aqua', uncommon: 'aqua', rare: 'light_purple', epic: 'light_purple' }[rarity] ?? rarity;
  const color = RARITY_COLOR[rarity] ?? rarity;
  if (item.name) return flatten(item.name, lang, { color, italic: true });
  if (item.item_name) return flatten(item.item_name, lang, { color });
  if (item.profile_name && path === 'player_head') {
    const tpl = lang?.['block.minecraft.player_head.named'] ?? "%s's Head";
    return line(tpl.replace('%s', item.profile_name), { color });
  }
  // ids of old versions and of broken data come without a namespace
  const [ns, p] = item.id.includes(':') ? item.id.split(':', 2) : ['minecraft', item.id];
  const key = [`item.${ns}.${p}`, `block.${ns}.${p}`].find((k) => lang?.[k]);
  return line(key ? lang![key] : p.replace(/_/g, ' '), { color });
}

function enchantLine(lang: Lang | null, id: string, level: number): Segment[] {
  const [ns, p] = id.includes(':') ? id.split(':', 2) : ['minecraft', id];
  const name = lang?.[`enchantment.${ns}.${p}`] ?? p.replace(/_/g, ' ');
  const lvl = level === 1 && SINGLE_LEVEL.has(p) ? '' : ` ${lang?.[`enchantment.level.${level}`] ?? roman(level)}`;
  return line(name + lvl, { color: p.endsWith('_curse') ? 'red' : 'gray' });
}

const duration = (ticks: number) => {
  if (ticks < 0) return '∞';
  const s = Math.floor(ticks / 20);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
};

/** Tooltip lines in the same order and colors the game uses. */
export function tooltipLines(item: ItemView, lang: Lang | null, advanced = true): Segment[][] {
  const rows: Segment[][] = [nameSegments(item, lang)];
  if (item.hide_tooltip) return rows;
  const hidden = new Set(item.hidden_components);
  const path = idPath(item.id);

  if (item.container && item.container_kind === 'shulker' && !hidden.has('minecraft:container')) {
    const shown = item.container.slice(0, 5);
    for (const c of shown) {
      const name = c.name
        ? flatten(c.name, lang)
            .map((s) => s.text)
            .join('')
        : (lang?.[`item.minecraft.${idPath(c.id)}`] ?? lang?.[`block.minecraft.${idPath(c.id)}`] ?? idPath(c.id));
      rows.push(line(`${name} x${c.count}`, { color: 'white' }));
    }
    if (item.container.length > 5) {
      const tpl = lang?.['container.shulkerBox.more'] ?? 'and %s more...';
      rows.push(line(tpl.replace('%s', String(item.container.length - 5)), { color: 'white', italic: true }));
    }
  }

  if (item.potion && !hidden.has('minecraft:potion_contents')) {
    const effects = [
      ...potionEffects(item.potion.potion).map((e) => ({
        id: e,
        amplifier: /strong_/.test(item.potion?.potion ?? '') ? 1 : 0,
        duration: null as number | null,
      })),
      ...item.potion.effects.map((e) => ({
        id: idPath(e.id),
        amplifier: e.amplifier,
        duration: e.duration as number | null,
      })),
    ];
    if (effects.length === 0) rows.push(line(lang?.['effect.none'] ?? 'No Effects', { color: 'gray' }));
    for (const e of effects) {
      let text = lang?.[`effect.minecraft.${e.id}`] ?? e.id.replace(/_/g, ' ');
      if (e.amplifier > 0) text += ` ${lang?.[`potion.potency.${e.amplifier}`] ?? roman(e.amplifier + 1)}`;
      if (e.duration !== null && !e.id.startsWith('instant_')) text += ` (${duration(e.duration)})`;
      rows.push(line(text, { color: HARMFUL.has(e.id) ? 'red' : 'blue' }));
    }
  }

  if (item.trim && !hidden.has('minecraft:trim')) {
    const mat = idPath(item.trim.material);
    const pat = idPath(item.trim.pattern);
    rows.push(line(lang?.['item.minecraft.smithing_template.upgrade'] ?? 'Upgrade:', { color: 'gray' }));
    rows.push(line(` ${lang?.[`trim_pattern.minecraft.${pat}`] ?? pat}`, { color: 'gold' }));
    rows.push(line(` ${lang?.[`trim_material.minecraft.${mat}`] ?? mat}`, { color: 'gold' }));
  }

  if (!hidden.has('minecraft:enchantments'))
    for (const e of item.enchantments) rows.push(enchantLine(lang, e.id, e.level));
  if (!hidden.has('minecraft:stored_enchantments'))
    for (const e of item.stored_enchantments) rows.push(enchantLine(lang, e.id, e.level));

  if (item.dyed_color !== null && !hidden.has('minecraft:dyed_color')) {
    rows.push(
      advanced
        ? line(
            `${lang?.['item.color']?.replace('%s', '') ?? 'Color: '}#${item.dyed_color.toString(16).padStart(6, '0').toUpperCase()}`,
            { color: 'gray' },
          )
        : line(lang?.['item.dyed'] ?? 'Dyed', { color: 'gray', italic: true }),
    );
  }

  if (!hidden.has('minecraft:lore'))
    for (const l of item.lore) rows.push(flatten(l, lang, { color: 'dark_purple', italic: true }));

  if (item.attribute_modifiers.length > 0 && !hidden.has('minecraft:attribute_modifiers')) {
    rows.push([]);
    for (const m of item.attribute_modifiers) {
      const name = lang?.[`attribute.name.${idPath(m.attribute)}`] ?? idPath(m.attribute);
      const v = m.operation === 'add_value' ? m.amount : m.amount * 100;
      const sign = v >= 0 ? '+' : '';
      rows.push(
        line(`${sign}${Number(v.toFixed(2))}${m.operation === 'add_value' ? '' : '%'} ${name}`, {
          color: v >= 0 ? 'blue' : 'red',
        }),
      );
    }
  }

  if (item.unbreakable && !hidden.has('minecraft:unbreakable'))
    rows.push(line(lang?.['item.unbreakable'] ?? 'Unbreakable', { color: 'blue' }));

  if (advanced) {
    const max = item.max_damage ?? defaultMaxDamage(item.id);
    if (max && !item.unbreakable) {
      const tpl = lang?.['item.durability'] ?? 'Durability: %s / %s';
      rows.push(
        line(tpl.replace('%s', String(max - (item.damage ?? 0))).replace('%s', String(max)), { color: 'white' }),
      );
    }
    rows.push(line(item.id, { color: 'dark_gray' }));
    const comps = Object.keys(item.extra).length;
    if (comps > 0) rows.push(line(`${comps} component(s)`, { color: 'dark_gray' }));
  }
  void path;
  return rows;
}

export function TooltipBox({ rows, x, y }: { rows: Segment[][]; x: number; y: number }) {
  const segments = useMemo(() => rows.flatMap((r, i) => (i === 0 ? r : [{ text: '\n' }, ...r])), [rows]);
  const left = Math.min(x + 14, window.innerWidth - 420);
  return createPortal(
    <div className='mcm-tooltip' style={{ left: Math.max(4, left), top: Math.max(4, y - 18) }}>
      <McText segments={segments} scale={2} firstLineGap={2} />
    </div>,
    document.body,
  );
}

export default function ItemTooltip({ item, x, y }: { item: ItemView; x: number; y: number }) {
  const lang = useGameLang();
  const rows = useMemo(() => tooltipLines(item, lang), [item, lang]);
  return <TooltipBox rows={rows} x={x} y={y} />;
}
