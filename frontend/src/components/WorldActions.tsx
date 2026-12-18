import {
  faArrowsRotate,
  faCheck,
  faCopy,
  faDiceFive,
  faPen,
  faPlus,
  faTrash,
  faXmark,
} from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text } from '@mantine/core';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import ActionIcon from '@/elements/buttons/ActionIcon.tsx';
import Button from '@/elements/buttons/Button.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import Select from '@/elements/input/Select.tsx';
import Switch from '@/elements/input/Switch.tsx';
import TextInput from '@/elements/input/TextInput.tsx';
import Group from '@/elements/layout/Group.tsx';
import SegmentedControl from '@/elements/layout/SegmentedControl.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import ConfirmationModal from '@/elements/modals/ConfirmationModal.tsx';
import { Modal } from '@/elements/modals/Modal.tsx';
import Tooltip from '@/elements/overlays/Tooltip.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import { api, qk } from '../lib/api.ts';
import { useLangFns } from '../lib/gameData.ts';
import { useCan, useServerUuid } from '../lib/hooks.ts';
import type { WorldEntry, WorldGeneration } from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';

/** The game's flat world presets, in its order. */
export const FLAT_PRESETS = [
  'classic_flat',
  'tunnelers_dream',
  'water_world',
  'overworld',
  'snowy_kingdom',
  'bottomless_pit',
  'desert',
  'redstone_ready',
  'the_void',
] as const;

/** A random 64-bit seed as text (like the game's). */
const randomSeed = () => {
  const a = new Uint32Array(2);
  crypto.getRandomValues(a);
  return BigInt.asIntN(64, (BigInt(a[0]) << 32n) | BigInt(a[1])).toString();
};

function GenerationFields({ value, onChange }: { value: WorldGeneration; onChange: (g: WorldGeneration) => void }) {
  const { t } = useExtTranslations();
  return (
    <Stack gap='sm'>
      <div>
        <Text size='sm' fw={500} mb={4}>
          {t('worlds.gen.type', {})}
        </Text>
        <SegmentedControl
          fullWidth
          value={value.kind}
          onChange={(v) =>
            onChange({
              ...value,
              kind: v as WorldGeneration['kind'],
              preset: v === 'flat' ? (value.preset ?? 'classic_flat') : null,
            })
          }
          data={(['normal', 'flat', 'large_biomes', 'amplified'] as const).map((k) => ({
            value: k,
            label: t(`worlds.gen.kinds.${k}`, {}),
          }))}
        />
      </div>
      {value.kind === 'flat' && (
        <div className='mcm-preset-grid'>
          {FLAT_PRESETS.map((p) => (
            <button
              key={p}
              type='button'
              className={`mcm-preset ${value.preset === p ? 'mcm-preset-active' : ''}`}
              onClick={() => onChange({ ...value, preset: p })}
            >
              <Text size='sm' fw={600}>
                {t(`worlds.gen.presets.${p}.name`, {})}
              </Text>
              <Text size='xs' c='dimmed'>
                {t(`worlds.gen.presets.${p}.text`, {})}
              </Text>
            </button>
          ))}
        </div>
      )}
      <Switch
        label={t('worlds.gen.structures', {})}
        description={t('worlds.gen.structuresHelp', {})}
        checked={value.structures}
        onChange={(e) => onChange({ ...value, structures: e.currentTarget.checked })}
      />
    </Stack>
  );
}

function SeedField({ value, onChange, label }: { value: string; onChange: (v: string) => void; label: string }) {
  const { t } = useExtTranslations();
  return (
    <TextInput
      label={label}
      description={t('worlds.gen.seedHelp', {})}
      placeholder={t('worlds.gen.seedRandom', {})}
      value={value}
      maxLength={64}
      onChange={(e) => onChange(e.currentTarget.value)}
      rightSection={
        <Tooltip label={t('worlds.gen.dice', {})}>
          <ActionIcon variant='subtle' onClick={() => onChange(randomSeed())} aria-label={t('worlds.gen.dice', {})}>
            <FontAwesomeIcon icon={faDiceFive} />
          </ActionIcon>
        </Tooltip>
      }
    />
  );
}

const DEFAULT_GEN: WorldGeneration = { kind: 'normal', preset: null, structures: true };

