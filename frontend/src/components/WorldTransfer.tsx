import { faDownload, faFileImport, faUpload } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Progress, Radio, Text } from '@mantine/core';
import { useQueryClient } from '@tanstack/react-query';
import { useRef, useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import downloadFiles from '@/api/server/files/downloadFiles.ts';
import getFileUploadUrl from '@/api/server/files/getFileUploadUrl.ts';
import { headUploadOffset, patchUploadChunk, withFileParam } from '@/api/server/files/resumableUpload.ts';
import Button from '@/elements/buttons/Button.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import Switch from '@/elements/input/Switch.tsx';
import TextInput from '@/elements/input/TextInput.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import { Modal } from '@/elements/modals/Modal.tsx';
import Tooltip from '@/elements/overlays/Tooltip.tsx';
import { useServerCan } from '@/plugins/usePermissions.ts';
import { useToast } from '@/providers/ToastProvider.tsx';
import { api, qk } from '../lib/api.ts';
import { useServerUuid } from '../lib/hooks.ts';
import type { WorldGroup } from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';

/** Same chunk size as the panel's file manager. */
const CHUNK = 95 * 1024 * 1024;
const ARCHIVES = '.zip,.tar,.gz,.tgz,.xz,.bz2,.zst,.7z,.rar';

export const formatBytes = (n: number | null | undefined) => {
  if (n === null || n === undefined) return '—';
  const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
  let i = 0;
  let v = n;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v.toFixed(i === 0 ? 0 : 1)} ${units[i]}`;
};

/** Saves the world, then downloads its folders as a zip through the panel's file download. */
export function DownloadWorldButton({ group }: { group: WorldGroup }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const { addToast } = useToast();
  const canFiles = useServerCan('files.read-content');
  const [busy, setBusy] = useState(false);
  const button = (
    <Button
      variant='default'
      leftSection={<FontAwesomeIcon icon={faDownload} />}
      loading={busy}
      disabled={!canFiles}
      onClick={async () => {
        setBusy(true);
        try {
          const { root, files } = await api.worldDownload(server, group.id);
          // one folder downloads as that folder; several (a server's split world) as one archive
          const { url } =
            files.length === 1
              ? await downloadFiles(server, root, files, true, 'zip')
              : await downloadFiles(server, root, files, false, 'zip');
          window.location.href = url;
          addToast(t('worlds.transfer.downloadStarted', {}), 'success');
        } catch (e) {
          addToast(httpErrorToHuman(e), 'error');
        } finally {
          setBusy(false);
        }
      }}
    >
      {t('worlds.transfer.download', {})}
    </Button>
  );
  return canFiles ? (
    button
  ) : (
    <Tooltip label={t('worlds.transfer.needsFiles', {})}>
      <span>{button}</span>
    </Tooltip>
  );
}

/**
 * Uploads a world archive and imports it, as a new world (Spigot/Paper with the helper, while it
 * runs) or in place of the main world (any server; it restarts).
 */
export function ImportWorldButton({ canNew }: { canNew: boolean }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const client = useQueryClient();
  const { addToast } = useToast();
  const canFiles = useServerCan('files.create');
  const [opened, setOpened] = useState(false);
  const [file, setFile] = useState<File | null>(null);
  const [mode, setMode] = useState<'new' | 'replace'>(canNew ? 'new' : 'replace');
  const [name, setName] = useState('');
  const [keepBackup, setKeepBackup] = useState(true);
  const [dimensions, setDimensions] = useState(true);
  const [progress, setProgress] = useState<number | null>(null);
  const abort = useRef<AbortController | null>(null);
  const input = useRef<HTMLInputElement>(null);

  const validName = /^[a-z0-9_-]{1,32}$/.test(name);
  const ready = !!file && (mode === 'replace' || validName);

  const upload = async (f: File) => {
    const directory = await api.worldImportTarget(server);
    // a plain file name: the server picks the folder
    const remote = f.name.replace(/[/\\]/g, '_').replace(/^\.+/, '');
    const controller = new AbortController();
    abort.current = controller;
    const url = withFileParam((await getFileUploadUrl(server, directory)).url, remote);
    let offset = await headUploadOffset(url, controller.signal).catch(() => 0);
    if (offset > f.size) offset = 0;
    while (offset < f.size || f.size === 0) {
      const end = Math.min(offset + CHUNK, f.size);
      const last = end >= f.size;
      const start = offset;
      offset = await patchUploadChunk(url, f.slice(start, end), start, f.size, last, controller.signal, (e) =>
        setProgress(Math.round(((start + (e.loaded ?? 0)) / Math.max(f.size, 1)) * 100)),
      );
      if (last) break;
    }
    return remote;
  };

  const start = async () => {
    if (!file) return;
    setProgress(0);
    try {
      const remote = await upload(file);
      setProgress(100);
      await api.worldImport(server, {
        file: remote,
        mode,
        ...(mode === 'new' ? { name } : {}),
        keep_backup: keepBackup,
        dimensions,
      });
      addToast(t('worlds.transfer.importStarted', {}), 'success');
      client.invalidateQueries({ queryKey: qk(server, 'world-job') });
      setOpened(false);
      setFile(null);
      setName('');
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
    } finally {
      setProgress(null);
      abort.current = null;
    }
  };

  const button = (
    <Button
      variant='light'
      leftSection={<FontAwesomeIcon icon={faFileImport} />}
      disabled={!canFiles}
      onClick={() => setOpened(true)}
    >
      {t('worlds.transfer.import', {})}
    </Button>
  );
  return (
    <>
      {canFiles ? (
        button
      ) : (
        <Tooltip label={t('worlds.transfer.needsUpload', {})}>
          <span>{button}</span>
        </Tooltip>
      )}
      <Modal
        opened={opened}
        onClose={() => {
          abort.current?.abort();
          setOpened(false);
        }}
        title={t('worlds.transfer.importTitle', {})}
        size='lg'
      >
        <Stack>
          <Text size='sm' c='dimmed'>
            {t('worlds.transfer.importHelp', {})}
          </Text>
          <Group gap='sm' wrap='nowrap'>
            <Button
              variant='default'
              leftSection={<FontAwesomeIcon icon={faUpload} />}
              onClick={() => input.current?.click()}
              disabled={progress !== null}
            >
              {t('worlds.transfer.chooseFile', {})}
            </Button>
            <Text size='sm' truncate>
              {file ? `${file.name} (${formatBytes(file.size)})` : t('worlds.transfer.noFile', {})}
            </Text>
            <input
              ref={input}
              type='file'
              accept={ARCHIVES}
              hidden
              onChange={(e) => {
                const f = e.currentTarget.files?.[0] ?? null;
                e.currentTarget.value = '';
                setFile(f);
                if (f && !name)
                  setName(
                    f.name
                      .replace(/\.(zip|tar|gz|tgz|xz|bz2|zst|7z|rar)$/gi, '')
                      .replace(/\.tar$/i, '')
                      .toLowerCase()
                      .replace(/[^a-z0-9_-]+/g, '_')
                      .replace(/^_+|_+$/g, '')
                      .slice(0, 32),
                  );
              }}
            />
          </Group>
          <Radio.Group
            value={mode}
            onChange={(v) => setMode(v as 'new' | 'replace')}
            label={t('worlds.transfer.mode', {})}
          >
            <Stack gap='xs' mt='xs'>
              <Radio
                value='new'
                disabled={!canNew}
                label={t('worlds.transfer.modeNew', {})}
                description={
                  canNew ? t('worlds.transfer.modeNewHelp', {}) : t('worlds.transfer.modeNewUnavailable', {})
                }
              />
              <Radio
                value='replace'
                label={t('worlds.transfer.modeReplace', {})}
                description={t('worlds.transfer.modeReplaceHelp', {})}
              />
            </Stack>
          </Radio.Group>
          {mode === 'new' ? (
            <>
              <TextInput
                label={t('worlds.name', {})}
                description={t('worlds.nameHelp', {})}
                value={name}
                maxLength={32}
                onChange={(e) => setName(e.currentTarget.value.toLowerCase())}
                error={name && !validName ? t('worlds.transfer.nameInvalid', {}) : undefined}
              />
              <Switch
                label={t('worlds.transfer.dimensions', {})}
                description={t('worlds.transfer.dimensionsHelp', { name: name || 'name' })}
                checked={dimensions}
                onChange={(e) => setDimensions(e.currentTarget.checked)}
              />
            </>
          ) : (
            <>
              <Switch
                label={t('worlds.transfer.keepBackup', {})}
                description={t('worlds.transfer.keepBackupHelp', {})}
                checked={keepBackup}
                onChange={(e) => setKeepBackup(e.currentTarget.checked)}
              />
              <Alert color='yellow'>{t('worlds.transfer.replaceWarning', {})}</Alert>
            </>
          )}
          {progress !== null && (
            <Stack gap={4}>
              <Text size='xs' c='dimmed'>
                {progress < 100
                  ? t('worlds.transfer.uploading', { percent: String(progress) })
                  : t('worlds.transfer.starting', {})}
              </Text>
              <Progress value={progress} animated={progress >= 100} />
            </Stack>
          )}
          <Group gap='xs'>
            <Button
              color={mode === 'replace' ? 'red' : undefined}
              leftSection={<FontAwesomeIcon icon={faFileImport} />}
              disabled={!ready}
              loading={progress !== null}
              onClick={() => void start()}
            >
              {mode === 'replace' ? t('worlds.transfer.replaceRun', {}) : t('worlds.transfer.importRun', {})}
            </Button>
            <Button
              variant='default'
              onClick={() => {
                abort.current?.abort();
                setOpened(false);
              }}
            >
              {t('common.cancel', {})}
            </Button>
          </Group>
        </Stack>
      </Modal>
    </>
  );
}
