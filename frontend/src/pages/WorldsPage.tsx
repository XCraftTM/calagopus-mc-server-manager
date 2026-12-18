import {
  faBoxArchive,
  faChevronDown,
  faChevronRight,
  faEarthEurope,
  faFloppyDisk,
  faGavel,
  faLink,
  faPuzzlePiece,
  faRotateLeft,
  faTrash,
} from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text } from '@mantine/core';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useMemo, useRef, useState } from 'react';
import { useNavigate, useSearchParams } from 'react-router';
import { httpErrorToHuman } from '@/api/axios.ts';
import ActionIcon from '@/elements/buttons/ActionIcon.tsx';
import Button from '@/elements/buttons/Button.tsx';
import ServerContentContainer from '@/elements/containers/ServerContentContainer.tsx';
import Badge from '@/elements/data-display/Badge.tsx';
import Card from '@/elements/data-display/Card.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import EmptyState from '@/elements/feedback/EmptyState.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import Select from '@/elements/input/Select.tsx';
import Switch from '@/elements/input/Switch.tsx';
import TextInput from '@/elements/input/TextInput.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import Tabs from '@/elements/layout/Tabs.tsx';
import ConfirmationModal from '@/elements/modals/ConfirmationModal.tsx';
import Tooltip from '@/elements/overlays/Tooltip.tsx';
import { useKeyboardShortcut } from '@/plugins/quick-actions/useKeyboardShortcuts.ts';
import { usePageBreakpoint } from '@/plugins/viewport/usePageBreakpoint.ts';
import { useToast } from '@/providers/ToastProvider.tsx';
import NumberInput from '../components/NumberField.tsx';
import PluginBanner from '../components/PluginBanner.tsx';
import {
  CreateWorldButton,
  DeleteWorldButton,
  RecreateWorldButton,
  SeedRow,
  WorldJobBanner,
} from '../components/WorldActions.tsx';
import WorldControls from '../components/WorldControls.tsx';
import { DownloadWorldButton, formatBytes, ImportWorldButton } from '../components/WorldTransfer.tsx';
import { api, qk } from '../lib/api.ts';
import { useGameLang, useLangFns } from '../lib/gameData.ts';
import { relativeTime, useCan, useOverview, useServerUuid } from '../lib/hooks.ts';
import { useLiveStream } from '../lib/stream.ts';
import type { WorldEntry, WorldGroup, WorldGroupStats, WorldRule } from '../lib/types.ts';
import { unsavedChanges, useExtTranslations } from '../translations.ts';

const CATEGORIES = ['player', 'mobs', 'spawning', 'drops', 'updates', 'chat', 'misc', 'other'] as const;

/** Sync mode per group, remembered in this browser (on by default). */
function useSync(server: string) {
  const key = `mcm-world-sync-${server}`;
  const [off, setOff] = useState<string[]>(() => {
    try {
      return JSON.parse(localStorage.getItem(key) ?? '[]') as string[];
    } catch {
      return [];
    }
  });
  const set = (group: string, on: boolean) => {
    const next = on ? off.filter((g) => g !== group) : [...new Set([...off, group])];
    setOff(next);
    try {
      localStorage.setItem(key, JSON.stringify(next));
    } catch {
      // private mode: for this page only
    }
  };
  return { isOn: (group: string) => !off.includes(group), set };
}

function EnvDot({ env }: { env: WorldEntry['environment'] }) {
  return <span className={`mcm-env-dot mcm-env-${env}`} />;
}

