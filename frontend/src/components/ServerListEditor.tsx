import {
  faFileCode,
  faFloppyDisk,
  faMagnifyingGlass,
  faPlus,
  faRotate,
  faTrash,
  faUsers,
} from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Table, Text } from '@mantine/core';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useMemo, useRef, useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import ActionIcon from '@/elements/buttons/ActionIcon.tsx';
import Button from '@/elements/buttons/Button.tsx';
import Badge from '@/elements/data-display/Badge.tsx';
import Card from '@/elements/data-display/Card.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import Select from '@/elements/input/Select.tsx';
import Switch from '@/elements/input/Switch.tsx';
import TextInput from '@/elements/input/TextInput.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import Tooltip from '@/elements/overlays/Tooltip.tsx';
import { useKeyboardShortcut } from '@/plugins/quick-actions/useKeyboardShortcuts.ts';
import { useToast } from '@/providers/ToastProvider.tsx';
import { configsApi, qk } from '../lib/api.ts';
import { isSubmitEnter } from '../lib/browser.ts';
import { useCan, useServerUuid } from '../lib/hooks.ts';
import type { ServerListEntry, ServerListKind } from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';
import { PlayerHead } from './Skin.tsx';

/** The server's player lists, edited as tables instead of JSON. */
export const LIST_FILES: Record<string, ServerListKind> = {
  'ops.json': 'ops',
  'whitelist.json': 'whitelist',
  'banned-players.json': 'banned_players',
  'banned-ips.json': 'banned_ips',
  'usercache.json': 'usercache',
  // Pumpkin keeps them in data/
  'data/ops.json': 'ops',
  'data/whitelist.json': 'whitelist',
  'data/banned-players.json': 'banned_players',
  'data/banned-ips.json': 'banned_ips',
  'data/usercache.json': 'usercache',
};

