import {
  faArrowsRotate,
  faArrowUpRightFromSquare,
  faCircleArrowUp,
  faMagnifyingGlass,
  faTrash,
} from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { ActionIcon as LinkIcon, Text } from '@mantine/core';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useMemo, useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import ActionIcon from '@/elements/buttons/ActionIcon.tsx';
import Button from '@/elements/buttons/Button.tsx';
import Badge from '@/elements/data-display/Badge.tsx';
import Card from '@/elements/data-display/Card.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import Switch from '@/elements/input/Switch.tsx';
import TextInput from '@/elements/input/TextInput.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import ConfirmationModal from '@/elements/modals/ConfirmationModal.tsx';
import Tooltip from '@/elements/overlays/Tooltip.tsx';
import Code from '@/elements/typography/Code.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import { contentApi, qk } from '../../lib/api.ts';
import { useServerUuid } from '../../lib/hooks.ts';
import type { InstalledContent } from '../../lib/types.ts';
import { useExtTranslations } from '../../translations.ts';
import { ChangelogButton } from './Changelog.tsx';
import { ContentIcon, fileSize, StoreBadge, useContentRefresh, useKind } from './common.tsx';
import { useInstaller } from './Installer.tsx';

const displayName = (i: InstalledContent) => i.project?.title ?? i.meta.name ?? i.file.replace(/\.disabled$/, '');