function WorldList({
  groups,
  selected,
  onSelect,
  sync,
  stats,
}: {
  groups: WorldGroup[];
  selected: string;
  onSelect: (id: string) => void;
  sync: ReturnType<typeof useSync>;
  stats: WorldGroupStats[] | undefined;
}) {
  const { t } = useExtTranslations();
  const names = useLangFns();
  const [collapsed, setCollapsed] = useState<string[]>([]);
  return (
    <Card withBorder padding='xs' className='mcm-world-list'>
      {groups.map((g) => {
        const open = !collapsed.includes(g.id);
        const canSync = !g.shared_rules && g.worlds.length > 1;
        return (
          <div key={g.id} className='mcm-world-group'>
            <div className='mcm-world-group-head'>
              <button
                type='button'
                className='mcm-world-group-toggle'
                aria-expanded={open}
                onClick={() => setCollapsed(open ? [...collapsed, g.id] : collapsed.filter((c) => c !== g.id))}
              >
                <FontAwesomeIcon icon={open ? faChevronDown : faChevronRight} size='xs' />
                <FontAwesomeIcon icon={faEarthEurope} />
                <span className='mcm-world-group-name'>{g.id}</span>
                {g.main && (
                  <Badge size='xs' variant='light'>
                    {t('worlds.main', {})}
                  </Badge>
                )}
              </button>
              {canSync && (
                <Tooltip label={t('worlds.syncHelp', {})} multiline w={260}>
                  <span>
                    <Switch
                      size='xs'
                      label={t('worlds.sync', {})}
                      checked={sync.isOn(g.id)}
                      onChange={(e) => sync.set(g.id, e.currentTarget.checked)}
                    />
                  </span>
                </Tooltip>
              )}
            </div>
            <GroupStatsLine stats={stats?.find((s) => s.id === g.id)} />
            {open &&
              g.worlds.map((w) => (
                <button
                  key={w.id}
                  type='button'
                  className={`mcm-world-row ${w.id === selected ? 'mcm-world-row-active' : ''}`}
                  onClick={() => onSelect(w.id)}
                >
                  <EnvDot env={w.environment} />
                  <span className='min-w-0'>
                    <Text size='sm' fw={500} truncate>
                      {names.dimension(w.id)}
                    </Text>
                    <Text size='xs' c='dimmed' truncate ff='monospace'>
                      {w.folder}
                    </Text>
                  </span>
                </button>
              ))}
            {open && g.shared_rules && g.worlds.length > 1 && (
              <Text size='xs' c='dimmed' className='mcm-world-shared'>
                {t('worlds.shared', {})}
              </Text>
            )}
          </div>
        );
      })}
    </Card>
  );
}

function GroupStatsLine({ stats }: { stats: WorldGroupStats | undefined }) {
  const { t } = useExtTranslations();
  if (!stats || (stats.size === null && !stats.last_played)) return null;
  return (
    <Text size='xs' c='dimmed' className='mcm-world-group-stats'>
      {[
        stats.size !== null ? formatBytes(stats.size) : null,
        stats.last_played ? t('worlds.lastPlayed', { time: relativeTime(stats.last_played) }) : null,
      ]
        .filter(Boolean)
        .join(' · ')}
    </Text>
  );
}

function RuleInput({ rule, value, onChange }: { rule: WorldRule; value: string; onChange: (v: string) => void }) {
  if (rule.kind.type === 'bool')
    return (
      <Switch
        checked={value === 'true'}
        onChange={(e) => onChange(String(e.currentTarget.checked))}
        aria-label={rule.key}
      />
    );
  if (rule.kind.type === 'int')
    return (
      <NumberInput
        className='w-32'
        size='xs'
        min={rule.kind.min}
        max={rule.kind.max}
        value={value === '' ? '' : Number(value)}
        onChange={(v) => onChange(v === '' ? '' : String(Math.round(Number(v))))}
        aria-label={rule.key}
      />
    );
  return null;
}