export function CreateWorldButton({ main, level }: { main?: boolean; level?: string } = {}) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const client = useQueryClient();
  const { addToast } = useToast();
  const [opened, setOpened] = useState(false);
  // a server without a world gets its main world: the level name is the usual choice
  const [name, setName] = useState(main ? (level ?? 'world') : '');
  const [environment, setEnvironment] = useState('normal');
  const [generation, setGeneration] = useState<WorldGeneration>(DEFAULT_GEN);
  const [seed, setSeed] = useState('');
  const [busy, setBusy] = useState(false);
  const valid = /^[a-z0-9_-]{1,32}$/.test(name);

  const create = async () => {
    setBusy(true);
    try {
      await api.createWorld(server, {
        name,
        environment: main ? 'normal' : environment,
        generation,
        seed: seed.trim() || null,
      });
      addToast(main ? t('worlds.createdMain', { name }) : t('worlds.created', { name }), 'success');
      setOpened(false);
      if (!main) setName('');
      await client.invalidateQueries({ queryKey: qk(server, 'worlds') });
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <Button
        variant={main ? 'filled' : 'light'}
        leftSection={<FontAwesomeIcon icon={faPlus} />}
        onClick={() => setOpened(true)}
      >
        {main ? t('worlds.createMain', {}) : t('worlds.create', {})}
      </Button>
      <Modal
        className='mcm-root'
        opened={opened}
        onClose={() => setOpened(false)}
        title={main ? t('worlds.createMain', {}) : t('worlds.create', {})}
        size='lg'
      >
        <Stack>
          <TextInput
            label={t('worlds.name', {})}
            description={t('worlds.nameHelp', {})}
            value={name}
            maxLength={32}
            onChange={(e) => setName(e.currentTarget.value.toLowerCase())}
            data-autofocus
          />
          {!main && (
            <Select
              label={t('worlds.environment', {})}
              value={environment}
              onChange={(v) => v && setEnvironment(v)}
              data={(['normal', 'nether', 'the_end'] as const).map((e) => ({
                value: e,
                label: t(`worlds.environments.${e}`, {}),
              }))}
            />
          )}
          {(main || environment === 'normal') && <GenerationFields value={generation} onChange={setGeneration} />}
          <SeedField value={seed} onChange={setSeed} label={t('worlds.gen.seed', {})} />
          <Text size='xs' c='dimmed'>
            {main ? t('worlds.createMainHelp', {}) : t('worlds.createHelp', {})}
          </Text>
          <Group gap='xs'>
            <Button
              leftSection={<FontAwesomeIcon icon={faPlus} />}
              disabled={!valid}
              loading={busy}
              onClick={() => void create()}
            >
              {t('worlds.createButton', {})}
            </Button>
            <Button variant='default' onClick={() => setOpened(false)}>
              {t('common.cancel', {})}
            </Button>
          </Group>
        </Stack>
      </Modal>
    </>
  );
}

