import { faBroom, faFloppyDisk } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text } from '@mantine/core';
import { useQueryClient } from '@tanstack/react-query';
import { useEffect, useRef, useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import Button from '@/elements/buttons/Button.tsx';
import TitleCard from '@/elements/data-display/TitleCard.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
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
import type { ExtensionSettings, TexturePack, TexturePackLimits } from '../lib/types.ts';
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
    <Stack>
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
          <Switch
            label={t('config.mapsEnabled', {})}
            checked={settings.maps}
            onChange={(e) => set('maps', e.currentTarget.checked)}
          />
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
