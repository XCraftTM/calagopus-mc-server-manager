import { faBoxesStacked, faCircleArrowUp, faDownload, faRotate, faTrash } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Anchor, Progress, Text } from '@mantine/core';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import sendPowerAction from '@/api/server/sendPowerAction.ts';
import Button from '@/elements/buttons/Button.tsx';
import TitleCard from '@/elements/data-display/TitleCard.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import Switch from '@/elements/input/Switch.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import ConfirmationModal from '@/elements/modals/ConfirmationModal.tsx';
import { Modal } from '@/elements/modals/Modal.tsx';
import { useServerCan } from '@/plugins/usePermissions.ts';
import { useToast } from '@/providers/ToastProvider.tsx';
import { contentApi, httpStatus, qk } from '../../lib/api.ts';
import { useServerUuid } from '../../lib/hooks.ts';
import { useExtTranslations } from '../../translations.ts';
import { ChangelogButton } from './Changelog.tsx';
import type { InstallTarget } from './Installer.tsx';

export function useModpack() {
  const server = useServerUuid();
  return useQuery({
    queryKey: qk(server, 'modpack'),
    queryFn: () => contentApi.modpack(server),
    // fast while a pack is being installed
    refetchInterval: (q) => (q.state.data?.job && !q.state.data.job.finished ? 1500 : false),
  });
}

/** Installs a modpack version (the newest fitting one unless chosen), with a confirmation. */
export function ModpackInstallModal({ target, onClose }: { target: InstallTarget; onClose: (ok: boolean) => void }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const client = useQueryClient();
  const { addToast } = useToast();
  const { data: status } = useModpack();
  const [force, setForce] = useState(false);
  const [busy, setBusy] = useState(false);
  const [mismatch, setMismatch] = useState<string | null>(null);
  const run = async () => {
    setBusy(true);
    try {
      await contentApi.installModpack(server, {
        store: target.store,
        project_id: target.project_id,
        version_id: target.version_id ?? null,
        force,
      });
      addToast(t('content.modpack.started', { name: target.title }), 'success');
      client.invalidateQueries({ queryKey: qk(server, 'modpack') });
      onClose(true);
    } catch (e) {
      const msg = httpErrorToHuman(e);
      // 412: made for another version or loader. Ask before installing anyway.
      if (httpStatus(e) === 412) setMismatch(msg);
      else addToast(msg, 'error');
    } finally {
      setBusy(false);
    }
  };
  return (
    <Modal
      className='mcm-root'
      opened
      onClose={() => onClose(false)}
      title={t('content.modpack.installTitle', { name: target.title })}
      size='lg'
    >
      <Stack>
        <Text size='sm'>{t('content.modpack.installHelp', {})}</Text>
        {status?.installed ? (
          <Alert color='blue'>
            {t('content.modpack.replaces', { name: status.installed.title, version: status.installed.version })}
          </Alert>
        ) : (
          <Alert color='yellow'>{t('content.modpack.firstInstall', {})}</Alert>
        )}
        {mismatch && (
          <>
            <Alert color='red'>{mismatch}</Alert>
            <Switch
              label={t('content.modpack.force', {})}
              checked={force}
              onChange={(e) => setForce(e.currentTarget.checked)}
            />
          </>
        )}
        <Group gap='xs'>
          <Button
            leftSection={<FontAwesomeIcon icon={faDownload} />}
            loading={busy}
            disabled={!!mismatch && !force}
            onClick={() => void run()}
          >
            {t('content.modpack.install', {})}
          </Button>
          <Button variant='default' onClick={() => onClose(false)}>
            {t('common.cancel', {})}
          </Button>
        </Group>
      </Stack>
    </Modal>
  );
}