function GameRules({ world, group, syncOn }: { world: WorldEntry; group: WorldGroup; syncOn: boolean }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const client = useQueryClient();
  const { addToast } = useToast();
  const lang = useGameLang();
  const names = useLangFns();
  const key = qk(server, 'world-rules', world.id);
  const { data, isLoading, error } = useQuery({ queryKey: key, queryFn: () => api.worldRules(server, world.id) });
  const [values, setValues] = useState<Record<string, string>>({});
  const [search, setSearch] = useState('');
  const [modifiedOnly, setModifiedOnly] = useState(false);
  const [saving, setSaving] = useState(false);
  const [stale, setStale] = useState(false);
  const loadedBase = useRef<{ values: Record<string, string>; sig: string } | null>(null);
  const saveRef = useRef<() => Promise<void>>(async () => undefined);

  const baseValues = loadedBase.current?.values ?? {};
  const changed = Object.fromEntries(
    (data?.rules ?? [])
      .filter((r) => values[r.key] !== undefined && values[r.key] !== (baseValues[r.key] ?? r.value))
      .map((r) => [r.key, values[r.key]]),
  );
  const dirty = Object.keys(changed).length > 0;
  const dirtyRef = useRef(false);
  dirtyRef.current = dirty;

  useEffect(() => {
    if (!data) return;
    const next = Object.fromEntries(data.rules.map((r) => [r.key, r.value]));
    const sig = JSON.stringify(next);
    if (loadedBase.current !== null && dirtyRef.current) {
      if (sig !== loadedBase.current.sig) setStale(true);
      return;
    }
    loadedBase.current = { values: next, sig };
    setValues(next);
    setStale(false);
  }, [data]);

  const reloadFromServer = () => {
    if (!data) return;
    const next = Object.fromEntries(data.rules.map((r) => [r.key, r.value]));
    loadedBase.current = { values: next, sig: JSON.stringify(next) };
    setValues(next);
    setStale(false);
  };

  const nameOf = (r: WorldRule) => {
    for (const k of r.lang) if (lang?.[k]) return lang[k];
    return r.key;
  };
  const descriptionOf = (r: WorldRule) => {
    for (const k of r.lang) if (lang?.[`${k}.description`]) return lang[`${k}.description`];
    // our own for the rules the game doesn't describe
    const own = t(`worlds.rules.${r.key}` as 'worlds.rules.keep_inventory', {});
    return own.startsWith('worlds.rules.') ? null : own;
  };

  useKeyboardShortcut('s', () => void saveRef.current(), { id: 'general.save', enabled: dirty && !saving });

  const sync = syncOn && !group.shared_rules && group.worlds.length > 1;
  const save = async () => {
    setSaving(true);
    try {
      const r = await api.saveWorldRules(server, world.id, changed, sync);
      addToast(
        r.live
          ? r.worlds.length === 1
            ? t('worlds.appliedLiveOne', {})
            : t('worlds.appliedLive', { count: String(r.worlds.length) })
          : r.worlds.length === 1
            ? t('worlds.savedFilesOne', {})
            : t('worlds.savedFiles', { count: String(r.worlds.length) }),
        'success',
      );
      loadedBase.current = null;
      setStale(false);
      for (const w of group.worlds) await client.invalidateQueries({ queryKey: qk(server, 'world-rules', w.id) });
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
    } finally {
      setSaving(false);
    }
  };
  saveRef.current = save;

  const rows = useMemo(() => {
    const q = search.trim().toLowerCase();
    return (data?.rules ?? []).filter((r) => {
      const v = values[r.key] ?? r.value;
      if (modifiedOnly && (r.default === null || v === r.default)) return false;
      if (!q) return true;
      return (
        r.key.toLowerCase().includes(q) ||
        nameOf(r).toLowerCase().includes(q) ||
        (descriptionOf(r) ?? '').toLowerCase().includes(q)
      );
    });
  }, [data, search, values, modifiedOnly, lang]);

  if (isLoading) return <Spinner.Centered />;
  if (error || !data) return <Alert color='red'>{error ? httpErrorToHuman(error) : t('worlds.failed', {})}</Alert>;

  const categoryName = (c: string) =>
    lang?.[`gamerule.category.${c}`] ?? t(`worlds.categories.${c}` as 'worlds.categories.misc', {});

  return (
    <Stack>
      {stale && (
        <Alert color='yellow'>
          <Group justify='space-between' gap='sm'>
            <Text size='sm'>{t('common.changedOnDisk', {})}</Text>
            <Button size='xs' variant='light' color='yellow' onClick={reloadFromServer}>
              {t('common.reload', {})}
            </Button>
          </Group>
        </Alert>
      )}
      <Group justify='space-between' wrap='wrap'>
        <Group gap='sm'>
          <TextInput
            className='w-72'
            placeholder={t('worlds.searchRules', {})}
            value={search}
            onChange={(e) => setSearch(e.currentTarget.value)}
          />
          <Switch
            label={t('worlds.modifiedOnly', {})}
            checked={modifiedOnly}
            onChange={(e) => setModifiedOnly(e.currentTarget.checked)}
          />
        </Group>
        <Badge variant='light' color={data.source === 'live' ? 'green' : 'gray'}>
          {data.source === 'live'
            ? t('worlds.live', {})
            : data.running
              ? t('worlds.lastSave', {})
              : t('worlds.files', {})}
        </Badge>
      </Group>
      {sync && (
        <Alert color='blue' icon={<FontAwesomeIcon icon={faLink} />}>
          {t('worlds.syncOn', { worlds: group.worlds.map((w) => names.dimension(w.id)).join(', ') })}
        </Alert>
      )}
      {CATEGORIES.map((c) => {
        const list = rows.filter((r) => r.category === c);
        if (list.length === 0) return null;
        return (
          <Card key={c} withBorder padding={0}>
            <div className='mcm-rule-category'>{categoryName(c)}</div>
            {list.map((r) => {
              const v = values[r.key] ?? r.value;
              const modified = r.default !== null && v !== r.default;
              const description = descriptionOf(r);
              return (
                <div key={r.key} className={`mcm-rule ${values[r.key] !== r.value ? 'mcm-rule-dirty' : ''}`}>
                  <div className='min-w-0'>
                    <Group gap={6} wrap='nowrap'>
                      <Text size='sm' fw={600}>
                        {nameOf(r)}
                      </Text>
                      {modified && (
                        <Tooltip label={t('worlds.modified', { default: r.default ?? '' })}>
                          <span className='mcm-rule-modified' />
                        </Tooltip>
                      )}
                    </Group>
                    {description && (
                      <Text size='xs' c='dimmed'>
                        {description}
                      </Text>
                    )}
                    <Text size='xs' c='dimmed' ff='monospace' className='mcm-rule-key'>
                      {r.key}
                    </Text>
                  </div>
                  <Group gap={6} wrap='nowrap' className='mcm-rule-control'>
                    {modified && (
                      <Tooltip label={t('worlds.resetDefault', { default: r.default ?? '' })}>
                        <ActionIcon
                          variant='subtle'
                          size='sm'
                          aria-label={t('worlds.resetDefault', { default: r.default ?? '' })}
                          onClick={() => setValues({ ...values, [r.key]: r.default ?? r.value })}
                        >
                          <FontAwesomeIcon icon={faRotateLeft} />
                        </ActionIcon>
                      </Tooltip>
                    )}
                    <RuleInput rule={r} value={v} onChange={(nv) => setValues({ ...values, [r.key]: nv })} />
                  </Group>
                </div>
              );
            })}
          </Card>
        );
      })}
      {rows.length === 0 && (
        <Text size='sm' c='dimmed'>
          {t('worlds.noRules', {})}
        </Text>
      )}
      <div className={`mcm-save-bar ${dirty ? 'mcm-save-bar-visible' : ''}`}>
        <Group gap='xs'>
          <Button
            leftSection={<FontAwesomeIcon icon={faFloppyDisk} />}
            disabled={!dirty}
            loading={saving}
            onClick={() => void save()}
          >
            {sync ? t('worlds.saveSync', { count: String(group.worlds.length) }) : t('common.save', {})}
          </Button>
          <Button variant='default' disabled={!dirty || saving} onClick={reloadFromServer}>
            {t('common.reset', {})}
          </Button>
          <Text size='xs' c='dimmed'>
            {unsavedChanges(t, Object.keys(changed).length)}
          </Text>
        </Group>
      </div>
    </Stack>
  );
}

