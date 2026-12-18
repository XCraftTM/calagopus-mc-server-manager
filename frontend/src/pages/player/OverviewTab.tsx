import {
  faCircleInfo,
  faFlask,
  faHeartPulse,
  faInfo,
  faPlus,
  faSliders,
  faTrash,
  faUser,
} from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Slider, Text } from '@mantine/core';
import { useEffect, useMemo, useRef, useState } from 'react';
import { z } from 'zod';
import ActionIcon from '@/elements/buttons/ActionIcon.tsx';
import Button from '@/elements/buttons/Button.tsx';
import TitleCard from '@/elements/data-display/TitleCard.tsx';
import Select from '@/elements/input/Select.tsx';
import Switch from '@/elements/input/Switch.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import Tooltip from '@/elements/overlays/Tooltip.tsx';
import { useUserSetting } from '@/lib/userSettings.ts';
import { useKeyboardShortcut } from '@/plugins/quick-actions/useKeyboardShortcuts.ts';
import { useServerStore } from '@/stores/server.ts';
import { viewFromSpec } from '../../components/ItemBuilder.tsx';
import ItemIcon from '../../components/ItemIcon.tsx';
import NumberInput, { type NumberValue, numberInRange, toNumber } from '../../components/NumberField.tsx';
import { PlayerModel } from '../../components/Skin.tsx';
import StatBars from '../../components/StatBars.tsx';
import { assetUrl } from '../../lib/api.ts';
import { idPath, roman, useLangFns } from '../../lib/gameData.ts';
import { lastSeen, relativeTime, useCan, usePlayerMutations } from '../../lib/hooks.ts';
import { formatDateTime } from '../../lib/locale.ts';
import type { EffectInstance, GameMode, PlayerDetail, PlayerPatch } from '../../lib/types.ts';
import { useExtTranslations } from '../../translations.ts';
import PlayerActions from './PlayerActions.tsx';

const MODES: { mode: GameMode; icon: string }[] = [
  { mode: 'survival', icon: 'minecraft:iron_sword' },
  { mode: 'creative', icon: 'minecraft:grass_block' },
  { mode: 'adventure', icon: 'minecraft:map' },
  { mode: 'spectator', icon: 'minecraft:ender_eye' },
];

function GameModeSwitcher({
  value,
  editable,
  onChange,
}: {
  value: GameMode;
  editable: boolean;
  onChange: (g: GameMode) => void;
}) {
  const { t } = useExtTranslations();
  return (
    <div className='mcm-gamemodes' role='radiogroup' aria-label={t('overview.gamemode', {})}>
      {MODES.map((m) => (
        <Tooltip key={m.mode} label={t(`gamemode.${m.mode}`, {})}>
          <button
            type='button'
            role='radio'
            aria-checked={value === m.mode}
            className={`mcm-gamemode ${value === m.mode ? 'mcm-gamemode-active' : ''}`}
            disabled={!editable}
            onClick={() => value !== m.mode && onChange(m.mode)}
          >
            <ItemIcon item={viewFromSpec({ id: m.icon, count: 1 })} size={32} />
          </button>
        </Tooltip>
      ))}
    </div>
  );
}

function EffectIcon({ id }: { id: string }) {
  const server = useServerStore((s) => s.server.uuid);
  return (
    <img
      className='mcm-sprite'
      src={assetUrl(server, `assets/minecraft/textures/mob_effect/${idPath(id)}.png`)}
      width={18}
      height={18}
      alt=''
    />
  );
}

const ticks = (t: number) =>
  t < 0 ? '∞' : `${Math.floor(t / 1200)}:${String(Math.floor((t % 1200) / 20)).padStart(2, '0')}`;

