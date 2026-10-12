import { faFlask, faHeartPulse, faInfo, faPlus, faSliders, faTrash, faUser } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Slider, Table, Text } from '@mantine/core';
import { useEffect, useMemo, useState } from 'react';
import ActionIcon from '@/elements/buttons/ActionIcon.tsx';
import Button from '@/elements/buttons/Button.tsx';
import TitleCard from '@/elements/data-display/TitleCard.tsx';
import NumberInput from '@/elements/input/NumberInput.tsx';
import Select from '@/elements/input/Select.tsx';
import Switch from '@/elements/input/Switch.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import Tooltip from '@/elements/overlays/Tooltip.tsx';
import { useServerStore } from '@/stores/server.ts';
import { viewFromSpec } from '../../components/ItemBuilder.tsx';
import ItemIcon from '../../components/ItemIcon.tsx';
import { PlayerModel } from '../../components/Skin.tsx';
import StatBars from '../../components/StatBars.tsx';
import { assetUrl } from '../../lib/api.ts';
import { idPath, roman, useLangFns } from '../../lib/gameData.ts';
import { relativeTime, useCan, usePlayerMutations } from '../../lib/hooks.ts';
import type { EffectInstance, GameMode, PlayerDetail, PlayerPatch } from '../../lib/types.ts';
import { useExtTranslations } from '../../translations.ts';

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
  const [level, setLevel] = useState(1);
  const [seconds, setSeconds] = useState<number | ''>(60);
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
        <Group gap='xs' wrap='nowrap' align='flex-end'>
          <Select
            className='flex-1'
            label={t('overview.effect', {})}
            searchable
            data={options}
            value={id}
            onChange={setId}
          />
          <NumberInput
            className='w-20'
            label={t('builder.level', {})}
            min={1}
            max={256}
            value={level}
            onChange={(v) => setLevel(Number(v) || 1)}
          />
          <NumberInput
            className='w-24'
            label={t('builder.seconds', {})}
            min={1}
            placeholder='∞'
            value={seconds}
            onChange={(v) => setSeconds(v === '' ? '' : Number(v))}
          />
          <Button
            variant='light'
            disabled={!id}
            leftSection={<FontAwesomeIcon icon={faPlus} />}
            onClick={() => {
              if (!id) return;
              onChange([
                ...effects.filter((e) => e.id !== id),
                {
                  id,
                  amplifier: level - 1,
                  duration: seconds === '' ? -1 : seconds * 20,
                  show_particles: true,
                  show_icon: true,
                },
              ]);
              setId(null);
            }}
          >
            {t('common.add', {})}
          </Button>
        </Group>
      )}
    </Stack>
  );
}

