import {
  faArrowDown,
  faArrowLeft,
  faArrowUp,
  faChevronDown,
  faChevronRight,
  faCodeCompare,
  faFile,
  faFileCode,
  faFloppyDisk,
  faFolder,
  faPlus,
  faRotate,
  faRotateLeft,
  faSitemap,
  faSliders,
  faTable,
  faXmark,
} from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text } from '@mantine/core';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useMemo, useRef, useState } from 'react';
import { useSearchParams } from 'react-router';
import { httpErrorToHuman } from '@/api/axios.ts';
import sendPowerAction from '@/api/server/sendPowerAction.ts';
import ActionIcon from '@/elements/buttons/ActionIcon.tsx';
import Button from '@/elements/buttons/Button.tsx';
import ServerContentContainer from '@/elements/containers/ServerContentContainer.tsx';
import Badge from '@/elements/data-display/Badge.tsx';
import Card from '@/elements/data-display/Card.tsx';
import MonacoEditor, { MonacoDiffEditor } from '@/elements/editors/MonacoEditor.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import EmptyState from '@/elements/feedback/EmptyState.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import Select from '@/elements/input/Select.tsx';
import Switch from '@/elements/input/Switch.tsx';
import TextInput from '@/elements/input/TextInput.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import Tabs from '@/elements/layout/Tabs.tsx';
import Tooltip from '@/elements/overlays/Tooltip.tsx';
import { useKeyboardShortcut } from '@/plugins/quick-actions/useKeyboardShortcuts.ts';
import { useServerCan } from '@/plugins/usePermissions.ts';
import { usePageBreakpoint } from '@/plugins/viewport/usePageBreakpoint.ts';
import { useToast } from '@/providers/ToastProvider.tsx';
import NbtTree from '../components/NbtTree.tsx';
import NumberInput from '../components/NumberField.tsx';
import ServerListEditor, { LIST_FILES } from '../components/ServerListEditor.tsx';
import { configsApi, qk } from '../lib/api.ts';
import { useCan, useServerUuid } from '../lib/hooks.ts';
import type { ConfigDirEntry, ConfigEntry, ConfigFormat, ConfigValue, NbtNode } from '../lib/types.ts';
import { unsavedChanges, useExtTranslations } from '../translations.ts';

const LANGUAGE: Record<ConfigFormat, string> = {
  yaml: 'yaml',
  json: 'json',
  toml: 'ini',
  properties: 'ini',
  text: 'plaintext',
  nbt: 'plaintext',
};

const keyOf = (path: string[]) => path.join('\u0000');
const same = (a: ConfigValue | null, b: ConfigValue | null) => JSON.stringify(a) === JSON.stringify(b);

// ---------------------------------------------------------------- browser

function DirNode({
  entry,
  depth,
  selected,
  onSelect,
  filter,
}: {
  entry: ConfigDirEntry;
  depth: number;
  selected: string;
  onSelect: (e: ConfigDirEntry) => void;
  filter: string;
}) {
  const server = useServerUuid();
  const [open, setOpen] = useState(false);
  const { data, isLoading } = useQuery({
    queryKey: qk(server, 'configs-dir', entry.path),
    queryFn: () => configsApi.dir(server, entry.path),
    enabled: open && entry.directory,
  });
  if (!entry.directory) {
    if (filter && !entry.path.toLowerCase().includes(filter)) return null;
    return (
      <button
        type='button'
        className={`mcm-config-file ${selected === entry.path ? 'mcm-config-file-active' : ''}`}
        style={{ paddingLeft: 8 + depth * 14 }}
        onClick={() => onSelect(entry)}
      >
        <FontAwesomeIcon
          icon={entry.format === 'nbt' ? faSitemap : entry.known ? faSliders : faFile}
          className='opacity-60'
        />
        <span className={entry.known ? 'font-semibold' : ''}>{entry.name}</span>
      </button>
    );
  }
  return (
    <>
      <button
        type='button'
        className='mcm-config-file'
        style={{ paddingLeft: 8 + depth * 14 }}
        onClick={() => setOpen(!open)}
        aria-expanded={open}
      >
        <FontAwesomeIcon icon={open ? faChevronDown : faChevronRight} size='xs' />
        <FontAwesomeIcon icon={faFolder} className='opacity-60' />
        <span>{entry.name}</span>
      </button>
      {open && isLoading && <Spinner size={16} />}
      {open &&
        data?.map((e) => (
          <DirNode key={e.path} entry={e} depth={depth + 1} selected={selected} onSelect={onSelect} filter={filter} />
        ))}
    </>
  );
}