/** `2026-10-15 14:03:00 +0200`, the date format of the game's ban lists (local time). */
function mcDate(d: Date) {
  const p = (n: number) => String(Math.abs(n)).padStart(2, '0');
  const off = -d.getTimezoneOffset();
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}:${p(
    d.getSeconds(),
  )} ${off >= 0 ? '+' : '-'}${p(Math.floor(Math.abs(off) / 60))}${p(Math.abs(off) % 60)}`;
}

const DURATIONS = [
  { value: 'forever', hours: 0 },
  { value: '1h', hours: 1 },
  { value: '1d', hours: 24 },
  { value: '7d', hours: 24 * 7 },
  { value: '30d', hours: 24 * 30 },
] as const;

const keyOf = (kind: ServerListKind, e: ServerListEntry) => (kind === 'banned_ips' ? e.ip : e.uuid) ?? '';

function AddForm({
  kind,
  entries,
  running,
  onAdd,
}: {
  kind: ServerListKind;
  entries: ServerListEntry[];
  running: boolean;
  onAdd: (e: ServerListEntry) => void;
}) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const { addToast } = useToast();
  const [who, setWho] = useState('');
  const [reason, setReason] = useState('');
  const [duration, setDuration] = useState<string>('forever');
  const [level, setLevel] = useState('4');
  const [bypass, setBypass] = useState(false);
  const [busy, setBusy] = useState(false);
  const bans = kind === 'banned_players' || kind === 'banned_ips';

  const add = async () => {
    const value = who.trim();
    if (!value) return;
    setBusy(true);
    try {
      const base: ServerListEntry = kind === 'banned_ips' ? { ip: value } : await configsApi.lookup(server, value);
      if (entries.some((e) => keyOf(kind, e) === keyOf(kind, base))) {
        addToast(t('lists.duplicate', { name: base.name ?? value }), 'error');
        return;
      }
      const hours = DURATIONS.find((d) => d.value === duration)?.hours ?? 0;
      const entry: ServerListEntry =
        kind === 'ops'
          ? { ...base, level: Number(level), bypassesPlayerLimit: bypass }
          : bans
            ? {
                ...base,
                created: mcDate(new Date()),
                source: 'Panel',
                expires: hours ? mcDate(new Date(Date.now() + hours * 3600_000)) : 'forever',
                reason: reason.trim() || 'Banned by an operator.',
              }
            : base;
      onAdd(entry);
      setWho('');
      setReason('');
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
    } finally {
      setBusy(false);
    }
  };

  return (
    <Group gap='sm' align='flex-end' className='mcm-list-add'>
      <TextInput
        className='min-w-40 flex-1'
        label={kind === 'banned_ips' ? t('lists.ip', {}) : t('lists.player', {})}
        placeholder={kind === 'banned_ips' ? '203.0.113.7' : 'Steve'}
        value={who}
        onChange={(e) => setWho(e.currentTarget.value)}
        onKeyDown={(e) => isSubmitEnter(e) && void add()}
      />
      {kind === 'ops' && (
        <>
          <Select
            className='w-36'
            label={t('lists.level', {})}
            value={level}
            onChange={(v) => v && setLevel(v)}
            disabled={running}
            data={['1', '2', '3', '4'].map((l) => ({
              value: l,
              label: t(`lists.levels.${l}` as 'lists.levels.4', {}),
            }))}
          />
          <Switch
            className='mb-2'
            label={t('lists.bypass', {})}
            checked={bypass}
            disabled={running}
            onChange={(e) => setBypass(e.currentTarget.checked)}
          />
        </>
      )}
      {bans && (
        <>
          <TextInput
            className='min-w-40 flex-1'
            label={t('lists.reason', {})}
            placeholder='Banned by an operator.'
            value={reason}
            onChange={(e) => setReason(e.currentTarget.value)}
          />
          <Select
            className='w-36'
            label={t('lists.duration', {})}
            value={duration}
            onChange={(v) => v && setDuration(v)}
            data={DURATIONS.filter((d) => !(running && kind === 'banned_ips' && d.hours)).map((d) => ({
              value: d.value,
              label: t(`lists.durations.${d.value}` as 'lists.durations.forever', {}),
            }))}
          />
        </>
      )}
      <Button leftSection={<FontAwesomeIcon icon={faPlus} />} loading={busy} disabled={!who.trim()} onClick={add}>
        {t('lists.add', {})}
      </Button>
    </Group>
  );
}

/**
 * `ops.json`, `whitelist.json`, the ban lists and the user cache as a table: add by name (the uuid
 * comes from Mojang or the offline-mode scheme), change, remove. A running server takes additions and
 * removals at once (through the helper or commands); a stopped one gets the file.
 */
export default function ServerListEditor({ path, onText }: { path: string; onText: () => void }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const client = useQueryClient();
  const { addToast } = useToast();
  const can = useCan();
  const key = qk(server, 'config-list', path);
  const { data, isLoading, error, refetch } = useQuery({ queryKey: key, queryFn: () => configsApi.list(server, path) });
  const [entries, setEntries] = useState<ServerListEntry[]>([]);
  const [filter, setFilter] = useState('');
  const [saving, setSaving] = useState(false);
  const [stale, setStale] = useState(false);
  const loadedSha = useRef<string | null>(null);
  const loadedEntries = useRef('[]');
  const saveRef = useRef<() => Promise<void>>(async () => undefined);

  const kind = data?.kind ?? LIST_FILES[path];
  const moderation = kind !== 'usercache';
  const writable = can.configsWrite && (!moderation || can.moderate);
  const running = !!data?.running;
  // a running game can't change an entry in place: only add and remove there
  const fieldsLocked = !writable || running;
  const dirty = loadedSha.current !== null && JSON.stringify(entries) !== loadedEntries.current;
  const dirtyRef = useRef(false);
  dirtyRef.current = dirty;

  useEffect(() => {
    if (!data) return;
    if (loadedSha.current !== null && dirtyRef.current) {
      if (data.sha256 !== loadedSha.current) setStale(true);
      return;
    }
    loadedSha.current = data.sha256;
    loadedEntries.current = JSON.stringify(data.entries);
    setEntries(data.entries);
    setStale(false);
  }, [data]);

  const reloadFromServer = () => {
    if (!data) return;
    loadedSha.current = data.sha256;
    loadedEntries.current = JSON.stringify(data.entries);
    setEntries(data.entries);
    setStale(false);
  };

  const shown = useMemo(() => {
    const q = filter.trim().toLowerCase();
    const list = entries.map((e, i) => ({ e, i }));
    return (q ? list.filter(({ e }) => JSON.stringify(e).toLowerCase().includes(q)) : list).slice(0, 300);
  }, [entries, filter]);

  const save = async () => {
    if (!data || !dirty) return;
    setSaving(true);
    try {
      const r = await configsApi.saveList(server, path, entries, loadedSha.current ?? data.sha256);
      addToast(r.channel === 'game' ? t('lists.appliedLive', {}) : t('lists.savedFile', {}), 'success');
      loadedSha.current = null;
      setStale(false);
      await client.invalidateQueries({ queryKey: key });
      client.invalidateQueries({ queryKey: qk(server, 'players') });
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
    } finally {
      setSaving(false);
    }
  };
  saveRef.current = save;
  useKeyboardShortcut('s', () => void saveRef.current(), { id: 'general.save', enabled: dirty && !saving });

  if (isLoading) return <Spinner.Centered />;
  if (error || !data) return <Alert color='red'>{httpErrorToHuman(error)}</Alert>;

  const set = (i: number, patch: Partial<ServerListEntry>) =>
    setEntries((list) => list.map((e, j) => (j === i ? { ...e, ...patch } : e)));
  const remove = (i: number) => setEntries((list) => list.filter((_, j) => j !== i));
  const bans = kind === 'banned_players' || kind === 'banned_ips';
  const player = (e: ServerListEntry) => (
    <Group gap='xs' wrap='nowrap'>
      {e.uuid && <PlayerHead uuid={e.uuid} name={e.name} size={24} />}
      <div className='min-w-0'>
        <Text size='sm' fw={600}>
          {e.name ?? '?'}
        </Text>
        <Text size='xs' c='dimmed' ff='monospace' className='break-all'>
          {e.uuid}
        </Text>
      </div>
    </Group>
  );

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
      <Group justify='space-between'>
        <Group gap='xs' className='min-w-0'>
          <Text fw={700} ff='monospace' className='break-all'>
            {data.path}
          </Text>
          <Badge variant='light'>{t(`lists.kinds.${kind}` as 'lists.kinds.ops', {})}</Badge>
          <Badge variant='light' color='gray'>
            {entries.length === 1 ? t('lists.oneEntry', {}) : t('lists.count', { count: String(entries.length) })}
          </Badge>
        </Group>
        <Group gap='xs'>
          <Button variant='default' size='xs' leftSection={<FontAwesomeIcon icon={faFileCode} />} onClick={onText}>
            {t('lists.asText', {})}
          </Button>
          <Button
            variant='default'
            size='xs'
            leftSection={<FontAwesomeIcon icon={faRotate} />}
            onClick={() => void refetch()}
          >
            {t('common.refresh', {})}
          </Button>
        </Group>
      </Group>
      <Alert color={running ? 'blue' : 'gray'}>
        {kind === 'usercache'
          ? t('lists.usercacheHelp', {})
          : running
            ? t('lists.runningHelp', {})
            : t('lists.stoppedHelp', {})}
      </Alert>
      {!writable && <Alert color='gray'>{t('lists.readOnly', {})}</Alert>}

      {writable && kind !== 'usercache' && (
        <Card withBorder>
          <AddForm kind={kind} entries={entries} running={running} onAdd={(e) => setEntries((l) => [...l, e])} />
        </Card>
      )}

      {entries.length > 8 && (
        <TextInput
          className='w-72'
          leftSection={<FontAwesomeIcon icon={faMagnifyingGlass} />}
          placeholder={t('lists.filter', {})}
          value={filter}
          onChange={(e) => setFilter(e.currentTarget.value)}
        />
      )}

      {entries.length === 0 ? (
        <Card withBorder>
          <Group gap='sm' c='dimmed'>
            <FontAwesomeIcon icon={faUsers} />
            <Text size='sm'>{t('lists.empty', {})}</Text>
          </Group>
        </Card>
      ) : (
        <Card withBorder padding={0} className='mcm-list-table'>
          <Table verticalSpacing='sm' horizontalSpacing='md' highlightOnHover>
            <Table.Thead>
              <Table.Tr>
                <Table.Th>{kind === 'banned_ips' ? t('lists.ip', {}) : t('lists.player', {})}</Table.Th>
                {kind === 'ops' && <Table.Th>{t('lists.level', {})}</Table.Th>}
                {kind === 'ops' && <Table.Th>{t('lists.bypass', {})}</Table.Th>}
                {bans && <Table.Th>{t('lists.reason', {})}</Table.Th>}
                {bans && <Table.Th>{t('lists.expires', {})}</Table.Th>}
                {bans && <Table.Th>{t('lists.created', {})}</Table.Th>}
                {kind === 'usercache' && <Table.Th>{t('lists.cacheExpires', {})}</Table.Th>}
                <Table.Th w={48} />
              </Table.Tr>
            </Table.Thead>
            <Table.Tbody>
              {shown.map(({ e, i }) => {
                const isNew = !data.entries.some((d) => keyOf(kind, d) === keyOf(kind, e));
                return (
                  <Table.Tr key={keyOf(kind, e) || i} className={isNew ? 'mcm-list-new' : undefined}>
                    <Table.Td>
                      {kind === 'banned_ips' ? (
                        <Text size='sm' fw={600} ff='monospace'>
                          {e.ip}
                        </Text>
                      ) : (
                        player(e)
                      )}
                    </Table.Td>
                    {kind === 'ops' && (
                      <Table.Td>
                        <Select
                          size='xs'
                          className='w-36'
                          value={String(e.level ?? 4)}
                          disabled={!writable || running}
                          onChange={(v) => v && set(i, { level: Number(v) })}
                          data={['0', '1', '2', '3', '4'].map((l) => ({
                            value: l,
                            label: t(`lists.levels.${l}` as 'lists.levels.4', {}),
                          }))}
                        />
                      </Table.Td>
                    )}
                    {kind === 'ops' && (
                      <Table.Td>
                        <Switch
                          checked={!!e.bypassesPlayerLimit}
                          disabled={!writable || running}
                          onChange={(ev) => set(i, { bypassesPlayerLimit: ev.currentTarget.checked })}
                        />
                      </Table.Td>
                    )}
                    {bans && (
                      <Table.Td miw={180}>
                        {fieldsLocked && !isNew ? (
                          <Text size='sm'>{e.reason}</Text>
                        ) : (
                          <TextInput
                            size='xs'
                            value={e.reason ?? ''}
                            onChange={(ev) => set(i, { reason: ev.currentTarget.value })}
                          />
                        )}
                      </Table.Td>
                    )}
                    {bans && (
                      <Table.Td miw={150}>
                        {fieldsLocked && !isNew ? (
                          <Text size='sm'>
                            {e.expires === 'forever' ? t('lists.durations.forever', {}) : e.expires}
                          </Text>
                        ) : (
                          <TextInput
                            size='xs'
                            value={e.expires ?? 'forever'}
                            onChange={(ev) => set(i, { expires: ev.currentTarget.value })}
                          />
                        )}
                      </Table.Td>
                    )}
                    {bans && (
                      <Table.Td>
                        <Text size='xs' c='dimmed'>
                          {e.created}
                        </Text>
                        <Text size='xs' c='dimmed'>
                          {e.source}
                        </Text>
                      </Table.Td>
                    )}
                    {kind === 'usercache' && (
                      <Table.Td>
                        <Text size='sm' c='dimmed'>
                          {e.expiresOn}
                        </Text>
                      </Table.Td>
                    )}
                    <Table.Td>
                      {writable && !(kind === 'usercache' && running) && (
                        <Tooltip label={t('lists.remove', {})}>
                          <ActionIcon
                            variant='subtle'
                            color='red'
                            aria-label={t('lists.remove', {})}
                            onClick={() => remove(i)}
                          >
                            <FontAwesomeIcon icon={faTrash} />
                          </ActionIcon>
                        </Tooltip>
                      )}
                    </Table.Td>
                  </Table.Tr>
                );
              })}
            </Table.Tbody>
          </Table>
        </Card>
      )}
      {shown.length < (filter ? shown.length : entries.length) && (
        <Text size='xs' c='dimmed'>
          {t('lists.more', { count: String(entries.length - shown.length) })}
        </Text>
      )}

      {writable && (
        <div className={`mcm-save-bar ${dirty ? 'mcm-save-bar-visible' : ''}`}>
          <Group gap='xs'>
            <Button
              leftSection={<FontAwesomeIcon icon={faFloppyDisk} />}
              disabled={!dirty}
              loading={saving}
              onClick={() => void save()}
            >
              {t('common.save', {})}
            </Button>
            <Button variant='default' disabled={!dirty || saving} onClick={reloadFromServer}>
              {t('common.reset', {})}
            </Button>
          </Group>
        </div>
      )}
    </Stack>
  );
}