function DatapackList() {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const client = useQueryClient();
  const navigate = useNavigate();
  const { addToast } = useToast();
  const can = useCan();
  const key = qk(server, 'datapacks');
  const { data, isLoading, error } = useQuery({ queryKey: key, queryFn: () => api.datapacks(server) });
  const [busy, setBusy] = useState<string | null>(null);
  const [removing, setRemoving] = useState<string | null>(null);

  const act = async (id: string, action: 'enable' | 'disable' | 'remove') => {
    setBusy(id);
    try {
      await api.datapackAction(server, id, action);
      addToast(data?.running ? t('worlds.packs.appliedLive', {}) : t('worlds.packs.saved', {}), 'success');
      await client.invalidateQueries({ queryKey: key });
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
    } finally {
      setBusy(null);
    }
  };

  if (isLoading) return <Spinner.Centered />;
  if (error || !data) return <Alert color='red'>{error ? httpErrorToHuman(error) : t('worlds.failed', {})}</Alert>;

  const label = (id: string) => (id.startsWith('file/') ? id.slice(5) : id);
  return (
    <Stack>
      <Group justify='space-between'>
        <Text size='sm' c='dimmed'>
          {t('worlds.packs.help', { folder: data.folder })}
        </Text>
        {can.content && (
          <Button
            variant='light'
            leftSection={<FontAwesomeIcon icon={faPuzzlePiece} />}
            onClick={() => navigate(`/server/${server}/minecraft/content`)}
          >
            {t('worlds.packs.install', {})}
          </Button>
        )}
      </Group>
      <Card withBorder padding={0}>
        {data.packs.length === 0 && (
          <Text size='sm' c='dimmed' p='md'>
            {t('worlds.packs.empty', {})}
          </Text>
        )}
        {data.packs.map((p) => (
          <div key={p.id} className='mcm-rule'>
            <Group gap='sm' wrap='nowrap' className='min-w-0'>
              <FontAwesomeIcon icon={faBoxArchive} className='opacity-60' />
              <div className='min-w-0'>
                <Group gap={6}>
                  <Text size='sm' fw={600} truncate>
                    {label(p.id)}
                  </Text>
                  <Badge size='xs' variant='light' color={p.kind === 'file' ? 'blue' : 'gray'}>
                    {t(`worlds.packs.kinds.${p.kind}`, {})}
                  </Badge>
                  {p.pending && (
                    <Badge size='xs' variant='light' color='yellow'>
                      {t('worlds.packs.pending', {})}
                    </Badge>
                  )}
                </Group>
                <Text size='xs' c='dimmed' ff='monospace'>
                  {p.id}
                  {p.size !== null ? ` · ${(p.size / 1024).toFixed(0)} KiB` : ''}
                </Text>
              </div>
            </Group>
            <Group gap={6} wrap='nowrap'>
              {p.kind === 'file' && can.filesDelete && (
                <Tooltip label={t('worlds.packs.remove', {})}>
                  <ActionIcon
                    variant='subtle'
                    color='red'
                    aria-label={t('worlds.packs.remove', {})}
                    loading={busy === p.id && removing === p.id}
                    onClick={() => setRemoving(p.id)}
                  >
                    <FontAwesomeIcon icon={faTrash} />
                  </ActionIcon>
                </Tooltip>
              )}
              <Switch
                checked={p.enabled}
                disabled={p.id === 'vanilla' || p.pending || busy === p.id}
                onChange={(e) => void act(p.id, e.currentTarget.checked ? 'enable' : 'disable')}
                aria-label={label(p.id)}
              />
            </Group>
          </div>
        ))}
      </Card>
      <ConfirmationModal
        opened={!!removing}
        onClose={() => setRemoving(null)}
        title={t('worlds.packs.removeTitle', {})}
        confirm={t('worlds.packs.remove', {})}
        onConfirmed={async () => {
          if (removing) await act(removing, 'remove');
          setRemoving(null);
        }}
      >
        {removing ? t('worlds.packs.removeText', { name: label(removing) }) : ''}
      </ConfirmationModal>
    </Stack>
  );
}

