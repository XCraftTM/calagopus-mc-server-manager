import { faArrowUpRightFromSquare, faCheck, faDownload, faTrash } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Button as MantineButton, Text } from '@mantine/core';
import { createContext, type ReactNode, useContext, useRef, useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import Button from '@/elements/buttons/Button.tsx';
import Badge from '@/elements/data-display/Badge.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import ConfirmationModal from '@/elements/modals/ConfirmationModal.tsx';
import { Modal } from '@/elements/modals/Modal.tsx';
import Code from '@/elements/typography/Code.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import { contentApi } from '../../lib/api.ts';
import { useServerUuid } from '../../lib/hooks.ts';
import type { ContentStore, InstalledRef, InstallPlan } from '../../lib/types.ts';
import { useExtTranslations } from '../../translations.ts';
import { ContentIcon, fileSize, StoreBadge, useContentRefresh, useKind } from './common.tsx';
import { ModpackInstallModal } from './Modpack.tsx';

export interface InstallTarget {
  store: ContentStore;
  project_id: string;
  version_id?: string | null;
  replace?: string | null;
  title: string;
}

interface InstallerApi {
  /**
   * Installs the version (the recommended one unless given) with its required dependencies right
   * away; `confirm: true` first shows every file that will be written.
   */
  install: (target: InstallTarget, options?: { confirm?: boolean }) => Promise<boolean>;
  /** Removes an installed file. */
  remove: (file: string, title: string) => Promise<boolean>;
  /** Project id (or replaced file) being worked on. */
  busy: Set<string>;
}

const InstallerContext = createContext<InstallerApi | null>(null);
export const useInstaller = () => {
  const i = useContext(InstallerContext);
  if (!i) throw new Error('InstallerProvider missing');
  return i;
};

/** Install / update flow; optionally with a confirmation listing every file (dependencies, replaced files). */
export function InstallerProvider({ children, onChanged }: { children: ReactNode; onChanged: () => void }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const { kind, target: kt } = useKind();
  const { addToast } = useToast();
  const refresh = useContentRefresh(server);
  const [busy, setBusy] = useState<Set<string>>(new Set());
  const [pending, setPending] = useState<{
    target: InstallTarget;
    plan: InstallPlan;
    resolve: (ok: boolean) => void;
  } | null>(null);
  const [running, setRunning] = useState(false);
  const [modpack, setModpack] = useState<{ target: InstallTarget; resolve: (ok: boolean) => void } | null>(null);

  const mark = (key: string, on: boolean) =>
    setBusy((b) => {
      const next = new Set(b);
      if (on) next.add(key);
      else next.delete(key);
      return next;
    });

  const run = async (target: InstallTarget) => {
    const plan = await contentApi.install(server, {
      store: target.store,
      kind,
      project_id: target.project_id,
      version_id: target.version_id ?? null,
      replace: target.replace ?? null,
    });
    addToast(
      target.replace
        ? t('content.updatedToast', { name: target.title })
        : t('content.installedToast', { list: plan.items.map((i) => i.title).join(', ') }),
      'success',
    );
    // required dependencies the panel can't download (premium, hosted elsewhere)
    if (plan.manual.length)
      addToast(t('content.manualToast', { list: plan.manual.map((m) => m.title).join(', ') }), 'warning');
    refresh();
    onChanged();
  };

  const install: InstallerApi['install'] = async (target, options) => {
    // worlds go through the world import, with its own choices
    if (kind === 'modpack') return new Promise<boolean>((resolve) => setModpack({ target, resolve }));
    const key = target.replace ?? target.project_id;
    mark(key, true);
    try {
      if (!options?.confirm) {
        await run(target);
        return true;
      }
      const plan = await contentApi.install(server, {
        store: target.store,
        kind,
        project_id: target.project_id,
        version_id: target.version_id ?? null,
        replace: target.replace ?? null,
        dry_run: true,
      });
      return await new Promise<boolean>((resolve) => setPending({ target, plan, resolve }));
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
      return false;
    } finally {
      mark(key, false);
    }
  };

  const remove: InstallerApi['remove'] = async (file, title) => {
    mark(file, true);
    try {
      await contentApi.remove(server, kind, file);
      addToast(t('content.list.removed', { name: title }), 'success');
      refresh();
      onChanged();
      return true;
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
      return false;
    } finally {
      mark(file, false);
    }
  };

  const close = (ok: boolean) => {
    pending?.resolve(ok);
    setPending(null);
  };

  const update = !!pending?.target.replace;
  return (
    <InstallerContext.Provider value={{ install, remove, busy }}>
      {children}
      {modpack && (
        <ModpackInstallModal
          target={modpack.target}
          onClose={(ok) => {
            modpack.resolve(ok);
            setModpack(null);
          }}
        />
      )}
      <Modal
        className='mcm-root'
        opened={pending !== null}
        onClose={() => !running && close(false)}
        size='lg'
        title={
          pending
            ? update
              ? t('content.plan.updateTitle', { name: pending.target.title })
              : t('content.plan.title', { name: pending.target.title })
            : ''
        }
      >
        {pending && (
          <Stack>
            <Text size='sm'>{t('content.plan.files', { folder: `${kt.folder}/` })}</Text>
            <Stack gap='xs'>
              {pending.plan.items.map((i) => (
                <Group key={`${i.store}:${i.project_id}`} wrap='nowrap' gap='sm' className='mcm-plan-item'>
                  <ContentIcon url={i.icon_url} size={36} />
                  <Stack gap={2} className='min-w-0 flex-1'>
                    <Group gap={6}>
                      <Text fw={600} size='sm'>
                        {i.title}
                      </Text>
                      <Badge size='sm' variant='default' tt='none'>
                        {i.version}
                      </Badge>
                      <StoreBadge store={i.store} />
                      {i.dependency && (
                        <Badge size='sm' variant='light' color='gray'>
                          {t('content.plan.dependency', {})}
                        </Badge>
                      )}
                    </Group>
                    <Text size='xs' c='dimmed' className='break-all'>
                      <Code>{i.file_name}</Code> {fileSize(i.size)}
                      {i.replaces &&
                        i.replaces !== i.file_name &&
                        ` · ${t('content.plan.replaces', { file: i.replaces })}`}
                    </Text>
                  </Stack>
                </Group>
              ))}
            </Stack>
            {pending.plan.satisfied.length > 0 && (
              <Text size='xs' c='dimmed'>
                {t('content.plan.satisfied', { list: pending.plan.satisfied.join(', ') })}
              </Text>
            )}
            {pending.plan.manual.length > 0 && (
              <Alert color='yellow' title={t('content.plan.manual', {})}>
                <Stack gap={4}>
                  {pending.plan.manual.map((m) => (
                    <Text key={m.title} size='sm'>
                      {m.url ? (
                        <a href={m.url} target='_blank' rel='noreferrer'>
                          {m.title} <FontAwesomeIcon icon={faArrowUpRightFromSquare} size='xs' />
                        </a>
                      ) : (
                        <b>{m.title}</b>
                      )}
                      {` — ${m.reason}`}
                    </Text>
                  ))}
                </Stack>
              </Alert>
            )}
            <Group gap='xs'>
              <Button
                leftSection={<FontAwesomeIcon icon={faDownload} />}
                loading={running}
                disabled={pending.plan.items.length === 0}
                onClick={async () => {
                  setRunning(true);
                  try {
                    await run(pending.target);
                    close(true);
                  } catch (e) {
                    addToast(httpErrorToHuman(e), 'error');
                  } finally {
                    setRunning(false);
                  }
                }}
              >
                {update ? t('content.plan.confirmUpdate', {}) : t('content.plan.confirm', {})}
              </Button>
              <Button variant='default' disabled={running} onClick={() => close(false)}>
                {t('common.cancel', {})}
              </Button>
            </Group>
          </Stack>
        )}
      </Modal>
    </InstallerContext.Provider>
  );
}

/**
 * "Installed" that turns into "Remove" while hovered (first tap on touch screens); clicking it then
 * removes the file.
 */
export function InstalledButton({ installed, title }: { installed: InstalledRef; title: string }) {
  const { t } = useExtTranslations();
  const installer = useInstaller();
  const [armed, setArmed] = useState(false);
  const [asking, setAsking] = useState(false);
  /** how the current click started, and whether "Remove" was showing then */
  const pressed = useRef<{ type: string; armed: boolean } | null>(null);
  const label = installed.version
    ? t('content.installedVersion', { version: installed.version })
    : t('content.installedBadge', {});
  // matched by name only (SpigotMC): nothing to remove by file
  if (!installed.file) {
    return (
      <Badge color='green' tt='none' leftSection={<FontAwesomeIcon icon={faCheck} />}>
        {label}
      </Badge>
    );
  }
  return (
    <>
    <MantineButton
      size='xs'
      variant='light'
      color={armed ? 'red' : 'green'}
      className='mcm-installed-button'
      leftSection={<FontAwesomeIcon icon={armed ? faTrash : faCheck} />}
      loading={installer.busy.has(installed.file)}
      onPointerDown={(e: React.PointerEvent) => {
        pressed.current = { type: e.pointerType, armed };
      }}
      onPointerEnter={(e: React.PointerEvent) => e.pointerType === 'mouse' && setArmed(true)}
      onPointerLeave={(e: React.PointerEvent) => e.pointerType === 'mouse' && setArmed(false)}
      // keyboard focus shows "Remove" (a tap focuses too, but must only arm it)
      onFocus={(e: React.FocusEvent<HTMLButtonElement>) => e.currentTarget.matches(':focus-visible') && setArmed(true)}
      onBlur={() => setArmed(false)}
      onClick={() => {
        const press = pressed.current;
        pressed.current = null;
        // touch and pen: the first tap only shows "Remove", the next one removes
        if (press && press.type !== 'mouse' && !press.armed) {
          setArmed(true);
          return;
        }
        // a chip that turns into "Remove" under the pointer is clicked by mistake: ask first
        setAsking(true);
      }}
      aria-label={armed ? t('content.list.remove', {}) : label}
    >
      {armed ? t('content.list.remove', {}) : label}
    </MantineButton>
    <ConfirmationModal
      className='mcm-root'
      opened={asking}
      onClose={() => setAsking(false)}
      title={t('content.list.removeTitle', { name: title })}
      confirm={t('content.list.remove', {})}
      onConfirmed={async () => {
        await installer.remove(installed.file, title);
        setAsking(false);
      }}
    >
      {t('content.list.removeText', { file: installed.file })}
    </ConfirmationModal>
    </>
  );
}