export default function OverviewTab({ detail }: { detail: PlayerDetail }) {
  const { t } = useExtTranslations();
  const names = useLangFns();
  const can = useCan();
  const view = detail.data!;
  const m = usePlayerMutations(view.uuid, detail.summary.name);
  const editable = can.edit && detail.editable;
  const patch = (p: PlayerPatch) => m.update(p).catch(() => undefined);

  const [form, setForm] = useState({
    health: view.health,
    food: view.food,
    saturation: view.saturation,
    xp_level: view.xp_level,
    fire: view.fire,
    air: view.air,
  });
  useEffect(() => {
    setForm({
      health: view.health,
      food: view.food,
      saturation: view.saturation,
      xp_level: view.xp_level,
      fire: view.fire,
      air: view.air,
    });
  }, [view.health, view.food, view.saturation, view.xp_level, view.fire, view.air]);
  const [walk, setWalk] = useState(view.abilities.walk_speed);
  const [fly, setFly] = useState(view.abilities.fly_speed);
  useEffect(() => setWalk(view.abilities.walk_speed), [view.abilities.walk_speed]);
  useEffect(() => setFly(view.abilities.fly_speed), [view.abilities.fly_speed]);

  const changed = (Object.keys(form) as (keyof typeof form)[]).filter((k) => form[k] !== view[k]);

  return (
    <div className='grid grid-cols-1 lg:grid-cols-[320px_1fr] gap-4'>
      <Stack>
        <TitleCard title={t('overview.appearance', {})} icon={<FontAwesomeIcon icon={faUser} />}>
          <Stack align='center' gap='sm'>
            <PlayerModel uuid={view.uuid} name={detail.summary.name} texture={detail.summary.skin} size={280} />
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
                [t('overview.firstJoined', {}), view.first_played ? new Date(view.first_played).toLocaleString() : '—'],
                [
                  t('overview.lastSeen', {}),
                  detail.summary.online
                    ? t('players.online', {})
                    : relativeTime(view.last_played ?? detail.summary.last_seen),
                ],
                [t('overview.dimension', {}), names.dimension(view.dimension)],
                [t('overview.position', {}), view.pos.map((v) => Math.floor(v)).join(', ')],
                [t('overview.totalXp', {}), String(view.xp_total)],
                [t('overview.score', {}), String(view.score)],
                [t('overview.recipes', {}), String(view.recipe_count)],
                ['DataVersion', String(view.data_version)],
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

      <Stack>
        <TitleCard title={t('overview.vitals', {})} icon={<FontAwesomeIcon icon={faHeartPulse} />}>
          <Stack>
            <StatBars view={view} editable={editable} onChange={patch} />
            <div className='grid grid-cols-2 md:grid-cols-3 gap-3'>
              <NumberInput
                label={t('overview.health', {})}
                min={0}
                max={view.max_health}
                step={0.5}
                decimalScale={1}
                value={form.health}
                disabled={!editable}
                onChange={(v) => setForm({ ...form, health: Number(v) })}
              />
              <NumberInput
                label={t('overview.food', {})}
                min={0}
                max={20}
                value={form.food}
                disabled={!editable}
                onChange={(v) => setForm({ ...form, food: Number(v) })}
              />
              <NumberInput
                label={t('overview.saturation', {})}
                min={0}
                max={20}
                step={0.5}
                decimalScale={1}
                value={form.saturation}
                disabled={!editable}
                onChange={(v) => setForm({ ...form, saturation: Number(v) })}
              />
              <NumberInput
                label={t('overview.level', {})}
                min={0}
                max={21863}
                value={form.xp_level}
                disabled={!editable}
                onChange={(v) => setForm({ ...form, xp_level: Number(v) })}
              />
              <NumberInput
                label={t('overview.fireTicks', {})}
                min={-20}
                max={32767}
                value={form.fire}
                disabled={!editable}
                onChange={(v) => setForm({ ...form, fire: Number(v) })}
              />
              <NumberInput
                label={t('overview.air', {})}
                min={-20}
                max={300}
                value={form.air}
                disabled={!editable}
                onChange={(v) => setForm({ ...form, air: Number(v) })}
              />
            </div>
            {editable && changed.length > 0 && (
              <Group justify='flex-end'>
                <Button
                  variant='default'
                  onClick={() =>
                    setForm({
                      health: view.health,
                      food: view.food,
                      saturation: view.saturation,
                      xp_level: view.xp_level,
                      fire: view.fire,
                      air: view.air,
                    })
                  }
                >
                  {t('common.reset', {})}
                </Button>
                <Button onClick={() => patch(Object.fromEntries(changed.map((k) => [k, form[k]])) as PlayerPatch)}>
                  {t('common.apply', {})}
                </Button>
              </Group>
            )}
          </Stack>
        </TitleCard>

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
                />
              </div>
              <div className='mt-4'>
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
                />
              </div>
            </Stack>
          </div>
        </TitleCard>

        <TitleCard title={t('overview.effects', {})} icon={<FontAwesomeIcon icon={faFlask} />}>
          <Effects effects={view.effects} editable={editable} onChange={(effects) => patch({ effects })} />
        </TitleCard>

        {view.attributes.length > 0 && (
          <TitleCard title={t('overview.attributes', {})} icon={<FontAwesomeIcon icon={faSliders} />}>
            <Table>
              <Table.Thead>
                <Table.Tr>
                  <Table.Th>{t('overview.attribute', {})}</Table.Th>
                  <Table.Th>{t('overview.base', {})}</Table.Th>
                  <Table.Th>{t('overview.value', {})}</Table.Th>
                  <Table.Th>{t('overview.modifiers', {})}</Table.Th>
                </Table.Tr>
              </Table.Thead>
              <Table.Tbody>
                {view.attributes.map((a) => (
                  <Table.Tr key={a.id}>
                    <Table.Td>
                      {names.lang?.[`attribute.name.${idPath(a.id)}`] ??
                        names.lang?.[`attribute.name.generic.${idPath(a.id)}`] ??
                        idPath(a.id)}
                    </Table.Td>
                    <Table.Td>{Number(a.base.toFixed(4))}</Table.Td>
                    <Table.Td>{Number(a.value.toFixed(4))}</Table.Td>
                    <Table.Td>
                      <Text size='xs' c='dimmed'>
                        {a.modifiers
                          .map(
                            (mo) =>
                              `${mo.id}: ${mo.amount > 0 ? '+' : ''}${Number(mo.amount.toFixed(3))}${mo.operation === 'add_value' ? '' : ' ×'}`,
                          )
                          .join(', ') || '—'}
                      </Text>
                    </Table.Td>
                  </Table.Tr>
                ))}
              </Table.Tbody>
            </Table>
          </TitleCard>
        )}
      </Stack>
    </div>
  );
}