function Effects({
  effects,
  editable,
  onChange,
}: {
  effects: EffectInstance[];
  editable: boolean;
  onChange: (e: EffectInstance[]) => void;
}) {
  const { t } = useExtTranslations();
  const names = useLangFns();
  const [id, setId] = useState<string | null>(null);
  // as typed: an emptied field stays empty (and blocks Add) instead of turning into a number
  const [level, setLevel] = useState<NumberValue>(1);
  const [seconds, setSeconds] = useState<NumberValue>(60);
  const levelValue = toNumber(level);
  const secondsValue = toNumber(seconds);
  // no duration means "until removed"
  const valid = numberInRange(level, 1, 256) && (seconds === '' || numberInRange(seconds, 1));
  const options = useMemo(
    () =>
      names.lang
        ? Object.keys(names.lang)
            .filter((k) => /^effect\.minecraft\.[a-z_]+$/.test(k))
            .map((k) => ({ value: `minecraft:${k.slice(17)}`, label: names.lang![k] }))
            .sort((a, b) => a.label.localeCompare(b.label))
        : [],
    [names.lang],
  );
  return (
    <Stack gap='xs'>
      {effects.length === 0 && (
        <Text size='sm' c='dimmed'>
          {t('overview.noEffects', {})}
        </Text>
      )}
      {effects.map((e, i) => (
        <Group key={`${e.id}-${i}`} justify='space-between' wrap='nowrap'>
          <Group gap='xs' wrap='nowrap'>
            <EffectIcon id={e.id} />
            <Text size='sm'>
              {names.effect(e.id)} {e.amplifier > 0 ? roman(e.amplifier + 1) : ''}
            </Text>
            <Text size='xs' c='dimmed'>
              {ticks(e.duration)}
            </Text>
          </Group>
          {editable && (
            <ActionIcon
              variant='subtle'
              color='red'
              onClick={() => onChange(effects.filter((_, j) => j !== i))}
              aria-label={t('common.remove', {})}
            >
              <FontAwesomeIcon icon={faTrash} />
            </ActionIcon>
          )}
        </Group>
      ))}
      {editable && (
        // phones: the effect on its own row, level/seconds/add below it
        <div className='grid grid-cols-[1fr_1fr_auto] sm:grid-cols-[1fr_5rem_6rem_auto] gap-2 items-end'>
          <Select
            className='col-span-3 sm:col-span-1'
            label={t('overview.effect', {})}
            searchable
            data={options}
            value={id}
            onChange={setId}
          />
          <NumberInput
            label={t('builder.level', {})}
            min={1}
            max={256}
            value={level}
            error={!numberInRange(level, 1, 256)}
            onChange={setLevel}
          />
          <NumberInput
            label={t('builder.seconds', {})}
            min={1}
            placeholder='∞'
            value={seconds}
            error={seconds !== '' && !numberInRange(seconds, 1)}
            onChange={setSeconds}
          />
          <Button
            variant='light'
            disabled={!id || !valid}
            leftSection={<FontAwesomeIcon icon={faPlus} />}
            onClick={() => {
              if (!id || !valid || levelValue === null) return;
              onChange([
                ...effects.filter((e) => e.id !== id),
                {
                  id,
                  amplifier: Math.round(levelValue) - 1,
                  duration: secondsValue === null ? -1 : Math.round(secondsValue * 20),
                  show_particles: true,
                  show_icon: true,
                },
              ]);
              setId(null);
            }}
          >
            {t('common.add', {})}
          </Button>
        </div>
      )}
    </Stack>
  );
}

/** A field label with its explanation in a tooltip, so fields with and without one line up. */
function HelpLabel({ label, help }: { label: string; help: string }) {
  return (
    <span className='mcm-help-label'>
      {label}
      <Tooltip label={help} multiline w={240}>
        <FontAwesomeIcon icon={faCircleInfo} className='mcm-help-icon' />
      </Tooltip>
    </span>
  );
}

const BOOL = z.boolean();

/** The number fields of the "Vitals" card. */
const VITALS = ['health', 'food', 'saturation', 'xp_level', 'fire', 'air'] as const;
type Vital = (typeof VITALS)[number];