function Browser({ selected, onSelect }: { selected: string; onSelect: (e: ConfigDirEntry) => void }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const [filter, setFilter] = useState('');
  const { data, isLoading, error } = useQuery({
    queryKey: qk(server, 'configs-dir', ''),
    queryFn: () => configsApi.dir(server, ''),
  });
  return (
    <Card withBorder padding='xs' className='mcm-config-browser'>
      <TextInput
        size='xs'
        placeholder={t('configs.filter', {})}
        value={filter}
        onChange={(e) => setFilter(e.currentTarget.value.toLowerCase())}
        mb='xs'
      />
      {isLoading && <Spinner.Centered />}
      {error && <Alert color='red'>{httpErrorToHuman(error)}</Alert>}
      {data?.map((e) => (
        <DirNode key={e.path} entry={e} depth={0} selected={selected} onSelect={onSelect} filter={filter} />
      ))}
    </Card>
  );
}

// ---------------------------------------------------------------- settings

type Scalar = string | number | boolean | null;

/** One width for every value field (numbers, choices, text), so the column lines up. */
const VALUE_WIDTH = 'w-64';

function ScalarInput({
  kind,
  value,
  onChange,
  className,
  entry,
}: {
  kind: string;
  value: Scalar;
  onChange: (v: Scalar) => void;
  className?: string;
  entry?: ConfigEntry;
}) {
  switch (kind) {
    case 'bool':
      return <Switch checked={value === true} onChange={(e) => onChange(e.currentTarget.checked)} />;
    case 'int':
    case 'float':
      return (
        <NumberInput
          size='xs'
          className={className ?? VALUE_WIDTH}
          min={entry?.min ?? undefined}
          max={entry?.max ?? undefined}
          decimalScale={kind === 'int' ? 0 : 6}
          value={typeof value === 'number' ? value : value === null || value === '' ? '' : Number(value)}
          onChange={(v) => onChange(v === '' ? '' : Number(v))}
        />
      );
    default:
      return (
        <TextInput
          size='xs'
          className={className ?? VALUE_WIDTH}
          value={value === null ? '' : String(value)}
          onChange={(e) => onChange(e.currentTarget.value)}
        />
      );
  }
}

function ValueInput({
  entry,
  value,
  onChange,
}: {
  entry: ConfigEntry;
  value: ConfigValue;
  onChange: (v: ConfigValue) => void;
}) {
  if (entry.choices?.length) {
    const asNumber = entry.kind === 'int' || entry.kind === 'float';
    // files differ in case (Velocity writes NONE, docs may say none)
    const current =
      value === null
        ? null
        : (entry.choices.find((c) => c.toLowerCase() === String(value).toLowerCase()) ?? String(value));
    return (
      <Select
        size='xs'
        className={VALUE_WIDTH}
        value={current}
        onChange={(v) => v !== null && onChange(asNumber ? Number(v) : v)}
        data={entry.choices}
      />
    );
  }
  return <ScalarInput kind={entry.kind} value={value as Scalar} onChange={onChange} entry={entry} />;
}