/** Datapacks in another world's folder: the server only loads the main world's, so they can be moved there. */
function OtherWorldDatapacks({ group }: { group: WorldGroup }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const client = useQueryClient();
  const { addToast } = useToast();
  const can = useCan();
  const key = qk(server, 'datapacks', group.id);
  const { data, isLoading, error } = useQuery({ queryKey: key, queryFn: () => api.groupDatapacks(server, group.id) });
  const [busy, setBusy] = useState<string | null>(null);

  if (isLoading) return <Spinner.Centered />;
  if (error || !data) return <Alert color='red'>{error ? httpErrorToHuman(error) : t('worlds.failed', {})}</Alert>;
  if (!data.folder)
    return (
      <Text size='sm' c='dimmed'>
        {t('worlds.packs.shared', {})}
      </Text>
    );

  const act = async (id: string, action: 'move_to_main' | 'remove') => {
    setBusy(id);
    try {
      await api.groupDatapackAction(server, group.id, id, action);
      addToast(action === 'remove' ? t('worlds.packs.removed', {}) : t('worlds.packs.moved', {}), 'success');
      await client.invalidateQueries({ queryKey: key });
      client.invalidateQueries({ queryKey: qk(server, 'datapacks') });
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
    } finally {
      setBusy(null);
    }
  };
  return (
    <Stack>
      <Alert color='yellow'>{t('worlds.packs.inactive', { folder: data.folder })}</Alert>
      <Card withBorder padding={0}>
        {data.packs.length === 0 && (
          <Text size='sm' c='dimmed' p='md'>
            {t('worlds.packs.empty', {})}
          </Text>
        )}
        {data.packs.map((p) => (
          <div key={p.id} className='mcm-rule'>
            <Group gap='sm' wrap='nowrap' className='min-w-0'>
              <FontAwesomeIcon icon={faBoxArchive} className='opacity-60' />
              <div className='min-w-0'>
                <Text size='sm' fw={600} truncate>
                  {p.file}
                </Text>
                <Text size='xs' c='dimmed' ff='monospace'>
                  {p.size !== null ? `${(p.size / 1024).toFixed(0)} KiB` : t('worlds.packs.folder', {})}
                </Text>
              </div>
            </Group>
            <Group gap={6} wrap='nowrap'>
              <Button size='xs' variant='light' loading={busy === p.id} onClick={() => void act(p.id, 'move_to_main')}>
                {t('worlds.packs.moveToMain', {})}
              </Button>
              {can.filesDelete && (
                <Tooltip label={t('worlds.packs.remove', {})}>
                  <ActionIcon
                    variant='subtle'
                    color='red'
                    aria-label={t('worlds.packs.remove', {})}
                    disabled={busy === p.id}
                    onClick={() => void act(p.id, 'remove')}
                  >
                    <FontAwesomeIcon icon={faTrash} />
                  </ActionIcon>
                </Tooltip>
              )}
            </Group>
          </div>
        ))}
      </Card>
    </Stack>
  );
}