/** Installed plugins / mods / datapacks with their source, updates and on/off switches. */
export default function InstalledList({ onChanged }: { onChanged: () => void }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const client = useQueryClient();
  const { kind, target: kt } = useKind();
  const { addToast } = useToast();
  const installer = useInstaller();
  const refresh = useContentRefresh(server);
  const [filter, setFilter] = useState('');
  const [onlyUpdates, setOnlyUpdates] = useState(false);
  const [checking, setChecking] = useState(false);
  const [removing, setRemoving] = useState<InstalledContent | null>(null);
  const [toggling, setToggling] = useState<string | null>(null);
  const [updatingAll, setUpdatingAll] = useState(false);
  const key = qk(server, 'content', 'installed', kind);
  const { data, isLoading, error } = useQuery({
    queryKey: key,
    queryFn: () => contentApi.installed(server, kind, true),
  });

  const items = useMemo(() => {
    const f = filter.trim().toLowerCase();
    return (data ?? []).filter(
      (i) =>
        (!onlyUpdates || i.update) &&
        (!f || displayName(i).toLowerCase().includes(f) || i.file.toLowerCase().includes(f)),
    );
  }, [data, filter, onlyUpdates]);
  const updates = (data ?? []).filter((i) => i.update);

  const checkUpdates = async () => {
    setChecking(true);
    try {
      client.setQueryData(key, await contentApi.installed(server, kind, true, true));
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
    } finally {
      setChecking(false);
    }
  };

  const update = (i: InstalledContent) =>
    installer.install({
      store: i.update!.store,
      project_id: i.update!.store === 'hangar' ? (i.project?.slug ?? i.update!.project_id) : i.update!.project_id,
      version_id: i.update!.id,
      replace: i.file,
      title: displayName(i),
    });

  return (
    <Stack>
      <Group gap='sm' wrap='wrap'>
        <Button
          variant='default'
          leftSection={<FontAwesomeIcon icon={faArrowsRotate} spin={checking} />}
          disabled={checking}
          onClick={() => void checkUpdates()}
        >
          {t('content.list.checkUpdates', {})}
        </Button>
        {updates.length > 0 && (
          <Button
            leftSection={<FontAwesomeIcon icon={faCircleArrowUp} />}
            loading={updatingAll}
            onClick={async () => {
              setUpdatingAll(true);
              try {
                for (const i of updates) await update(i);
              } finally {
                setUpdatingAll(false);
              }
            }}
          >
            {t('content.list.updateAll', { count: String(updates.length) })}
          </Button>
        )}
        <TextInput
          className='flex-1 min-w-[180px]'
          leftSection={<FontAwesomeIcon icon={faMagnifyingGlass} />}
          placeholder={t('content.list.filter', {})}
          value={filter}
          onChange={(e) => setFilter(e.currentTarget.value)}
        />
        <Switch
          label={t('content.list.onlyUpdates', {})}
          checked={onlyUpdates}
          onChange={(e) => setOnlyUpdates(e.currentTarget.checked)}
        />
      </Group>

      {isLoading ? (
        <Spinner.Centered />
      ) : error ? (
        <Alert color='red'>{httpErrorToHuman(error)}</Alert>
      ) : items.length === 0 ? (
        <Text size='sm' c='dimmed'>
          {data?.length ? t('content.noResults', {}) : t('content.list.empty', { folder: `${kt.folder}/` })}
        </Text>
      ) : (
        // a grid of cards like the store results: on wide screens several per row, actions at the bottom of each
        <div className='mcm-installed'>
          {items.map((i) => {
            const name = displayName(i);
            const version = i.version?.number || i.meta.version;
            return (
              <Card
                key={i.file}
                withBorder
                padding='sm'
                className={i.enabled ? 'mcm-installed-card' : 'mcm-installed-card mcm-content-disabled'}
              >
                <Group wrap='nowrap' align='flex-start' gap='sm' className='mcm-installed-row'>
                  <ContentIcon url={i.project?.icon_url} size={44} />
                  <Stack gap={4} className='mcm-installed-body min-w-0 flex-1'>
                    <Group gap={6} wrap='wrap'>
                      <Text fw={600}>{name}</Text>
                      {version && (
                        <Badge size='sm' variant='default' tt='none'>
                          {version}
                        </Badge>
                      )}
                      {i.version ? (
                        <StoreBadge store={i.version.store} />
                      ) : i.project ? (
                        <StoreBadge store={i.project.store} />
                      ) : (
                        <Badge size='sm' variant='light' color='gray'>
                          {t('content.list.unknownSource', {})}
                        </Badge>
                      )}
                      {i.meta.platform && i.meta.platform !== 'datapack' && (
                        <Badge size='sm' variant='outline' color='gray'>
                          {i.meta.platform}
                        </Badge>
                      )}
                      {i.meta.folia && (
                        <Badge size='sm' variant='outline' color='cyan'>
                          {t('content.list.folia', {})}
                        </Badge>
                      )}
                      {!i.enabled && (
                        <Badge size='sm' color='gray'>
                          {t('content.disabledBadge', {})}
                        </Badge>
                      )}
                    </Group>
                    {(i.project?.description || i.meta.description) && (
                      <Text size='sm' c='dimmed' lineClamp={2}>
                        {i.project?.description || i.meta.description}
                      </Text>
                    )}
                    <Text size='xs' c='dimmed' className='break-all'>
                      <Code>{i.file}</Code> {i.directory ? '' : fileSize(i.size)}
                    </Text>
                    {i.update && (
                      <Text size='sm' c='yellow'>
                        <FontAwesomeIcon icon={faCircleArrowUp} />{' '}
                        {t('content.list.updateTo', { version: i.update.number })}
                      </Text>
                    )}
                    {i.update_error && (
                      <Text size='xs' c='red'>
                        {t('content.list.updateFailed', { error: i.update_error })}
                      </Text>
                    )}
                    {/* updates on the left; enable, store page and remove in the same place on every row */}
                    <Group justify='space-between' gap='xs' className='mcm-installed-actions'>
                      <Group gap='xs'>
                        {i.update && (
                          <Button
                            size='xs'
                            leftSection={<FontAwesomeIcon icon={faCircleArrowUp} />}
                            loading={installer.busy.has(i.file)}
                            onClick={() => void update(i)}
                          >
                            {t('content.list.update', {})}
                          </Button>
                        )}
                        {i.update && (i.version || i.project) && (
                          <ChangelogButton
                            target={{
                              kind: i.kind,
                              store: i.update.store,
                              project:
                                i.update.store === 'hangar'
                                  ? (i.project?.slug ?? i.update.project_id)
                                  : i.update.project_id,
                              from: i.version?.id ?? null,
                              to: i.update.id,
                              title: i.project?.title ?? i.meta.name ?? i.file,
                            }}
                          />
                        )}
                      </Group>
                      <Group gap='xs' wrap='nowrap'>
                        <Switch
                          size='sm'
                          label={t('content.list.enable', {})}
                          checked={i.enabled}
                          disabled={toggling === i.file}
                          onChange={async (e) => {
                            const enabled = e.currentTarget.checked;
                            setToggling(i.file);
                            try {
                              await contentApi.toggle(server, kind, i.file, enabled);
                              addToast(
                                t('content.list.toggled', {
                                  name,
                                  state: enabled
                                    ? t('content.list.enabledState', {})
                                    : t('content.list.disabledState', {}),
                                }),
                                'success',
                              );
                              refresh();
                              onChanged();
                            } catch (err) {
                              addToast(httpErrorToHuman(err), 'error');
                            } finally {
                              setToggling(null);
                            }
                          }}
                        />
                        {i.project && (
                          <Tooltip label={t('content.openPage', {})}>
                            <LinkIcon
                              variant='subtle'
                              component='a'
                              href={i.project.url}
                              target='_blank'
                              rel='noreferrer'
                              aria-label={t('content.openPage', {})}
                            >
                              <FontAwesomeIcon icon={faArrowUpRightFromSquare} />
                            </LinkIcon>
                          </Tooltip>
                        )}
                        {!i.project && (
                          // keeps the remove button in the same place on every row
                          <LinkIcon variant='subtle' aria-hidden tabIndex={-1} style={{ visibility: 'hidden' }}>
                            <FontAwesomeIcon icon={faArrowUpRightFromSquare} />
                          </LinkIcon>
                        )}
                        <Tooltip label={t('content.list.remove', {})}>
                          <ActionIcon
                            variant='subtle'
                            color='red'
                            onClick={() => setRemoving(i)}
                            aria-label={t('content.list.remove', {})}
                          >
                            <FontAwesomeIcon icon={faTrash} />
                          </ActionIcon>
                        </Tooltip>
                      </Group>
                    </Group>
                  </Stack>
                </Group>
              </Card>
            );
          })}
        </div>
      )}

      <ConfirmationModal
        opened={removing !== null}
        onClose={() => setRemoving(null)}
        title={removing ? t('content.list.removeTitle', { name: displayName(removing) }) : ''}
        confirm={t('content.list.remove', {})}
        onConfirmed={async () => {
          if (!removing) return;
          await contentApi.remove(server, kind, removing.file);
          addToast(t('content.list.removed', { name: displayName(removing) }), 'success');
          setRemoving(null);
          refresh();
          onChanged();
        }}
      >
        <Text size='sm'>{removing ? t('content.list.removeText', { file: removing.file }) : ''}</Text>
      </ConfirmationModal>
    </Stack>
  );
}