/** A list of single values: one row per item, to change, move, remove and add. */
function ListInput({
  kind,
  value,
  onChange,
}: {
  kind: string;
  value: ConfigValue[];
  onChange: (v: ConfigValue[]) => void;
}) {
  const { t } = useExtTranslations();
  const set = (i: number, v: ConfigValue) => onChange(value.map((x, j) => (j === i ? v : x)));
  const move = (i: number, to: number) => {
    const next = [...value];
    const [item] = next.splice(i, 1);
    next.splice(to, 0, item);
    onChange(next);
  };
  return (
    <div className='mcm-config-list'>
      {value.map((item, i) => (
        <div key={i} className='mcm-config-list-item'>
          <Text size='xs' c='dimmed' className='mcm-config-list-index'>
            {i + 1}
          </Text>
          <div className='min-w-0 flex-1'>
            <ScalarInput kind={kind} value={item as Scalar} onChange={(v) => set(i, v)} className='w-full' />
          </div>
          <ActionIcon
            variant='subtle'
            size='sm'
            disabled={i === 0}
            aria-label={t('configs.list.up', {})}
            onClick={() => move(i, i - 1)}
          >
            <FontAwesomeIcon icon={faArrowUp} />
          </ActionIcon>
          <ActionIcon
            variant='subtle'
            size='sm'
            disabled={i === value.length - 1}
            aria-label={t('configs.list.down', {})}
            onClick={() => move(i, i + 1)}
          >
            <FontAwesomeIcon icon={faArrowDown} />
          </ActionIcon>
          <ActionIcon
            variant='subtle'
            size='sm'
            color='red'
            aria-label={t('configs.list.remove', {})}
            onClick={() => onChange(value.filter((_, j) => j !== i))}
          >
            <FontAwesomeIcon icon={faXmark} />
          </ActionIcon>
        </div>
      ))}
      {value.length === 0 && (
        <Text size='sm' c='dimmed'>
          {t('configs.list.empty', {})}
        </Text>
      )}
      <Button
        size='xs'
        variant='light'
        className='w-fit!'
        leftSection={<FontAwesomeIcon icon={faPlus} />}
        onClick={() => onChange([...value, kind === 'bool' ? false : kind === 'int' || kind === 'float' ? 0 : ''])}
      >
        {t('configs.list.add', {})}
      </Button>
    </div>
  );
}

const show = (v: ConfigValue | null): string =>
  v === null
    ? '—'
    : Array.isArray(v) && v.every((x) => x === null || typeof x !== 'object')
      ? v.length
        ? v.map((x) => show(x)).join(', ')
        : '[]'
      : typeof v === 'object'
        ? JSON.stringify(v)
        : v === ''
          ? '""'
          : String(v);

/** Settings below one key: their own rows and deeper sections. */
interface SettingsNode {
  /** The keys this node stands for (several when sections with one child are merged). */
  label: string[];
  path: string[];
  entries: ConfigEntry[];
  children: Map<string, SettingsNode>;
}

function buildTree(entries: ConfigEntry[]) {
  const root: SettingsNode = { label: [], path: [], entries: [], children: new Map() };
  for (const e of entries) {
    let node = root;
    for (const k of e.path.slice(0, -1)) {
      let child = node.children.get(k);
      if (!child) {
        child = { label: [k], path: [...node.path, k], entries: [], children: new Map() };
        node.children.set(k, child);
      }
      node = child;
    }
    node.entries.push(e);
  }
  // `a` holding only `b` holding settings reads as `a.b`
  const merge = (n: SettingsNode, top: boolean): SettingsNode => {
    let node = n;
    while (!top && node.entries.length === 0 && node.children.size === 1) {
      const only = [...node.children.values()][0];
      node = { ...only, label: [...node.label, ...only.label] };
    }
    return { ...node, children: new Map([...node.children].map(([k, c]) => [k, merge(c, false)])) };
  };
  return { ...root, children: new Map([...root.children].map(([k, c]) => [k, merge(c, true)])) };
}

function countEntries(n: SettingsNode): number {
  return n.entries.length + [...n.children.values()].reduce((s, c) => s + countEntries(c), 0);
}

