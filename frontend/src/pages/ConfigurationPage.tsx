import { faBroom, faFloppyDisk, faPlus, faTrash } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Radio, Text } from '@mantine/core';
import { useQueryClient } from '@tanstack/react-query';
import { useEffect, useRef, useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import Button from '@/elements/buttons/Button.tsx';
import TitleCard from '@/elements/data-display/TitleCard.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import MultiSelect from '@/elements/input/MultiSelect.tsx';
import Select from '@/elements/input/Select.tsx';
import Switch from '@/elements/input/Switch.tsx';
import TextInput from '@/elements/input/TextInput.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import ConfirmationModal from '@/elements/modals/ConfirmationModal.tsx';
import { useKeyboardShortcut } from '@/plugins/quick-actions/useKeyboardShortcuts.ts';
import { useToast } from '@/providers/ToastProvider.tsx';
import NumberInput from '../components/NumberField.tsx';
import PackList from '../components/PackList.tsx';
import { adminApi, defaultPacks, PACKAGE, packsApi } from '../lib/api.ts';
import {
  type AdminEgg,
  type ExtensionSettings,
  MODULES,
  type ModuleName,
  type TexturePack,
  type TexturePackLimits,
} from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';

function DefaultPacks() {
  const { addToast } = useToast();
  const [data, setData] = useState<{ packs: TexturePack[]; limits: TexturePackLimits } | null>(null);
  const load = () =>
    packsApi
      .listDefaults()
      .then(setData)
      .catch((e) => addToast(httpErrorToHuman(e), 'error'));
  useEffect(() => {
    void load();
  }, []);
  if (!data) return <Spinner.Centered />;
  return <PackList endpoints={defaultPacks} packs={data.packs} canUpload maxMb={data.limits.max_mb} onChanged={load} />;
}

/** Every module with its switch; the map module is the older `maps` setting. */
function ModulesCard({
  settings,
  setSettings,
}: {
  settings: ExtensionSettings;
  setSettings: (s: ExtensionSettings) => void;
}) {
  const { t } = useExtTranslations();
  const on = (m: ModuleName) => (m === 'map' ? settings.maps : !settings.disabled_modules.includes(m));
  const toggle = (m: ModuleName, value: boolean) => {
    if (m === 'map') return setSettings({ ...settings, maps: value });
    const rest = settings.disabled_modules.filter((x) => x !== m);
    setSettings({ ...settings, disabled_modules: value ? rest : [...rest, m] });
  };
  return (
    <TitleCard title={t('config.modules', {})}>
      <Stack>
        <Text size='xs' c='dimmed'>
          {t('config.modulesHelp', {})}
        </Text>
        <div className='grid grid-cols-1 md:grid-cols-2 gap-3'>
          {MODULES.map((m) => (
            <Switch
              key={m}
              label={t(`config.module.${m}` as 'config.module.players', {})}
              description={t(`config.module.${m}Help` as 'config.module.playersHelp', {})}
              checked={on(m)}
              onChange={(e) => toggle(m, e.currentTarget.checked)}
            />
          ))}
        </div>
      </Stack>
    </TitleCard>
  );
}

/** Which servers get the extension: automatic, an allow list or a block list of eggs. */
function ServersCard({
  settings,
  setSettings,
}: {
  settings: ExtensionSettings;
  setSettings: (s: ExtensionSettings) => void;
}) {
  const { t } = useExtTranslations();
  const { addToast } = useToast();
  const [eggs, setEggs] = useState<AdminEgg[] | null>(null);
  useEffect(() => {
    adminApi
      .eggs()
      .then(setEggs)
      .catch((e) => addToast(httpErrorToHuman(e), 'error'));
  }, []);
  const groups = new Map<string, { value: string; label: string }[]>();
  for (const egg of eggs ?? []) {
    const nest = egg.nest ?? '—';
    if (!groups.has(nest)) groups.set(nest, []);
    groups.get(nest)!.push({
      value: egg.uuid,
      label: egg.detected ? `${egg.name} (${t('config.eggDetected', {})})` : egg.name,
    });
  }
  // eggs that were deleted since stay listed by their id until removed
  const known = new Set((eggs ?? []).map((e) => e.uuid));
  const unknown = settings.eggs.filter((u) => !known.has(u)).map((u) => ({ value: u, label: u }));
  const data = [...groups.entries()].map(([group, items]) => ({ group, items }));
  if (unknown.length) data.push({ group: '?', items: unknown });
  const modes = [
    { value: 'auto', label: t('config.eggAuto', {}), help: t('config.eggAutoHelp', {}) },
    { value: 'allow', label: t('config.eggAllow', {}), help: t('config.eggAllowHelp', {}) },
    { value: 'deny', label: t('config.eggDeny', {}), help: t('config.eggDenyHelp', {}) },
  ] as const;
  return (
    <TitleCard title={t('config.servers', {})}>
      <Stack>
        <Text size='xs' c='dimmed'>
          {t('config.serversHelp', {})}
        </Text>
        <Radio.Group
          value={settings.egg_mode}
          onChange={(v) => setSettings({ ...settings, egg_mode: v as ExtensionSettings['egg_mode'] })}
          label={t('config.eggMode', {})}
        >
          <Stack gap='xs' mt='xs'>
            {modes.map((m) => (
              <Radio key={m.value} value={m.value} label={m.label} description={m.help} />
            ))}
          </Stack>
        </Radio.Group>
        {settings.egg_mode !== 'auto' && (
          <MultiSelect
            label={t('config.eggs', {})}
            placeholder={t('config.eggsSearch', {})}
            searchable
            clearable
            data={data}
            value={settings.eggs}
            onChange={(v) => setSettings({ ...settings, eggs: v })}
            disabled={!eggs}
          />
        )}
      </Stack>
    </TitleCard>
  );
}

/** Which software users can install, and the egg a server moves to for a software. */
function VersionsCard({
  settings,
  setSettings,
}: {
  settings: ExtensionSettings;
  setSettings: (s: ExtensionSettings) => void;
}) {
  const { t } = useExtTranslations();
  const { addToast } = useToast();
  const [types, setTypes] = useState<{ group: string; items: { value: string; label: string }[] }[] | null>(null);
  const [eggs, setEggs] = useState<AdminEgg[]>([]);
  useEffect(() => {
    adminApi
      .versionTypes()
      .then((all) =>
        setTypes(
          Object.entries(all).map(([group, list]) => ({
            group,
            items: Object.entries(list).map(([id, tp]) => ({ value: id, label: tp.name })),
          })),
        ),
      )
      .catch((e) => addToast(httpErrorToHuman(e), 'error'));
    adminApi
      .eggs()
      .then(setEggs)
      .catch(() => undefined);
  }, []);
  const rows = settings.version_type_eggs;
  const setRows = (r: typeof rows) => setSettings({ ...settings, version_type_eggs: r });
  return (
    <TitleCard title={t('config.versions', {})}>
      <Stack>
        <Text size='xs' c='dimmed'>
          {t('config.versionsHelp', {})}
        </Text>
        <MultiSelect
          label={t('config.versionsHidden', {})}
          description={t('config.versionsHiddenHelp', {})}
          searchable
          clearable
          data={types ?? []}
          disabled={!types}
          value={settings.version_types_hidden}
          onChange={(v) => setSettings({ ...settings, version_types_hidden: v })}
        />
        <Text fw={600} size='sm'>
          {t('config.versionsEggs', {})}
        </Text>
        <Text size='xs' c='dimmed'>
          {t('config.versionsEggsHelp', {})}
        </Text>
        {rows.map((row, i) => (
          <Group key={`${row.egg}-${i}`} gap='xs' align='flex-end' wrap='nowrap'>
            <Select
              className='w-64'
              label={t('config.versionsEgg', {})}
              searchable
              value={row.egg}
              data={eggs.map((e) => ({ value: e.uuid, label: e.nest ? `${e.nest} / ${e.name}` : e.name }))}
              onChange={(v) => v && setRows(rows.map((r, j) => (j === i ? { ...r, egg: v } : r)))}
            />
            <MultiSelect
              className='flex-1'
              label={t('config.versionsTypes', {})}
              searchable
              data={types ?? []}
              value={row.types}
              onChange={(v) => setRows(rows.map((r, j) => (j === i ? { ...r, types: v } : r)))}
            />
            <Button variant='subtle' color='red' onClick={() => setRows(rows.filter((_, j) => j !== i))}>
              <FontAwesomeIcon icon={faTrash} />
            </Button>
          </Group>
        ))}
        <Button
          className='w-fit!'
          variant='light'
          leftSection={<FontAwesomeIcon icon={faPlus} />}
          disabled={eggs.length === 0}
          onClick={() => {
            const first = eggs[0]?.uuid;
            if (first) setRows([...rows, { egg: first, types: [] }]);
          }}
        >
          {t('config.versionsAddEgg', {})}
        </Button>
      </Stack>
    </TitleCard>
  );
}

export default function ConfigurationPage() {
  const { t } = useExtTranslations();
  const { addToast } = useToast();
  const [settings, setSettings] = useState<ExtensionSettings | null>(null);
  const [cacheSize, setCacheSize] = useState(0);
  const [saving, setSaving] = useState(false);
  const savingRef = useRef(false);
  savingRef.current = saving;
  const queryClient = useQueryClient();
  /** user packs allowed in the saved settings */
  const savedPacks = useRef(false);
  const [confirmPurge, setConfirmPurge] = useState(false);

  useEffect(() => {
    adminApi
      .settings()
      .then((d) => {
        setSettings(d.settings);
        savedPacks.current = d.settings.texture_packs;
        setCacheSize(d.cache_size);
      })
      .catch((e) => addToast(httpErrorToHuman(e), 'error'));
  }, []);

  const save = async (confirmed = false) => {
    if (!settings || savingRef.current) return;
    // switching user packs off deletes them: ask first
    if (!confirmed && savedPacks.current && !settings.texture_packs) {
      setConfirmPurge(true);
      return;
    }
    setSaving(true);
    try {
      const saved = await adminApi.save(settings);
      setSettings(saved);
      savedPacks.current = saved.texture_packs;
      queryClient.invalidateQueries({ queryKey: ['extensions', PACKAGE, 'texture-packs'] });
      addToast(t('config.saved', {}), 'success');
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
    } finally {
      setSaving(false);
    }
  };
  useKeyboardShortcut('s', () => void save(), { id: 'general.save' });

  if (!settings) return <Spinner.Centered />;
  const set = <K extends keyof ExtensionSettings>(k: K, v: ExtensionSettings[K]) =>
    setSettings({ ...settings, [k]: v });

  return (
    <Stack className='mcm-root'>
      <Button
        className='w-fit!'
        leftSection={<FontAwesomeIcon icon={faFloppyDisk} />}
        loading={saving}
        onClick={() => void save()}
      >
        {t('common.save', {})}
      </Button>
      <ConfirmationModal
        opened={confirmPurge}
        onClose={() => setConfirmPurge(false)}
        title={t('config.purgeTitle', {})}
        confirm={t('config.purgeConfirm', {})}
        onConfirmed={async () => {
          setConfirmPurge(false);
          await save(true);
        }}
      >
        <Text size='sm'>{t('config.purgeText', {})}</Text>
      </ConfirmationModal>
      <ModulesCard settings={settings} setSettings={setSettings} />
      <ServersCard settings={settings} setSettings={setSettings} />
      <VersionsCard settings={settings} setSettings={setSettings} />
      <TitleCard title={t('config.lookups', {})}>
        <Stack>
          <Switch
            label={t('config.mcjars', {})}
            description={t('config.mcjarsHelp', {})}
            checked={settings.mcjars_lookups}
            onChange={(e) => set('mcjars_lookups', e.currentTarget.checked)}
          />
          <Switch
            label={t('config.mojang', {})}
            description={t('config.mojangHelp', {})}
            checked={settings.mojang_lookups}
            onChange={(e) => set('mojang_lookups', e.currentTarget.checked)}
          />
          <Switch
            label={t('config.luckperms', {})}
            description={t('config.luckpermsHelp', {})}
            checked={settings.luckperms}
            onChange={(e) => set('luckperms', e.currentTarget.checked)}
          />
        </Stack>
      </TitleCard>
      <TitleCard title={t('config.assets', {})}>
        <Stack>
          <Switch
            label={t('config.gameAssets', {})}
            description={t('config.gameAssetsHelp', {})}
            checked={settings.game_assets}
            onChange={(e) => set('game_assets', e.currentTarget.checked)}
          />
          <Switch
            label={t('config.resourcePacks', {})}
            description={t('config.resourcePacksHelp', {})}
            checked={settings.resource_packs}
            onChange={(e) => set('resource_packs', e.currentTarget.checked)}
          />
          <Switch
            label={t('config.packHosting', {})}
            description={t('config.packHostingHelp', {})}
            checked={settings.pack_hosting}
            onChange={(e) => set('pack_hosting', e.currentTarget.checked)}
          />
          <NumberInput
            label={t('config.maxPack', {})}
            min={1}
            max={2048}
            value={settings.max_resource_pack_mb}
            onChange={(v) => set('max_resource_pack_mb', Number(v) || 1)}
          />
        </Stack>
      </TitleCard>
      <TitleCard title={t('config.texturePacks', {})}>
        <Stack>
          <Switch
            label={t('config.userPacks', {})}
            description={t('config.userPacksHelp', {})}
            checked={settings.texture_packs}
            onChange={(e) => set('texture_packs', e.currentTarget.checked)}
          />
          <Group grow>
            <NumberInput
              label={t('config.maxUserPacks', {})}
              min={0}
              max={50}
              value={settings.max_user_texture_packs}
              onChange={(v) => set('max_user_texture_packs', Number(v) || 0)}
            />
            <NumberInput
              label={t('config.maxTexturePack', {})}
              min={1}
              max={2048}
              value={settings.max_texture_pack_mb}
              onChange={(v) => set('max_texture_pack_mb', Number(v) || 1)}
            />
          </Group>
          <Text fw={600} size='sm'>
            {t('config.defaultPacks', {})}
          </Text>
          <Text size='xs' c='dimmed'>
            {t('config.defaultPacksHelp', {})}
          </Text>
          <DefaultPacks />
        </Stack>
      </TitleCard>
      <TitleCard title={t('config.maps', {})}>
        <Stack>
          <NumberInput
            label={t('config.maxRegion', {})}
            min={1}
            max={512}
            value={settings.max_region_mb}
            onChange={(v) => set('max_region_mb', Number(v) || 1)}
          />
        </Stack>
      </TitleCard>
      <TitleCard title={t('config.advanced', {})}>
        <Stack>
          <NumberInput
            label={t('config.bridgeTimeout', {})}
            min={1}
            max={120}
            value={settings.bridge_timeout_seconds}
            onChange={(v) => set('bridge_timeout_seconds', Number(v) || 10)}
          />
          <TextInput
            label={t('config.cacheDir', {})}
            description={t('config.cacheDirHelp', {})}
            value={settings.cache_directory}
            onChange={(e) => set('cache_directory', e.currentTarget.value)}
          />
          <Group>
            <Text size='sm'>{t('config.cacheSize', { size: `${(cacheSize / 1024 / 1024).toFixed(1)} MiB` })}</Text>
            <Button
              variant='light'
              color='red'
              size='xs'
              leftSection={<FontAwesomeIcon icon={faBroom} />}
              onClick={async () => {
                try {
                  await adminApi.clearCache();
                  addToast(t('config.cacheCleared', {}), 'success');
                  setCacheSize((await adminApi.settings()).cache_size);
                } catch (e) {
                  addToast(httpErrorToHuman(e), 'error');
                }
              }}
            >
              {t('config.clearCache', {})}
            </Button>
          </Group>
        </Stack>
      </TitleCard>
    </Stack>
  );
}