/** The installed modpack, its update and the progress of an installation. */
export function ModpackCard({ onInstall }: { onInstall: (target: InstallTarget) => void }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const client = useQueryClient();
  const { addToast } = useToast();
  const canRestart = useServerCan('control.restart');
  const { data } = useModpack();
  const [confirmRemove, setConfirmRemove] = useState(false);
  const job = data?.job;
  useEffect(() => {
    if (job?.finished) client.invalidateQueries({ queryKey: qk(server, 'content') });
  }, [job?.finished]);
  if (!data || (!data.installed && !job)) return null;
  const inst = data.installed;
  const running = job && !job.finished;
  const recent = job && job.finished && Date.now() - job.finished < 10 * 60_000;
  const update = inst && data.latest && data.latest.id !== inst.version_id ? data.latest : null;
  return (
    <TitleCard title={t('content.modpack.card', {})} icon={<FontAwesomeIcon icon={faBoxesStacked} />}>
      <ConfirmationModal
        opened={confirmRemove}
        onClose={() => setConfirmRemove(false)}
        title={t('content.modpack.removeTitle', {})}
        confirm={t('content.modpack.remove', {})}
        onConfirmed={async () => {
          setConfirmRemove(false);
          try {
            const r = await contentApi.removeModpack(server);
            addToast(t('content.modpack.removed', { count: String(r.removed) }), 'success');
            client.invalidateQueries({ queryKey: qk(server, 'modpack') });
            client.invalidateQueries({ queryKey: qk(server, 'content') });
          } catch (e) {
            addToast(httpErrorToHuman(e), 'error');
          }
        }}
      >
        {t('content.modpack.removeText', {})}
      </ConfirmationModal>
      <Stack gap='sm'>
        {inst && (
          <Group justify='space-between' wrap='wrap'>
            <div>
              <Text fw={600}>{inst.title}</Text>
              <Text size='sm' c='dimmed'>
                {t('content.modpack.installedInfo', { version: inst.version, files: String(inst.files) })}
              </Text>
            </div>
            <Group gap='xs'>
              <Button
                size='xs'
                variant='default'
                color='red'
                leftSection={<FontAwesomeIcon icon={faTrash} />}
                disabled={!!running}
                onClick={() => setConfirmRemove(true)}
              >
                {t('content.modpack.remove', {})}
              </Button>
            </Group>
            {update && inst.store && (
              <Group gap='xs'>
                <Text size='sm' c='yellow'>
                  <FontAwesomeIcon icon={faCircleArrowUp} /> {t('content.list.updateTo', { version: update.name })}
                </Text>
                <Button
                  size='xs'
                  leftSection={<FontAwesomeIcon icon={faCircleArrowUp} />}
                  disabled={!!running}
                  onClick={() =>
                    onInstall({
                      store: inst.store!,
                      project_id: inst.project_id,
                      version_id: update.id,
                      title: inst.title,
                    })
                  }
                >
                  {t('content.list.update', {})}
                </Button>
                <ChangelogButton
                  target={{
                    kind: 'modpack',
                    store: inst.store,
                    project: inst.project_id,
                    from: inst.version_id,
                    to: update.id,
                    title: inst.title,
                  }}
                />
              </Group>
            )}
          </Group>
        )}
        {job && (running || recent) && (
          <Stack gap={4}>
            <Text size='sm'>
              {job.step === 'failed'
                ? t('content.modpack.failed', { error: job.error ?? '' })
                : t(`content.modpack.steps.${job.step}`, {
                    title: job.title,
                    done: String(job.done),
                    total: String(job.total),
                  })}
            </Text>
            {running && <Progress value={job.total ? (job.done / job.total) * 100 : 5} animated />}
            {job.step === 'done' && (
              <>
                <Text size='sm' c='dimmed'>
                  {t('content.modpack.summary', { installed: String(job.installed), skipped: String(job.skipped) })}
                </Text>
                {canRestart && (
                  <Button
                    className='w-fit!'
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
              </>
            )}
            {job.manual.length > 0 && (
              <Alert color='yellow' title={t('content.modpack.manual', { count: String(job.manual.length) })}>
                <Stack gap={2}>
                  {job.manual.map(([name, url]) =>
                    url ? (
                      <Anchor key={name} href={url} target='_blank' rel='noreferrer' size='sm'>
                        {name}
                      </Anchor>
                    ) : (
                      <Text key={name} size='sm'>
                        {name}
                      </Text>
                    ),
                  )}
                </Stack>
              </Alert>
            )}
          </Stack>
        )}
      </Stack>
    </TitleCard>
  );
}