interface RowProps {
  values: Record<string, ConfigValue>;
  setValue: (path: string[], v: ConfigValue) => void;
  readOnly: boolean;
}

function SettingRow({ entry: e, values, setValue, readOnly }: RowProps & { entry: ConfigEntry }) {
  const { t } = useExtTranslations();
  const k = keyOf(e.path);
  const v = values[k] ?? e.value;
  const modified = e.default !== null && !e.missing && !same(v, e.default);
  const isList = e.kind === 'list' && !!e.item_kind && Array.isArray(v);
  const editable = e.editable && !readOnly;
  const control =
    editable && isList ? null : editable ? (
      <ValueInput entry={e} value={v} onChange={(nv) => setValue(e.path, nv)} />
    ) : (
      <Text size='xs' ff='monospace' c='dimmed' className='mcm-config-readonly'>
        {e.missing ? show(e.default) : show(e.value)}
      </Text>
    );
  return (
    <div
      className={`mcm-rule ${isList && editable ? 'mcm-rule-list' : ''} ${values[k] !== undefined && !same(values[k], e.value) ? 'mcm-rule-dirty' : ''}`}
    >
      <div className='min-w-0'>
        <Group gap={6} wrap='nowrap'>
          <Text size='sm' fw={600} ff='monospace' className='break-all' title={e.path.join('.')}>
            {e.path[e.path.length - 1]}
          </Text>
          {isList && (
            <Badge size='xs' variant='light' color='gray'>
              {t('configs.list.count', { count: String((v as ConfigValue[]).length) })}
            </Badge>
          )}
          {modified && (
            <Tooltip label={t('configs.modified', { default: show(e.default) })}>
              <span className='mcm-rule-modified' />
            </Tooltip>
          )}
          {e.missing && (
            <Badge size='xs' variant='light' color='gray'>
              {t('configs.notSet', {})}
            </Badge>
          )}
          {modified && editable && (
            <Tooltip label={t('configs.reset', { value: show(e.default) })}>
              <ActionIcon
                variant='subtle'
                size='sm'
                className='ml-auto'
                aria-label={t('configs.reset', { value: show(e.default) })}
                onClick={() => setValue(e.path, e.default)}
              >
                <FontAwesomeIcon icon={faRotateLeft} />
              </ActionIcon>
            </Tooltip>
          )}
        </Group>
        {e.description && (
          <Text size='xs' c='dimmed'>
            {e.description}
          </Text>
        )}
        {e.default !== null && !e.missing && (
          <Text size='xs' c='dimmed'>
            {t('configs.default', { value: show(e.default) })}
          </Text>
        )}
      </div>
      {isList && editable ? (
        <ListInput kind={e.item_kind!} value={v as ConfigValue[]} onChange={(nv) => setValue(e.path, nv)} />
      ) : (
        <div className='mcm-rule-control'>{control}</div>
      )}
    </div>
  );
}

function SettingsSection({
  node,
  depth,
  forceOpen,
  ...rows
}: RowProps & { node: SettingsNode; depth: number; forceOpen: boolean }) {
  const [open, setOpen] = useState(true);
  const shown = open || forceOpen;
  return (
    <div className='mcm-config-section'>
      <button
        type='button'
        className='mcm-config-section-head'
        onClick={() => setOpen(!open)}
        aria-expanded={shown}
        style={{ paddingLeft: 14 + (depth - 1) * 2 }}
      >
        <FontAwesomeIcon icon={shown ? faChevronDown : faChevronRight} size='xs' className='opacity-60' />
        <Text size='sm' fw={600} ff='monospace' className='break-all'>
          {node.label.join('.')}
        </Text>
        <Text size='xs' c='dimmed'>
          {countEntries(node)}
        </Text>
      </button>
      {shown && (
        <div className='mcm-config-section-body'>
          <SettingsNodeBody node={node} depth={depth} forceOpen={forceOpen} {...rows} />
        </div>
      )}
    </div>
  );
}

