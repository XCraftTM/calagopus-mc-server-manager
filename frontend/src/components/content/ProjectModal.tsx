import { faArrowUpRightFromSquare, faCheck, faDownload } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Button as LinkButton, Text } from '@mantine/core';
import { useQuery } from '@tanstack/react-query';
import { useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import Button from '@/elements/buttons/Button.tsx';
import Badge from '@/elements/data-display/Badge.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import Switch from '@/elements/input/Switch.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import { Modal } from '@/elements/modals/Modal.tsx';
import { contentApi, qk } from '../../lib/api.ts';
import { relativeTime, useServerUuid } from '../../lib/hooks.ts';
import type { ContentStore, ContentVersion } from '../../lib/types.ts';
import { useExtTranslations } from '../../translations.ts';
import { ContentIcon, compact, StoreBadge, useKind } from './common.tsx';
import { useInstaller } from './Installer.tsx';

const CHANNEL_COLOR: Record<string, string> = { release: 'green', beta: 'yellow', alpha: 'red' };

function versionRange(v: ContentVersion) {
  const g = v.game_versions;
  if (g.length === 0) return '';
  if (g.length <= 3) return g.join(', ');
  return `${g[0]} – ${g[g.length - 1]}`;
}

/** A project's page: description and every version, each installable on its own. */
export default function ProjectModal({
  store,
  id,
  onClose,
}: {
  store: ContentStore;
  id: string | null;
  onClose: () => void;
}) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const { kind } = useKind();
  const installer = useInstaller();
  const [all, setAll] = useState(false);
  const { data, isLoading, error } = useQuery({
    queryKey: qk(server, 'content', 'project', store, kind, id),
    queryFn: () => contentApi.project(server, store, kind, id!),
    enabled: !!id,
  });

  const p = data?.project;
  const versions = (data?.versions ?? []).filter((v) => all || v.compatible).slice(0, 60);
  return (
    <Modal opened={!!id} onClose={onClose} size='xl' title={p?.title ?? ''}>
      {isLoading ? (
        <Spinner.Centered />
      ) : error || !data || !p ? (
        <Alert color='red'>{error ? httpErrorToHuman(error) : ''}</Alert>
      ) : (
        <Stack>
          <Group wrap='nowrap' align='flex-start' gap='md'>
            <ContentIcon url={p.icon_url} size={64} />
            <Stack gap={4} className='min-w-0 flex-1'>
              <Group gap='xs'>
                <StoreBadge store={p.store} />
                {p.author && (
                  <Text size='sm' c='dimmed'>
                    {t('content.by', { author: p.author })}
                  </Text>
                )}
                <Text size='sm' c='dimmed'>
                  {t('content.downloads', { count: compact(p.downloads) })}
                </Text>
              </Group>
              <Text size='sm'>{p.description}</Text>
              <Group gap='xs'>
                <LinkButton
                  size='xs'
                  variant='default'
                  component='a'
                  href={p.url}
                  target='_blank'
                  rel='noreferrer'
                  leftSection={<FontAwesomeIcon icon={faArrowUpRightFromSquare} />}
                >
                  {t('content.openPage', {})}
                </LinkButton>
                {p.installed && (
                  <Badge color='green' tt='none' leftSection={<FontAwesomeIcon icon={faCheck} />}>
                    {p.installed.version
                      ? t('content.installedVersion', { version: p.installed.version })
                      : t('content.installedBadge', {})}
                  </Badge>
                )}
              </Group>
            </Stack>
          </Group>

          <Group justify='space-between'>
            <Text fw={600}>{t('content.versions', {})}</Text>
            <Switch
              size='xs'
              label={t('content.allVersions', {})}
              checked={all}
              onChange={(e) => setAll(e.currentTarget.checked)}
            />
          </Group>
          {versions.length === 0 && (
            <Text size='sm' c='dimmed'>
              {t('content.unsupported', {})}
            </Text>
          )}
          <Stack gap='xs'>
            {versions.map((v) => {
              const required = v.dependencies.filter((d) => d.kind === 'required');
              return (
                <div key={v.id} className={`mcm-version-row ${v.compatible ? '' : 'mcm-version-incompatible'}`}>
                  <Stack gap={2} className='min-w-0 flex-1'>
                    <Group gap={6}>
                      <Text fw={600} size='sm'>
                        {v.number}
                      </Text>
                      {v.name && v.name !== v.number && (
                        <Text size='sm' c='dimmed' truncate>
                          {v.name}
                        </Text>
                      )}
                      <Badge size='xs' variant='light' color={CHANNEL_COLOR[v.channel] ?? 'gray'}>
                        {v.channel}
                      </Badge>
                      {data.recommended === v.id && (
                        <Badge size='xs' color='green'>
                          {t('content.recommended', {})}
                        </Badge>
                      )}
                    </Group>
                    <Text size='xs' c='dimmed'>
                      {[v.loaders.join(', '), versionRange(v), v.date ? relativeTime(Date.parse(v.date)) : '']
                        .filter(Boolean)
                        .join(' · ')}
                    </Text>
                    {required.length > 0 && (
                      <Text size='xs' c='dimmed'>
                        {t('content.dependencies', {
                          list: required.map((d) => d.name ?? d.project_id).join(', '),
                        })}
                      </Text>
                    )}
                  </Stack>
                  {v.compatible && p.downloadable && !v.external_url ? (
                    <Button
                      size='xs'
                      variant={data.recommended === v.id ? 'filled' : 'default'}
                      leftSection={<FontAwesomeIcon icon={faDownload} />}
                      loading={installer.busy.has(p.id)}
                      onClick={async () => {
                        const ok = await installer.install({
                          store: p.store,
                          project_id: p.store === 'hangar' ? p.slug : p.id,
                          version_id: v.id,
                          replace: p.installed?.file || null,
                          title: p.title,
                        });
                        if (ok) onClose();
                      }}
                    >
                      {t('content.install', {})}
                    </Button>
                  ) : v.external_url ? (
                    <LinkButton
                      size='xs'
                      variant='default'
                      component='a'
                      href={v.external_url}
                      target='_blank'
                      rel='noreferrer'
                    >
                      {t('content.notDownloadable', {})}
                    </LinkButton>
                  ) : null}
                </div>
              );
            })}
          </Stack>
        </Stack>
      )}
    </Modal>
  );
}