/** Recreate (live for Bukkit's extra worlds, nether and end; with a restart for the main world). */
export function RecreateWorldButton({ world, running, live }: { world: WorldEntry; running: boolean; live: boolean }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const client = useQueryClient();
  const { addToast } = useToast();
  const can = useCan();
  const [opened, setOpened] = useState(false);
  const [generation, setGeneration] = useState<WorldGeneration>(DEFAULT_GEN);
  const [seedMode, setSeedMode] = useState<'keep' | 'random' | 'custom'>('keep');
  const [seed, setSeed] = useState('');
  const [keepPlayers, setKeepPlayers] = useState(true);
  const [busy, setBusy] = useState(false);
  // dimensions of the main world come back with its settings unless the plugin makes them
  const settings = live || world.main_world || world.managed;

  const recreate = async () => {
    setBusy(true);
    try {
      const r = await api.recreateWorld(server, {
        world: world.id,
        generation: settings ? generation : DEFAULT_GEN,
        seed: !settings ? 'keep' : seedMode === 'custom' ? seed : seedMode,
        keep_players: keepPlayers,
      });
      addToast(r.mode === 'live' ? t('worlds.recreatedLive', {}) : t('worlds.recreateStarted', {}), 'success');
      setOpened(false);
      await client.invalidateQueries({ queryKey: qk(server, 'world-job') });
      await client.invalidateQueries({ queryKey: qk(server, 'worlds') });
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
    } finally {
      setBusy(false);
    }
  };

  const trigger = (
    <Button
      variant='default'
      leftSection={<FontAwesomeIcon icon={faArrowsRotate} />}
      disabled={!can.filesDelete}
      onClick={() => setOpened(true)}
    >
      {t('worlds.recreate', {})}
    </Button>
  );

  return (
    <>
      {can.filesDelete ? (
        trigger
      ) : (
        <Tooltip label={t('worlds.needsDelete', {})}>
          <span>{trigger}</span>
        </Tooltip>
      )}
      <Modal
        className='mcm-root'
        opened={opened}
        onClose={() => setOpened(false)}
        title={t('worlds.recreateTitle', {})}
        size='lg'
      >
        <Stack>
          <Alert color={live ? 'yellow' : 'orange'}>
            {live
              ? t('worlds.recreateLiveText', {})
              : world.main_world
                ? running
                  ? t('worlds.recreateMainRunning', {})
                  : t('worlds.recreateMainStopped', {})
                : running
                  ? t('worlds.recreateRestart', {})
                  : t('worlds.recreateStopped', {})}
          </Alert>
          {settings ? (
            <>
              <GenerationFields value={generation} onChange={setGeneration} />
              <div>
                <Text size='sm' fw={500} mb={4}>
                  {t('worlds.gen.seed', {})}
                </Text>
                <SegmentedControl
                  value={seedMode}
                  onChange={(v) => setSeedMode(v as typeof seedMode)}
                  data={[
                    { value: 'keep', label: t('worlds.gen.seedKeep', {}) },
                    { value: 'random', label: t('worlds.gen.seedNew', {}) },
                    { value: 'custom', label: t('worlds.gen.seedCustom', {}) },
                  ]}
                />
              </div>
              {seedMode === 'custom' && <SeedField value={seed} onChange={setSeed} label={t('worlds.gen.seed', {})} />}
            </>
          ) : (
            <Text size='sm' c='dimmed'>
              {t('worlds.recreateSameSettings', {})}
            </Text>
          )}
          {world.main_world && (
            <Switch
              label={t('worlds.keepPlayers', {})}
              description={t('worlds.keepPlayersHelp', {})}
              checked={keepPlayers}
              onChange={(e) => setKeepPlayers(e.currentTarget.checked)}
            />
          )}
          <Group gap='xs'>
            <Button
              color='red'
              leftSection={<FontAwesomeIcon icon={faArrowsRotate} />}
              loading={busy}
              disabled={settings && seedMode === 'custom' && !seed.trim()}
              onClick={() => void recreate()}
            >
              {t('worlds.recreateButton', {})}
            </Button>
            <Button variant='default' onClick={() => setOpened(false)}>
              {t('common.cancel', {})}
            </Button>
          </Group>
        </Stack>
      </Modal>
    </>
  );
}

export function DeleteWorldButton({ world, onDeleted }: { world: WorldEntry; onDeleted: () => void }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const client = useQueryClient();
  const { addToast } = useToast();
  const can = useCan();
  const [opened, setOpened] = useState(false);
  const trigger = (
    <Button
      variant='default'
      color='red'
      leftSection={<FontAwesomeIcon icon={faTrash} />}
      disabled={!can.filesDelete}
      onClick={() => setOpened(true)}
    >
      {t('worlds.delete', {})}
    </Button>
  );
  return (
    <>
      {can.filesDelete ? (
        trigger
      ) : (
        <Tooltip label={t('worlds.needsDelete', {})}>
          <span>{trigger}</span>
        </Tooltip>
      )}
      <ConfirmationModal
        opened={opened}
        onClose={() => setOpened(false)}
        title={t('worlds.deleteTitle', {})}
        confirm={t('worlds.delete', {})}
        onConfirmed={async () => {
          try {
            await api.deleteWorld(server, world.id);
            addToast(t('worlds.deleted', {}), 'success');
            onDeleted();
            await client.invalidateQueries({ queryKey: qk(server, 'worlds') });
          } catch (e) {
            addToast(httpErrorToHuman(e), 'error');
          }
          setOpened(false);
        }}
      >
        {t('worlds.deleteText', { folder: world.folder })}
      </ConfirmationModal>
    </>
  );
}