function SettingsNodeBody({
  node,
  depth,
  forceOpen,
  ...rows
}: RowProps & { node: SettingsNode; depth: number; forceOpen: boolean }) {
  return (
    <>
      {node.entries.map((e) => (
        <SettingRow key={keyOf(e.path)} entry={e} {...rows} />
      ))}
      {[...node.children.values()].map((c) => (
        <SettingsSection key={keyOf(c.path)} node={c} depth={depth + 1} forceOpen={forceOpen} {...rows} />
      ))}
    </>
  );
}

function SettingsView({
  entries,
  values,
  setValue,
  readOnly,
}: {
  entries: ConfigEntry[];
  values: Record<string, ConfigValue>;
  setValue: (path: string[], v: ConfigValue) => void;
  readOnly: boolean;
}) {
  const { t } = useExtTranslations();
  const [search, setSearch] = useState('');
  const [changedOnly, setChangedOnly] = useState(false);
  const hasDefaults = entries.some((e) => e.default !== null);
  const rows = useMemo(() => {
    const q = search.trim().toLowerCase();
    return entries.filter((e) => {
      const v = values[keyOf(e.path)] ?? e.value;
      if (changedOnly && (e.default === null || e.missing || same(v, e.default))) return false;
      if (!q) return true;
      return e.path.join('.').toLowerCase().includes(q) || (e.description ?? '').toLowerCase().includes(q);
    });
  }, [entries, values, search, changedOnly]);
  const tree = useMemo(() => buildTree(rows), [rows]);
  const filtering = !!search.trim() || changedOnly;
  const rowProps = { values, setValue, readOnly };
  return (
    <Stack>
      <Group gap='sm'>
        <TextInput
          className='w-72'
          placeholder={t('configs.search', {})}
          value={search}
          onChange={(e) => setSearch(e.currentTarget.value)}
        />
        {hasDefaults && (
          <Switch
            label={t('configs.changedOnly', {})}
            checked={changedOnly}
            onChange={(e) => setChangedOnly(e.currentTarget.checked)}
          />
        )}
      </Group>
      {/* settings at the top level in one card, then one card per section */}
      {tree.entries.length > 0 && (
        <Card withBorder padding={0}>
          {tree.entries.map((e) => (
            <SettingRow key={keyOf(e.path)} entry={e} {...rowProps} />
          ))}
        </Card>
      )}
      {[...tree.children.values()].map((section) => (
        <Card key={keyOf(section.path)} withBorder padding={0}>
          <div className='mcm-rule-category'>{section.label.join('.')}</div>
          <SettingsNodeBody node={section} depth={1} forceOpen={filtering} {...rowProps} />
        </Card>
      ))}
      {rows.length === 0 && (
        <Text size='sm' c='dimmed'>
          {t('configs.noMatch', {})}
        </Text>
      )}
    </Stack>
  );
}

// ---------------------------------------------------------------- file editors

function RestartNotice({ show: visible }: { show: boolean }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const { addToast } = useToast();
  const canRestart = useServerCan('control.restart');
  if (!visible) return null;
  return (
    <Alert color='yellow' title={t('quick.restartTitle', {})}>
      <Group gap='sm'>
        <Text size='sm'>{t('configs.restart', {})}</Text>
        {canRestart && (
          <Button
            size='xs'
            color='yellow'
            leftSection={<FontAwesomeIcon icon={faRotate} />}
            onClick={() => {
              sendPowerAction(server, 'restart').catch((e) => addToast(httpErrorToHuman(e), 'error'));
            }}
          >
            {t('quick.restartNow', {})}
          </Button>
        )}
      </Group>
    </Alert>
  );
}