/** Every world of the server, grouped, with game rules, the main world's controls and datapacks. */
export default function WorldsPage() {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const can = useCan();
  // time and weather of the main world over the live stream
  useLiveStream(server, can.settings ? ['world'] : []);
  const names = useLangFns();
  const { data: overview } = useOverview();
  const wide = usePageBreakpoint('lg');
  const sync = useSync(server);
  const [params, setParams] = useSearchParams();
  const { data, isLoading, error } = useQuery({
    queryKey: qk(server, 'worlds'),
    queryFn: () => api.worlds(server),
    enabled: !overview?.info.is_proxy,
    // a new main world shows up once the starting server has saved it
    refetchInterval: (q) => (q.state.data?.running && !q.state.data.groups.some((g) => g.worlds.length) ? 5000 : false),
  });
  const { data: stats } = useQuery({
    queryKey: qk(server, 'world-stats'),
    queryFn: () => api.worldStats(server),
    enabled: !overview?.info.is_proxy,
    staleTime: 60_000,
  });

  const all = data?.groups.flatMap((g) => g.worlds.map((w) => ({ g, w }))) ?? [];
  const selectedId = params.get('world') ?? all[0]?.w.id ?? '';
  const current = all.find((x) => x.w.id === selectedId) ?? all[0];
  const tab = params.get('tab') ?? 'rules';
  const set = (key: string, value: string) =>
    setParams(
      (p) => {
        p.set(key, value);
        return p;
      },
      { replace: true },
    );

  const isMainOverworld = !!current && current.g.main && current.w.environment === 'overworld';
  // no main world (a new server, or its world was deleted): it can be created or imported
  const noMain = !!data && !data.groups.some((g) => g.main);
  const info = overview?.info;
  const bukkit = info?.plugin_platform === 'bukkit';
  // creating and swapping worlds while the server runs is the helper plugin's job
  const worldsLive = !!data?.running && bukkit && !!info?.plugin?.capabilities?.includes('worlds');
  const live = !!current && worldsLive && !current.w.main_world && !!current.w.name;
  const deletable =
    !!current &&
    bukkit &&
    !current.w.main_world &&
    !(current.g.main && ['nether', 'end'].includes(current.w.environment)) &&
    (!data?.running || live);

  return (
    <ServerContentContainer title={t('worlds.title', {})} subtitle={t('worlds.subtitle', {})}>
      <Stack>
        <PluginBanner compact />
        <WorldJobBanner />
        {overview?.info.is_proxy ? (
          <EmptyState icon={faEarthEurope} title={t('map.proxyTitle', {})} description={t('worlds.proxy', {})} />
        ) : isLoading ? (
          <Spinner.Centered />
        ) : error || !data ? (
          <Alert color='red'>{error ? httpErrorToHuman(error) : t('worlds.none', {})}</Alert>
        ) : !current ? (
          <EmptyState
            icon={faEarthEurope}
            title={t('worlds.noneTitle', {})}
            description={data.running ? t('worlds.generating', {}) : t('worlds.noneHelp', {})}
          >
            {!data.running && (
              <Group gap='sm' justify='center'>
                <CreateWorldButton main level={data.level} />
                <ImportWorldButton canNew={false} noMain />
              </Group>
            )}
          </EmptyState>
        ) : (
          <div className='mcm-worlds-layout'>
            {wide ? (
              <Stack gap='xs'>
                <WorldList
                  groups={data.groups}
                  selected={current.w.id}
                  onSelect={(id) => set('world', id)}
                  sync={sync}
                  stats={stats}
                />
                {noMain && !data.running ? (
                  <CreateWorldButton main level={data.level} />
                ) : (
                  worldsLive && <CreateWorldButton />
                )}
                <ImportWorldButton canNew={worldsLive} noMain={noMain} />
              </Stack>
            ) : (
              <Select
                value={current.w.id}
                onChange={(v) => v && set('world', v)}
                data={data.groups.map((g) => ({
                  group: g.id,
                  items: g.worlds.map((w) => ({ value: w.id, label: `${names.dimension(w.id)} (${w.folder})` })),
                }))}
              />
            )}
            <Stack className='min-w-0'>
              <Group gap='sm'>
                <EnvDot env={current.w.environment} />
                <Text fw={700} size='xl'>
                  {names.dimension(current.w.id)}
                </Text>
                <Text c='dimmed' ff='monospace' size='sm'>
                  {current.w.folder}
                </Text>
                {!wide && !current.g.shared_rules && current.g.worlds.length > 1 && (
                  <Switch
                    size='xs'
                    label={t('worlds.sync', {})}
                    checked={sync.isOn(current.g.id)}
                    onChange={(e) => sync.set(current.g.id, e.currentTarget.checked)}
                  />
                )}
              </Group>
              <Group justify='space-between' wrap='wrap'>
                <Group gap='md'>
                  <SeedRow world={current.w} running={data.running} />
                  {current.w.players !== null && (
                    <Text size='sm' c='dimmed'>
                      {current.w.players === 0
                        ? t('worlds.playersNone', {})
                        : current.w.players === 1
                          ? t('worlds.playersOne', {})
                          : t('worlds.players', { count: String(current.w.players) })}
                    </Text>
                  )}
                </Group>
                <Group gap='xs'>
                  {!wide &&
                    (noMain && !data.running ? (
                      <CreateWorldButton main level={data.level} />
                    ) : (
                      worldsLive && <CreateWorldButton />
                    ))}
                  {!wide && <ImportWorldButton canNew={worldsLive} noMain={noMain} />}
                  <DownloadWorldButton group={current.g} />
                  <RecreateWorldButton key={current.w.id} world={current.w} running={data.running} live={live} />
                  {deletable && <DeleteWorldButton world={current.w} onDeleted={() => set('world', '')} />}
                </Group>
              </Group>
              <Tabs value={tab} onChange={(v) => set('tab', v ?? 'rules')} keepMounted={false}>
                <Tabs.List>
                  <Tabs.Tab value='rules' leftSection={<FontAwesomeIcon icon={faGavel} />}>
                    {t('worlds.tabs.rules', {})}
                  </Tabs.Tab>
                  {isMainOverworld && can.settings && (
                    <Tabs.Tab value='world' leftSection={<FontAwesomeIcon icon={faEarthEurope} />}>
                      {t('worlds.tabs.world', {})}
                    </Tabs.Tab>
                  )}
                  <Tabs.Tab value='datapacks' leftSection={<FontAwesomeIcon icon={faBoxArchive} />}>
                    {t('worlds.tabs.datapacks', {})}
                  </Tabs.Tab>
                </Tabs.List>
                <Tabs.Panel value='rules' pt='md'>
                  <GameRules key={current.w.id} world={current.w} group={current.g} syncOn={sync.isOn(current.g.id)} />
                </Tabs.Panel>
                <Tabs.Panel value='world' pt='md'>
                  {isMainOverworld && can.settings && <WorldControls />}
                </Tabs.Panel>
                <Tabs.Panel value='datapacks' pt='md'>
                  {current.g.main ? <DatapackList /> : <OtherWorldDatapacks key={current.g.id} group={current.g} />}
                </Tabs.Panel>
              </Tabs>
            </Stack>
          </div>
        )}
      </Stack>
    </ServerContentContainer>
  );
}