/** The seed with copy, and (server stopped) edit. */
export function SeedRow({ world, running }: { world: WorldEntry; running: boolean }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const client = useQueryClient();
  const { addToast } = useToast();
  const [editing, setEditing] = useState(false);
  const [value, setValue] = useState(world.seed ?? '');
  useEffect(() => {
    if (!editing) setValue(world.seed ?? '');
  }, [world.seed, editing]);
  const save = async () => {
    try {
      await api.setWorldSeed(server, world.id, value);
      addToast(t('worlds.seedSaved', {}), 'success');
      setEditing(false);
      await client.invalidateQueries({ queryKey: qk(server, 'worlds') });
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
    }
  };
  if (editing)
    return (
      <Group gap={6} wrap='nowrap'>
        <TextInput size='xs' className='w-64' value={value} onChange={(e) => setValue(e.currentTarget.value)} />
        <ActionIcon variant='light' onClick={() => void save()} aria-label={t('common.save', {})}>
          <FontAwesomeIcon icon={faCheck} />
        </ActionIcon>
        <ActionIcon variant='subtle' onClick={() => setEditing(false)} aria-label={t('common.cancel', {})}>
          <FontAwesomeIcon icon={faXmark} />
        </ActionIcon>
      </Group>
    );
  return (
    <Group gap={6} wrap='nowrap'>
      <Text size='sm' c='dimmed'>
        {t('worlds.gen.seed', {})}:
      </Text>
      <Text size='sm' ff='monospace'>
        {world.seed ?? '—'}
      </Text>
      {world.seed && (
        <Tooltip label={t('worlds.copySeed', {})}>
          <ActionIcon
            size='sm'
            variant='subtle'
            onClick={() => navigator.clipboard?.writeText(world.seed ?? '')}
            aria-label={t('worlds.copySeed', {})}
          >
            <FontAwesomeIcon icon={faCopy} />
          </ActionIcon>
        </Tooltip>
      )}
      <Tooltip label={running ? t('worlds.seedRunning', {}) : t('worlds.editSeed', {})} multiline w={260}>
        <ActionIcon
          size='sm'
          variant='subtle'
          disabled={running}
          onClick={() => setEditing(true)}
          aria-label={t('worlds.editSeed', {})}
        >
          <FontAwesomeIcon icon={faPen} />
        </ActionIcon>
      </Tooltip>
    </Group>
  );
}

/** Progress of a restart-based recreation, polled while it runs. */
export function WorldJobBanner() {
  const { t } = useExtTranslations();
  const names = useLangFns();
  const server = useServerUuid();
  const client = useQueryClient();
  const { data: job } = useQuery({
    queryKey: qk(server, 'world-job'),
    queryFn: () => api.worldJob(server),
    refetchInterval: (q) => (q.state.data && !q.state.data.finished ? 1500 : false),
  });
  const [shownDone, setShownDone] = useState<number | null>(null);
  const [hosting, setHosting] = useState(false);
  const can = useCan();
  const { addToast } = useToast();
  useEffect(() => {
    if (job?.finished && job.finished !== shownDone) {
      setShownDone(job.finished);
      client.invalidateQueries({ queryKey: qk(server, 'worlds') });
      client.invalidateQueries({ queryKey: qk(server, 'world-rules') });
      client.invalidateQueries({ queryKey: qk(server, 'world-stats') });
    }
  }, [job?.finished]);
  // finished jobs stay visible for a minute
  if (!job || (job.finished && Date.now() - job.finished > 60_000)) return null;
  const color = job.step === 'failed' ? 'red' : job.step === 'done' ? 'green' : 'blue';
  const d = job.detail;
  return (
    <Alert
      color={color}
      title={
        job.kind === 'import'
          ? t('worlds.job.importTitle', { world: job.world })
          : t('worlds.job.title', { world: names.dimension(job.world) })
      }
    >
      <Stack gap={4}>
        <span>
          {job.step === 'failed' ? (job.error ?? t('worlds.job.failed', {})) : t(`worlds.job.steps.${job.step}`, {})}
        </span>
        {d?.level_name && (
          <Text size='sm'>{t('worlds.transfer.found', { name: d.level_name, version: d.version ?? '?' })}</Text>
        )}
        {d?.resource_pack && (
          <Group gap='xs'>
            <Text size='sm'>{t('worlds.transfer.resourcePack', { file: d.resource_pack })}</Text>
            {job.step === 'done' && can.settings && (
              <Button
                size='compact-sm'
                variant='light'
                loading={hosting}
                onClick={async () => {
                  setHosting(true);
                  try {
                    await api.hostResourcePack(server, d.resource_pack!);
                    addToast(t('worlds.transfer.packUsed', {}), 'success');
                  } catch (e) {
                    addToast(httpErrorToHuman(e), 'error');
                  } finally {
                    setHosting(false);
                  }
                }}
              >
                {t('worlds.transfer.usePack', {})}
              </Button>
            )}
          </Group>
        )}
        {d?.datapacks && job.step === 'done' && <Text size='sm'>{t('worlds.transfer.datapacks', {})}</Text>}
      </Stack>
    </Alert>
  );
}