function ConfigEditor({ path, onTable }: { path: string; onTable?: () => void }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const client = useQueryClient();
  const { addToast } = useToast();
  const can = useCan();
  const key = qk(server, 'config', path);
  const { data, isLoading, error, refetch } = useQuery({ queryKey: key, queryFn: () => configsApi.file(server, path) });
  const [values, setValues] = useState<Record<string, ConfigValue>>({});
  const [text, setText] = useState('');
  const [tab, setTab] = useState<string>('settings');
  const [saving, setSaving] = useState(false);
  const [saved, setSaved] = useState(false);
  const [stale, setStale] = useState(false);
  const loadedSha = useRef<string | null>(null);
  const loadedText = useRef('');
  const saveRef = useRef<() => Promise<void>>(async () => undefined);

  const changes = data
    ? data.entries
        .filter((e) => values[keyOf(e.path)] !== undefined && !same(values[keyOf(e.path)], e.value))
        .map((e) => ({ path: e.path, value: values[keyOf(e.path)] }))
    : [];
  const textDirty = loadedSha.current !== null && text !== loadedText.current;
  const dirty = tab === 'text' ? textDirty : changes.length > 0;
  const dirtyRef = useRef(false);
  dirtyRef.current = dirty;

  useEffect(() => {
    if (!data) return;
    if (loadedSha.current !== null && dirtyRef.current) {
      if (data.sha256 !== loadedSha.current) setStale(true);
      return;
    }
    loadedSha.current = data.sha256;
    loadedText.current = data.text;
    setValues({});
    setText(data.text);
    setStale(false);
    const typed = data.entries.length > 0 && !data.parse_error;
    setTab((current) => (current === 'settings' && !typed ? 'text' : current));
  }, [data]);
  const readOnly = !can.configsWrite;

  const reloadFromServer = () => {
    if (!data) return;
    loadedSha.current = data.sha256;
    loadedText.current = data.text;
    setValues({});
    setText(data.text);
    setStale(false);
  };

  const save = async () => {
    if (!data || readOnly) return;
    setSaving(true);
    try {
      const baseSha = loadedSha.current ?? data.sha256;
      if (tab === 'text') await configsApi.saveText(server, path, text, baseSha);
      else await configsApi.saveChanges(server, path, changes, baseSha);
      addToast(t('configs.saved', {}), 'success');
      setSaved(data.running);
      loadedSha.current = null;
      setStale(false);
      await client.invalidateQueries({ queryKey: key });
      if (path === 'server.properties' || path === 'pumpkin.toml') client.invalidateQueries({ queryKey: qk(server, 'quick-settings') });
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

  const typed = data.entries.length > 0 && !data.parse_error;
  return (
    <Stack>
      <Group justify='space-between'>
        <Group gap='xs' className='min-w-0'>
          <Text fw={700} ff='monospace' className='break-all'>
            {data.path}
          </Text>
          <Badge variant='light'>{data.format}</Badge>
          {data.defaults_text && (
            <Tooltip label={t('configs.defaultsHelp', {})}>
              <Badge variant='light' color='teal'>
                {t('configs.defaultsKnown', {})}
              </Badge>
            </Tooltip>
          )}
        </Group>
        <Group gap='xs'>
          {onTable && (
            <Button variant='default' size='xs' leftSection={<FontAwesomeIcon icon={faTable} />} onClick={onTable}>
              {t('lists.asTable', {})}
            </Button>
          )}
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
      <RestartNotice show={saved} />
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
      {data.parse_error && <Alert color='red'>{t('configs.parseError', { error: data.parse_error })}</Alert>}
      {readOnly && <Alert color='gray'>{t('configs.readOnly', {})}</Alert>}
      <Tabs value={tab} onChange={(v) => v && setTab(v)} keepMounted={false}>
        <Tabs.List>
          {typed && (
            <Tabs.Tab value='settings' leftSection={<FontAwesomeIcon icon={faSliders} />}>
              {t('configs.tabs.settings', {})}
            </Tabs.Tab>
          )}
          <Tabs.Tab value='text' leftSection={<FontAwesomeIcon icon={faFileCode} />}>
            {t('configs.tabs.text', {})}
          </Tabs.Tab>
          {data.defaults_text !== null && (
            <Tabs.Tab value='diff' leftSection={<FontAwesomeIcon icon={faCodeCompare} />}>
              {t('configs.tabs.diff', {})}
            </Tabs.Tab>
          )}
        </Tabs.List>
        <Tabs.Panel value='settings' pt='md'>
          {typed && (
            <SettingsView
              entries={data.entries}
              values={values}
              readOnly={readOnly}
              setValue={(p, v) => setValues((vals) => ({ ...vals, [keyOf(p)]: v }))}
            />
          )}
        </Tabs.Panel>
        <Tabs.Panel value='text' pt='md'>
          <div className='mcm-config-editor'>
            <MonacoEditor
              height='100%'
              width='100%'
              language={LANGUAGE[data.format]}
              value={text}
              onChange={(v) => setText(v ?? '')}
              options={{
                readOnly,
                minimap: { enabled: false },
                scrollBeyondLastLine: false,
                stickyScroll: { enabled: false },
              }}
            />
          </div>
        </Tabs.Panel>
        <Tabs.Panel value='diff' pt='md'>
          {data.defaults_text !== null && (
            <Stack gap='xs'>
              <Text size='xs' c='dimmed'>
                {t('configs.diffHelp', {})}
              </Text>
              <div className='mcm-config-editor'>
                <MonacoDiffEditor
                  height='100%'
                  width='100%'
                  language={LANGUAGE[data.format]}
                  original={data.diff_default ?? data.defaults_text}
                  modified={data.diff_current ?? data.text}
                  options={{
                    readOnly: true,
                    minimap: { enabled: false },
                    scrollBeyondLastLine: false,
                    renderSideBySide: true,
                  }}
                />
              </div>
            </Stack>
          )}
        </Tabs.Panel>
      </Tabs>
      {tab !== 'diff' && !readOnly && (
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
            <Button
              variant='default'
              disabled={!dirty || saving}
              onClick={reloadFromServer}
            >
              {t('common.reset', {})}
            </Button>
            {tab !== 'text' && (
              <Text size='xs' c='dimmed'>
                {unsavedChanges(t, changes.length)}
              </Text>
            )}
          </Group>
        </div>
      )}
    </Stack>
  );
}

function NbtEditor({ path }: { path: string }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const client = useQueryClient();
  const { addToast } = useToast();
  const can = useCan();
  const key = qk(server, 'nbt', path);
  const { data, isLoading, error, refetch } = useQuery({ queryKey: key, queryFn: () => configsApi.nbt(server, path) });
  const [root, setRoot] = useState<NbtNode | null>(null);
  const [saving, setSaving] = useState(false);
  const [stale, setStale] = useState(false);
  const loadedSha = useRef<string | null>(null);
  const loadedRoot = useRef<string>('');
  const dirtyNow = root !== null && loadedSha.current !== null && JSON.stringify(root) !== loadedRoot.current;
  const dirtyRef = useRef(false);
  dirtyRef.current = dirtyNow;
  useEffect(() => {
    if (!data) return;
    if (loadedSha.current !== null && dirtyRef.current) {
      if (data.sha256 !== loadedSha.current) setStale(true);
      return;
    }
    loadedSha.current = data.sha256;
    loadedRoot.current = JSON.stringify(data.root);
    setRoot(data.root);
    setStale(false);
  }, [data]);
  if (isLoading || !root) return error ? <Alert color='red'>{httpErrorToHuman(error)}</Alert> : <Spinner.Centered />;
  if (error || !data) return <Alert color='red'>{httpErrorToHuman(error)}</Alert>;
  const blocked = data.needs_stop && data.running;
  const readOnly = !can.configsWrite || blocked;
  const dirty = dirtyNow;
  const reloadFromServer = () => {
    loadedSha.current = data.sha256;
    loadedRoot.current = JSON.stringify(data.root);
    setRoot(data.root);
    setStale(false);
  };
  return (
    <Stack>
      <Group justify='space-between'>
        <Group gap='xs' className='min-w-0'>
          <Text fw={700} ff='monospace' className='break-all'>
            {data.path}
          </Text>
          <Badge variant='light'>NBT</Badge>
        </Group>
        <Button
          variant='default'
          size='xs'
          leftSection={<FontAwesomeIcon icon={faRotate} />}
          onClick={() => void refetch()}
        >
          {t('common.refresh', {})}
        </Button>
      </Group>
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
      {blocked && <Alert color='yellow'>{t('configs.nbt.stopFirst', {})}</Alert>}
      {!blocked && data.running && <Alert color='blue'>{t('configs.nbt.runningHint', {})}</Alert>}
      <Card withBorder padding='xs'>
        <NbtTree key={loadedSha.current ?? data.sha256} root={root} onChange={setRoot} readOnly={readOnly} />
      </Card>
      {!readOnly && (
        <div className={`mcm-save-bar ${dirty ? 'mcm-save-bar-visible' : ''}`}>
          <Group gap='xs'>
            <Button
              leftSection={<FontAwesomeIcon icon={faFloppyDisk} />}
              disabled={!dirty}
              loading={saving}
              onClick={async () => {
                setSaving(true);
                try {
                  await configsApi.saveNbt(server, path, root, loadedSha.current ?? data.sha256);
                  addToast(t('configs.saved', {}), 'success');
                  loadedSha.current = null;
                  setStale(false);
                  await client.invalidateQueries({ queryKey: key });
                } catch (e) {
                  addToast(httpErrorToHuman(e), 'error');
                } finally {
                  setSaving(false);
                }
              }}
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

/** Server, plugin and mod configs (typed, as text, against the defaults) and NBT files. */
export default function ConfigsPage() {
  const { t } = useExtTranslations();
  const [params, setParams] = useSearchParams();
  const wide = usePageBreakpoint('lg');
  const selected = params.get('file') ?? '';
  const format = selected ? (selected.match(/\.(dat|nbt|dat_old)$/i) ? 'nbt' : 'text') : null;
  const select = (e: ConfigDirEntry) =>
    setParams(
      (p) => {
        p.set('file', e.path);
        return p;
      },
      { replace: true },
    );
  // the player lists open as tables, with the text one click away
  const [asText, setAsText] = useState(false);
  useEffect(() => setAsText(false), [selected]);
  const editor = !selected ? null : format === 'nbt' ? (
    <NbtEditor key={selected} path={selected} />
  ) : LIST_FILES[selected] && !asText ? (
    <ServerListEditor key={selected} path={selected} onText={() => setAsText(true)} />
  ) : (
    <ConfigEditor key={selected} path={selected} onTable={LIST_FILES[selected] ? () => setAsText(false) : undefined} />
  );
  return (
    <ServerContentContainer title={t('configs.title', {})} subtitle={t('configs.subtitle', {})}>
      {wide ? (
        <div className='mcm-worlds-layout'>
          <Browser selected={selected} onSelect={select} />
          <div className='min-w-0'>
            {editor ?? (
              <EmptyState
                icon={faFileCode}
                title={t('configs.pickTitle', {})}
                description={t('configs.pickHelp', {})}
              />
            )}
          </div>
        </div>
      ) : selected ? (
        // phones: the file on its own page, with the way back to the list
        <Stack gap='sm'>
          <Button
            className='w-fit!'
            variant='default'
            size='xs'
            leftSection={<FontAwesomeIcon icon={faArrowLeft} />}
            onClick={() =>
              setParams(
                (p) => {
                  p.delete('file');
                  return p;
                },
                { replace: true },
              )
            }
          >
            {t('configs.files', {})}
          </Button>
          {editor}
        </Stack>
      ) : (
        <Stack gap='sm'>
          <Text size='sm' c='dimmed'>
            {t('configs.pickHelp', {})}
          </Text>
          <Browser selected={selected} onSelect={select} />
        </Stack>
      )}
    </ServerContentContainer>
  );
}
