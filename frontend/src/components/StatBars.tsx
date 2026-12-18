import { type KeyboardEvent, useEffect, useRef, useState } from 'react';
import { useServerStore } from '@/stores/server.ts';
import { assetUrl } from '../lib/api.ts';
import { armorPoints } from '../lib/armor.ts';
import type { PlayerPatch, PlayerView } from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';
import McText from './McText.tsx';

const S = 'assets/minecraft/textures/gui/sprites/hud/';

/**
 * The keys that move a range input. Only their release applies the value: Tab (walking past the
 * slider), Shift and the like leave the player alone.
 */
const SLIDER_KEYS = new Set(['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End', 'PageUp', 'PageDown']);

const movedSlider = (e: KeyboardEvent) => SLIDER_KEYS.has(e.key);

function Sprite({ path, size = 18, className }: { path: string; size?: number; className?: string }) {
  const server = useServerStore((s) => s.server.uuid);
  return (
    <img
      className={`mcm-sprite ${className ?? ''}`}
      src={assetUrl(server, path)}
      width={size}
      height={size}
      alt=''
      draggable={false}
    />
  );
}

/** A row of icons (hearts, shanks, armor) where each icon is worth 2 points. */
function IconRow({
  value,
  max,
  full,
  half,
  empty,
  reverse,
  label,
  editable,
  onPreview,
  onCommit,
  step = 1,
}: {
  value: number;
  max: number;
  full: string;
  half: string;
  empty: string;
  reverse?: boolean;
  label: string;
  editable: boolean;
  onPreview?: (v: number) => void;
  onCommit?: (v: number) => void;
  step?: number;
}) {
  const icons = Math.max(1, Math.ceil(max / 2));
  const cells = Array.from({ length: icons }, (_, i) => {
    const v = value - i * 2;
    return v >= 2 ? full : v >= 1 ? half : null;
  });
  // reversed rows (hunger, air) fill from the right like the game: the grid runs right-to-left,
  // and so does the invisible slider, so dragging follows the pointer
  const order = [...cells.keys()];
  return (
    <div className='mcm-iconrow' title={`${label}: ${Math.round(value * 10) / 10} / ${max}`}>
      <div
        className={`mcm-iconrow-icons ${reverse ? 'mcm-reverse' : ''}`}
        style={{ gridTemplateColumns: `repeat(${Math.min(10, icons)}, 18px)` }}
      >
        {order.map((i) => (
          <span key={i} className='mcm-icon-cell'>
            <Sprite path={empty} />
            {cells[i] && <Sprite path={cells[i]!} className='mcm-icon-over' />}
          </span>
        ))}
      </div>
      {editable && (
        <input
          type='range'
          className={`mcm-invisible-slider ${reverse ? 'mcm-reverse' : ''}`}
          aria-label={label}
          min={0}
          max={max}
          step={step}
          value={value}
          onChange={(e) => onPreview?.(Number(e.target.value))}
          onPointerUp={(e) => onCommit?.(Number((e.target as HTMLInputElement).value))}
          onKeyUp={(e) => movedSlider(e) && onCommit?.(Number((e.target as HTMLInputElement).value))}
        />
      )}
    </div>
  );
}

export default function StatBars({
  view,
  editable,
  onChange,
}: {
  view: PlayerView;
  editable: boolean;
  onChange: (patch: PlayerPatch) => void;
}) {
  const { t } = useExtTranslations();
  const [health, setHealth] = useState(view.health);
  const [food, setFood] = useState(view.food);
  const [xp, setXp] = useState(view.xp_progress);

  useEffect(() => setHealth(view.health), [view.health]);
  useEffect(() => setFood(view.food), [view.food]);
  useEffect(() => setXp(view.xp_progress), [view.xp_progress]);

  // what was sent last, until the player's data shows it: a value is applied once, and only a new one
  const sent = useRef<{ health?: number; food?: number; xp_progress?: number }>({});
  useEffect(() => {
    sent.current = {};
  }, [view.health, view.food, view.xp_progress]);
  const commit = (key: 'health' | 'food' | 'xp_progress', value: number) => {
    if (!Number.isFinite(value) || value === (sent.current[key] ?? view[key])) return;
    sent.current[key] = value;
    onChange({ [key]: value });
  };

  // live data has the real value; saved files only have the base, so add up the worn armor
  const attribute = view.attributes.find((a) => a.id === 'minecraft:armor')?.value ?? 0;
  const armor = Math.min(20, attribute > 0 ? attribute : armorPoints(view.equipment));
  const maxHealth = Math.min(Math.max(view.max_health, 1), 80);
  const hardcore = false;
  const heart = (kind: string) => `${S}heart/${hardcore ? `hardcore_${kind}` : kind}.png`;

  return (
    <div className='mcm-hud'>
      <div className='mcm-hud-row'>
        {armor > 0 ? (
          <IconRow
            label={t('overview.armor', {})}
            value={armor}
            max={20}
            full={`${S}armor_full.png`}
            half={`${S}armor_half.png`}
            empty={`${S}armor_empty.png`}
            editable={false}
          />
        ) : (
          <span />
        )}
        {view.air < 300 && (
          <IconRow
            label={t('overview.air', {})}
            value={Math.max(0, Math.ceil((view.air / 300) * 20))}
            max={20}
            full={`${S}air.png`}
            half={`${S}air_bursting.png`}
            empty={`${S}air_empty.png`}
            reverse
            editable={false}
          />
        )}
      </div>
      <div className='mcm-hud-row'>
        <IconRow
          label={t('overview.health', {})}
          value={health}
          max={maxHealth}
          full={heart('full')}
          half={heart('half')}
          empty={`${S}heart/container.png`}
          editable={editable}
          onPreview={setHealth}
          onCommit={(v) => commit('health', v)}
        />
        <IconRow
          label={t('overview.food', {})}
          value={food}
          max={20}
          full={`${S}food_full.png`}
          half={`${S}food_half.png`}
          empty={`${S}food_empty.png`}
          reverse
          editable={editable}
          onPreview={setFood}
          onCommit={(v) => commit('food', v)}
        />
      </div>
      <div className='mcm-xp' title={`${t('overview.experience', {})}: ${Math.round(xp * 100)}%`}>
        <span className='mcm-xp-level'>
          <McText component={{ text: String(view.xp_level), color: '#80FF20' }} scale={2} />
        </span>
        <div className='mcm-xp-bar'>
          <XpSprite path={`${S}experience_bar_background.png`} />
          <div className='mcm-xp-progress' style={{ width: `${xp * 100}%` }}>
            <XpSprite path={`${S}experience_bar_progress.png`} />
          </div>
          {editable && (
            <input
              type='range'
              className='mcm-invisible-slider'
              aria-label={t('overview.experience', {})}
              min={0}
              max={0.999}
              step={0.001}
              value={xp}
              onChange={(e) => setXp(Number(e.target.value))}
              onPointerUp={(e) => commit('xp_progress', Number((e.target as HTMLInputElement).value))}
              onKeyUp={(e) => movedSlider(e) && commit('xp_progress', Number((e.target as HTMLInputElement).value))}
            />
          )}
        </div>
      </div>
    </div>
  );
}

function XpSprite({ path }: { path: string }) {
  const server = useServerStore((s) => s.server.uuid);
  return <img className='mcm-xp-sprite' src={assetUrl(server, path)} alt='' draggable={false} />;
}
