import { faFloppyDisk, faTrash } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text } from '@mantine/core';
import { useEffect, useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import Button from '@/elements/buttons/Button.tsx';
import Badge from '@/elements/data-display/Badge.tsx';
import PasswordInput from '@/elements/input/PasswordInput.tsx';
import Select from '@/elements/input/Select.tsx';
import TextInput from '@/elements/input/TextInput.tsx';
import Divider from '@/elements/layout/Divider.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import { Modal } from '@/elements/modals/Modal.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import { contentApi } from '../../lib/api.ts';
import { useServerUuid } from '../../lib/hooks.ts';
import { CATALOG_KINDS, type ContentTarget } from '../../lib/types.ts';
import { useExtTranslations } from '../../translations.ts';

const AUTO = '__auto__';

/** Detection overrides and the CurseForge API key for this server. */
export default function SettingsModal({
  opened,
  onClose,
  target,
  software,
  onSaved,
}: {
  opened: boolean;
  onClose: () => void;
  target: ContentTarget;
  software: string[];
  onSaved: (t: ContentTarget) => void;
}) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const { addToast } = useToast();
  const [sw, setSw] = useState(AUTO);
  const [version, setVersion] = useState('');
  const [key, setKey] = useState('');
  const [removeKey, setRemoveKey] = useState(false);
  const [folders, setFolders] = useState<Record<string, string>>({});
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!opened) return;
    setSw(target.software_overridden && target.software ? target.software : AUTO);
    setVersion(target.version_overridden ? (target.minecraft_version ?? '') : '');
    setKey('');
    setRemoveKey(false);
    setFolders(Object.fromEntries(target.kinds.map((k) => [k.kind, k.folder === k.default_folder ? '' : k.folder])));
  }, [opened, target]);

  const save = async () => {
    setSaving(true);
    try {
      const r = await contentApi.saveSettings(server, {
        software: sw === AUTO ? '' : sw,
        minecraft_version: version.trim(),
        folders: Object.fromEntries(Object.entries(folders).map(([k, v]) => [k, v.trim()])),
        ...(removeKey ? { curseforge_key: '' } : key.trim() ? { curseforge_key: key.trim() } : {}),
      });
      onSaved(r.target);
      addToast(t('content.settingsModal.saved', {}), 'success');
      onClose();
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
    } finally {
      setSaving(false);
    }
  };

  const nothing = t('content.settingsModal.nothingDetected', {});
  return (
    <Modal
      className='mcm-root'
      opened={opened}
      onClose={onClose}
      title={t('content.settingsModal.title', {})}
      size='lg'
    >
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void save();
        }}
      >
        <Stack>
          <Stack gap={4}>
            <Text fw={600}>{t('content.settingsModal.detection', {})}</Text>
            <Text size='sm' c='dimmed'>
              {t('content.settingsModal.detectionHelp', {})}
            </Text>
            <Text size='sm'>
              {t('content.settingsModal.detectedAs', {
                software: target.detected_software ?? nothing,
                version: target.detected_version ?? '',
              })}
            </Text>
          </Stack>
          <div className='grid grid-cols-1 sm:grid-cols-2 gap-3'>
            <Select
              label={t('content.settingsModal.software', {})}
              value={sw}
              onChange={(v) => setSw(v ?? AUTO)}
              searchable
              data={[
                {
                  value: AUTO,
                  label: t('content.settingsModal.auto', { value: target.detected_software ?? nothing }),
                },
                ...software.map((s) => ({ value: s, label: s })),
              ]}
            />
            <TextInput
              label={t('content.settingsModal.version', {})}
              placeholder={t('content.settingsModal.auto', { value: target.detected_version ?? nothing })}
              value={version}
              maxLength={32}
              onChange={(e) => setVersion(e.currentTarget.value)}
            />
          </div>
          {target.kinds.length > 0 && (
            <>
              <Divider />
              <Stack gap={4}>
                <Text fw={600}>{t('content.settingsModal.folders', {})}</Text>
                <Text size='sm' c='dimmed'>
                  {t('content.settingsModal.foldersHelp', {})}
                </Text>
              </Stack>
              <div className='grid grid-cols-1 sm:grid-cols-3 gap-3'>
                {target.kinds
                  .filter((k) => !CATALOG_KINDS.includes(k.kind))
                  .map((k) => (
                    <TextInput
                      key={k.kind}
                      label={t(`content.kinds.${k.kind}`, {})}
                      placeholder={k.default_folder}
                      value={folders[k.kind] ?? ''}
                      maxLength={200}
                      onChange={(e) => {
                        const v = e.currentTarget.value;
                        setFolders((f) => ({ ...f, [k.kind]: v }));
                      }}
                    />
                  ))}
              </div>
            </>
          )}
          {(target.kinds.some((k) => k.stores.includes('curseforge')) || target.curseforge) && (
            <>
              <Divider />
              <Stack gap={4}>
                <Group gap='xs'>
                  <Text fw={600}>{t('content.settingsModal.curseforge', {})}</Text>
                  {target.curseforge && !removeKey && (
                    <Badge size='sm' color='green' variant='light'>
                      {t('content.settingsModal.keySet', {})}
                    </Badge>
                  )}
                </Group>
                <Text size='sm' c='dimmed'>
                  {t('content.settingsModal.curseforgeHelp', {})}
                </Text>
              </Stack>
              <Group gap='xs' align='flex-end' wrap='nowrap'>
                <PasswordInput
                  className='flex-1'
                  label={t('content.settingsModal.key', {})}
                  placeholder={target.curseforge ? t('content.settingsModal.keyPlaceholder', {}) : '$2a$10$…'}
                  value={key}
                  disabled={removeKey}
                  onChange={(e) => setKey(e.currentTarget.value)}
                />
                {target.curseforge && (
                  <Button
                    variant={removeKey ? 'filled' : 'default'}
                    color='red'
                    leftSection={<FontAwesomeIcon icon={faTrash} />}
                    onClick={() => setRemoveKey((r) => !r)}
                  >
                    {t('content.settingsModal.removeKey', {})}
                  </Button>
                )}
              </Group>
            </>
          )}
          <Group gap='xs'>
            <Button type='submit' leftSection={<FontAwesomeIcon icon={faFloppyDisk} />} loading={saving}>
              {t('common.save', {})}
            </Button>
            <Button variant='default' onClick={onClose}>
              {t('common.cancel', {})}
            </Button>
          </Group>
        </Stack>
      </form>
    </Modal>
  );
}