export default function OverviewTab({ detail }: { detail: PlayerDetail }) {
  const { t } = useExtTranslations();
  const [showEquipment, setShowEquipment] = useUserSetting('dev.xcrafttm.mcmanager::model_show_equipment', BOOL, true);
  const names = useLangFns();
  const can = useCan();
  const view = detail.data!;
  const m = usePlayerMutations(view.uuid, detail.summary.name);
  const editable = can.edit && detail.editable;
  const patch = (p: PlayerPatch) => m.update(p).catch(() => undefined);

  // the fields hold what is typed (a number, or text like '' and '-' on the way to one)
  const [form, setForm] = useState<Record<Vital, NumberValue>>({
    health: view.health,
    food: view.food,
    saturation: view.saturation,
    xp_level: view.xp_level,
    fire: view.fire,
    air: view.air,
  });
  // live data refreshes every second: take new values only for fields the user hasn't changed
  const shown = useRef<Record<Vital, number>>({
    health: view.health,
    food: view.food,
    saturation: view.saturation,
    xp_level: view.xp_level,
    fire: view.fire,
    air: view.air,
  });
  useEffect(() => {
    const next = {
      health: view.health,
      food: view.food,
      saturation: view.saturation,
      xp_level: view.xp_level,
      fire: view.fire,
      air: view.air,
    };
    // the updater may run after `shown` moved on: compare with the values from before this update
    const before = shown.current;
    setForm((f) => {
      const merged = { ...f };
      for (const k of VITALS) {
        if (f[k] === before[k]) merged[k] = next[k];
      }
      return merged;
    });
    shown.current = next;
  }, [view.health, view.food, view.saturation, view.xp_level, view.fire, view.air]);
  const [walk, setWalk] = useState(view.abilities.walk_speed);
  const [fly, setFly] = useState(view.abilities.fly_speed);
  useEffect(() => setWalk(view.abilities.walk_speed), [view.abilities.walk_speed]);
  useEffect(() => setFly(view.abilities.fly_speed), [view.abilities.fly_speed]);

  // compared with the values the form took over, not the newest live ones: those arrive a render before the form
  // follows them, which flashed the Apply/Reset buttons (and moved the cards below) on every live update
  const changed = VITALS.filter((k) => form[k] !== shown.current[k]);
  // what each field accepts; an empty or half-typed field is not a 0 and is never sent
  const limits: Record<Vital, [number, number]> = {
    health: [0, view.max_health],
    food: [0, 20],
    saturation: [0, Math.max(0, toNumber(form.food) ?? shown.current.food)],
    xp_level: [0, 21863],
    fire: [-20, 32767],
    air: [-20, 300],
  };
  const invalid = changed.filter((k) => !numberInRange(form[k], ...limits[k]));
  const canApply = changed.length > 0 && invalid.length === 0;
  const latest = useRef(view);
  latest.current = view;
  const applyVitals = () => {
    if (!canApply) return Promise.resolve();
    const sent = { ...form };
    const keys = [...changed];
    return m
      .update(Object.fromEntries(keys.map((k) => [k, toNumber(sent[k])])) as PlayerPatch)
      .then(() => {
        // applied: follow the live values again (the game keeps changing hunger and saturation, and
        // caps saturation at the hunger level), instead of holding on to what was typed
        setForm((f) => {
          const next = { ...f };
          for (const k of keys) {
            if (f[k] !== sent[k]) continue;
            // field and baseline both on the latest live value, so the next refresh replaces them
            next[k] = latest.current[k];
            shown.current[k] = latest.current[k];
          }
          return next;
        });
      })
      .catch(() => undefined);
  };
  const applyRef = useRef(applyVitals);
  applyRef.current = applyVitals;
  // Ctrl+S like the rest of the panel
  useKeyboardShortcut('s', () => void applyRef.current(), {
    id: 'general.save',
    enabled: editable && canApply,
  });

  return (
    <div className='grid grid-cols-1 lg:grid-cols-[340px_1fr] gap-4'>
      <Stack>
        <TitleCard title={t('overview.appearance', {})} icon={<FontAwesomeIcon icon={faUser} />}>
          <Stack align='center' gap='sm'>
            <PlayerModel
              uuid={view.uuid}
              name={detail.summary.name}
              texture={detail.summary.skin}
              size={280}
              equipment={showEquipment ? view.equipment : null}
              mainHand={showEquipment ? (view.inventory.find((i) => i.slot === view.selected_slot) ?? null) : null}
            />
            <Switch
              size='xs'
              label={t('overview.showEquipment', {})}
              checked={showEquipment}
              onChange={(e) => setShowEquipment(e.currentTarget.checked)}
            />
            <div className='mcm-appearance-hud'>
              <StatBars view={view} editable={editable} onChange={patch} />
            </div>
            <GameModeSwitcher value={view.gamemode} editable={editable} onChange={(g) => patch({ gamemode: g })} />
            <Text size='sm' fw={600}>
              {t(`gamemode.${view.gamemode}`, {})}
            </Text>
          </Stack>
        </TitleCard>
        <TitleCard title={t('overview.facts', {})} icon={<FontAwesomeIcon icon={faInfo} />}>
          <Stack gap={6}>
            {(
              [
                [t('overview.firstJoined', {}), view.first_played ? formatDateTime(view.first_played) : '—'],
                [
                  t('overview.lastSeen', {}),
                  detail.summary.online
                    ? t('players.online', {})
                    : relativeTime(lastSeen(detail.summary, view.last_played)),
                ],
                [t('overview.dimension', {}), names.dimension(view.dimension)],
                [t('overview.position', {}), view.pos.map((v) => Math.floor(v)).join(', ')],
                [t('overview.totalXp', {}), String(view.xp_total)],
                [t('overview.score', {}), String(view.score)],
                [t('overview.recipes', {}), String(view.recipe_count)],
                [t('overview.dataVersion', {}), String(view.data_version)],
              ] as [string, string][]
            ).map(([k, v]) => (
              <Group key={k} justify='space-between' wrap='nowrap'>
                <Text size='sm' c='dimmed'>
                  {k}
                </Text>
                <Text size='sm'>{v}</Text>
              </Group>
            ))}
          </Stack>
        </TitleCard>
      </Stack>

      <Stack className='min-w-0'>
        <TitleCard title={t('overview.vitals', {})} icon={<FontAwesomeIcon icon={faHeartPulse} />}>
          <Stack>
            <div className='grid grid-cols-2 md:grid-cols-3 gap-3'>
              <NumberInput
                label={t('overview.health', {})}
                min={0}
                max={view.max_health}
                step={0.5}
                decimalScale={1}
                value={form.health}
                disabled={!editable}
                error={invalid.includes('health')}
                onChange={(v) => setForm({ ...form, health: v })}
              />
              <NumberInput
                label={t('overview.food', {})}
                min={0}
                max={20}
                value={form.food}
                disabled={!editable}
                error={invalid.includes('food')}
                onChange={(v) => setForm({ ...form, food: v })}
              />
              <NumberInput
                label={<HelpLabel label={t('overview.saturation', {})} help={t('overview.saturationHelp', {})} />}
                min={0}
                max={limits.saturation[1]}
                step={0.5}
                decimalScale={1}
                value={form.saturation}
                disabled={!editable}
                error={invalid.includes('saturation')}
                onChange={(v) => setForm({ ...form, saturation: v })}
              />
              <NumberInput
                label={t('overview.level', {})}
                min={0}
                max={21863}
                value={form.xp_level}
                disabled={!editable}
                error={invalid.includes('xp_level')}
                onChange={(v) => setForm({ ...form, xp_level: v })}
              />
              <NumberInput
                label={t('overview.fireTicks', {})}
                min={-20}
                max={32767}
                value={form.fire}
                disabled={!editable}
                error={invalid.includes('fire')}
                onChange={(v) => setForm({ ...form, fire: v })}
              />
              <NumberInput
                label={t('overview.air', {})}
                min={-20}
                max={300}
                value={form.air}
                disabled={!editable}
                error={invalid.includes('air')}
                onChange={(v) => setForm({ ...form, air: v })}
              />
            </div>
            {editable && changed.length > 0 && (
              <Group justify='flex-start'>
                <Button disabled={!canApply} onClick={() => void applyVitals()}>
                  {t('common.apply', {})}
                </Button>
                <Button variant='default' onClick={() => setForm({ ...shown.current })}>
                  {t('common.reset', {})}
                </Button>
              </Group>
            )}
          </Stack>
        </TitleCard>

        <div className='grid grid-cols-1 xl:grid-cols-2 gap-4 items-start'>
          <PlayerActions detail={detail} section='player' />
          <PlayerActions detail={detail} section='moderation' />
        </div>

        <TitleCard title={t('overview.abilities', {})} icon={<FontAwesomeIcon icon={faSliders} />}>
          <div className='grid grid-cols-1 md:grid-cols-2 gap-4'>
            <Stack gap='sm'>
              <Switch
                label={t('overview.mayFly', {})}
                checked={view.abilities.may_fly}
                disabled={!editable}
                onChange={(e) => patch({ may_fly: e.currentTarget.checked })}
              />
              <Switch
                label={t('overview.flying', {})}
                checked={view.abilities.flying}
                disabled={!editable}
                onChange={(e) => patch({ flying: e.currentTarget.checked })}
              />
              <Switch
                label={t('overview.invulnerable', {})}
                checked={view.abilities.invulnerable}
                disabled={!editable}
                onChange={(e) => patch({ invulnerable: e.currentTarget.checked })}
              />
            </Stack>
            <Stack gap='sm'>
              <div>
                <Text size='sm'>{t('overview.walkSpeed', { value: walk.toFixed(2) })}</Text>
                <Slider
                  min={0}
                  max={1}
                  step={0.01}
                  value={walk}
                  disabled={!editable}
                  onChange={setWalk}
                  onChangeEnd={(v) => patch({ walk_speed: v })}
                  marks={[{ value: 0.1, label: t('common.default', {}) }]}
                  mb='lg'
                />
              </div>
              <div>
                <Text size='sm'>{t('overview.flySpeed', { value: fly.toFixed(2) })}</Text>
                <Slider
                  min={0}
                  max={1}
                  step={0.01}
                  value={fly}
                  disabled={!editable}
                  onChange={setFly}
                  onChangeEnd={(v) => patch({ fly_speed: v })}
                  marks={[{ value: 0.05, label: t('common.default', {}) }]}
                  mb='lg'
                />
              </div>
            </Stack>
          </div>
        </TitleCard>

        <TitleCard title={t('overview.effects', {})} icon={<FontAwesomeIcon icon={faFlask} />}>
          <Effects effects={view.effects} editable={editable} onChange={(effects) => patch({ effects })} />
        </TitleCard>
      </Stack>
    </div>
  );
}
