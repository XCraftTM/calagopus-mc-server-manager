import {
  faArrowLeft,
  faCircleArrowUp,
  faDownload,
  faFlask,
  faMagnifyingGlass,
  faSkull,
  faTriangleExclamation,
} from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Pagination, Progress, Text } from '@mantine/core';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useMemo, useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import Button from '@/elements/buttons/Button.tsx';
import Badge from '@/elements/data-display/Badge.tsx';
import Card from '@/elements/data-display/Card.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import Checkbox from '@/elements/input/Checkbox.tsx';
import Select from '@/elements/input/Select.tsx';
import Switch from '@/elements/input/Switch.tsx';
import TextInput from '@/elements/input/TextInput.tsx';
import Divider from '@/elements/layout/Divider.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import { Modal } from '@/elements/modals/Modal.tsx';
import Tooltip from '@/elements/overlays/Tooltip.tsx';
import { useServerCan } from '@/plugins/usePermissions.ts';
import { useToast } from '@/providers/ToastProvider.tsx';
import { qk, versionsApi } from '../lib/api.ts';
import { useServerUuid } from '../lib/hooks.ts';
import type { McjarsType, McjarsVersion } from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';

function TypeBadges({ type }: { type: McjarsType }) {
  const { t } = useExtTranslations();
  return (
    <>
      {type.experimental && (
        <Tooltip label={t('versions.experimental', {})}>
          <FontAwesomeIcon icon={faFlask} className='text-yellow-500' />
        </Tooltip>
      )}
      {type.deprecated && (
        <Tooltip label={t('versions.deprecated', {})}>
          <FontAwesomeIcon icon={faSkull} className='text-red-500' />
        </Tooltip>
      )}
    </>
  );
}

/** Installs a build of `version` (the newest stable one unless chosen). */
function InstallModal({
  type,
  typeMeta,
  version,
  preselect,
  onClose,
}: {
  type: string;
  typeMeta: McjarsType | undefined;
  version: string;
  preselect?: string;
  onClose: () => void;
}) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const client = useQueryClient();
  const { addToast } = useToast();
  const canDelete = useServerCan('files.delete');
  const { data, isLoading } = useQuery({
    queryKey: qk(server, 'version-builds', type, version),
    queryFn: () => versionsApi.builds(server, type, version),
  });
  const builds = data?.data ?? [];
  const [selected, setSelected] = useState<string | null>(preselect ?? null);
  const [eula, setEula] = useState(true);
  const [wipe, setWipe] = useState(false);
  const [wipeConfirmed, setWipeConfirmed] = useState(false);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (!selected && builds.length) setSelected((builds.find((b) => !b.experimental) ?? builds[0]).uuid);
  }, [builds]);
  const build = builds.find((b) => b.uuid === selected);
  const run = async () => {
    if (!build) return;
    setBusy(true);
    try {
      await versionsApi.install(server, { build: build.uuid, wipe, accept_eula: eula });
      addToast(t('versions.started', {}), 'success');
      client.invalidateQueries({ queryKey: qk(server, 'version-installed') });
      onClose();
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
    } finally {
      setBusy(false);
    }
  };
  return (
    <Modal
      className='mcm-root'
      opened
      onClose={onClose}
      title={t('versions.installTitle', { type: typeMeta?.name ?? type, version })}
      size='lg'
    >
      {isLoading ? (
        <Spinner.Centered />
      ) : (
        <Stack>
          {builds.length > 1 && (
            <Select
              label={t('versions.build', {})}
              searchable
              value={selected}
              onChange={setSelected}
              data={[
                {
                  group: t('versions.stable', {}),
                  items: builds.filter((b) => !b.experimental).map((b) => ({ value: b.uuid, label: b.name })),
                },
                {
                  group: t('versions.experimentalBuilds', {}),
                  items: builds.filter((b) => b.experimental).map((b) => ({ value: b.uuid, label: b.name })),
                },
              ].filter((g) => g.items.length)}
            />
          )}
          {build?.experimental && <Alert color='red'>{t('versions.experimentalWarning', {})}</Alert>}
          {build?.changes && build.changes.length > 0 && (
            <div className='mcm-version-changes'>
              <Text size='xs' fw={600} mb={4}>
                {t('versions.changes', { build: build.name })}
              </Text>
              <ul>
                {build.changes.slice(0, 15).map((c) => (
                  <li key={c}>
                    <Text size='xs'>{c}</Text>
                  </li>
                ))}
              </ul>
            </div>
          )}
          <Text size='sm' c='dimmed'>
            {t('versions.installHelp', {})}
          </Text>
          <Switch
            label={t('versions.acceptEula', {})}
            description={t('versions.acceptEulaHelp', {})}
            checked={eula}
            onChange={(e) => setEula(e.currentTarget.checked)}
          />
          {canDelete && (
            <Switch
              label={t('versions.wipe', {})}
              description={t('versions.wipeHelp', {})}
              color='red'
              checked={wipe}
              onChange={(e) => {
                setWipe(e.currentTarget.checked);
                setWipeConfirmed(false);
              }}
            />
          )}
          {wipe && (
            <Alert color='red' icon={<FontAwesomeIcon icon={faTriangleExclamation} />}>
              <Checkbox
                label={t('versions.wipeConfirm', {})}
                checked={wipeConfirmed}
                onChange={(e) => setWipeConfirmed(e.currentTarget.checked)}
              />
            </Alert>
          )}
          <Group gap='xs'>
            <Button
              color={wipe ? 'red' : undefined}
              leftSection={<FontAwesomeIcon icon={faDownload} />}
              loading={busy}
              disabled={!build || (wipe && !wipeConfirmed)}
              onClick={() => void run()}
            >
              {t('versions.install', {})}
            </Button>
            <Button variant='default' onClick={onClose}>
              {t('common.cancel', {})}
            </Button>
          </Group>
        </Stack>
      )}
    </Modal>
  );
}

function VersionList({
  type,
  typeMeta,
  installedVersion,
  onBack,
  onPick,
}: {
  type: string;
  typeMeta: McjarsType | undefined;
  installedVersion: string | null;
  onBack: () => void;
  onPick: (v: McjarsVersion) => void;
}) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const [page, setPage] = useState(1);
  const [search, setSearch] = useState('');
  const [query, setQuery] = useState('');
  useEffect(() => {
    const id = setTimeout(() => {
      setQuery(search.trim());
      setPage(1);
    }, 300);
    return () => clearTimeout(id);
  }, [search]);
  const { data, isLoading, error } = useQuery({
    queryKey: qk(server, 'versions', type, page, query),
    queryFn: () => versionsApi.versions(server, type, page, query),
  });
  const pages = data ? Math.max(1, Math.ceil(data.total / data.per_page)) : 1;
  return (
    <Stack>
      <Group gap='sm' wrap='nowrap'>
        <Button variant='default' leftSection={<FontAwesomeIcon icon={faArrowLeft} />} onClick={onBack}>
          {t('versions.back', {})}
        </Button>
        <TextInput
          className='flex-1'
          leftSection={<FontAwesomeIcon icon={faMagnifyingGlass} />}
          placeholder={t('versions.search', {})}
          value={search}
          onChange={(e) => setSearch(e.currentTarget.value)}
        />
      </Group>
      <Group gap='sm'>
        {typeMeta && <img src={typeMeta.icon} alt='' width={28} height={28} className='rounded' />}
        <Text fw={700} size='lg'>
          {typeMeta?.name ?? type}
        </Text>
        {typeMeta && <TypeBadges type={typeMeta} />}
      </Group>
      {isLoading && <Spinner.Centered />}
      {error && <Alert color='red'>{httpErrorToHuman(error)}</Alert>}
      <div className='mcm-version-grid'>
        {data?.data.map((v) => (
          <Card
            key={v.id}
            withBorder
            className={`mcm-version-card ${installedVersion === v.id ? 'mcm-version-card-installed' : ''}`}
            onClick={() => onPick(v)}
          >
            <Group justify='space-between' wrap='nowrap'>
              <div className='min-w-0'>
                <Text fw={700} size='lg' truncate>
                  {v.id}
                </Text>
                <Text size='sm' c='dimmed'>
                  {t('versions.buildsJava', { builds: String(v.builds), java: String(v.java) })}
                </Text>
              </div>
              <Stack gap={4} align='flex-end'>
                <Badge size='sm' variant='light' color={v.type === 'RELEASE' ? 'blue' : 'yellow'}>
                  {v.type === 'RELEASE' ? t('versions.release', {}) : t('versions.snapshot', {})}
                </Badge>
                {installedVersion === v.id && (
                  <Badge size='sm' color='green'>
                    {t('versions.installed', {})}
                  </Badge>
                )}
              </Stack>
            </Group>
          </Card>
        ))}
      </div>
      {pages > 1 && <Pagination value={page} onChange={setPage} total={pages} size='sm' />}
    </Stack>
  );
}

/**
 * The server software and Minecraft version: what runs now (and if a newer build exists), every
 * software mcjars.app knows, their versions and builds, and installing one.
 */
export default function ServerVersion() {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const client = useQueryClient();
  const {
    data: types,
    isLoading,
    error,
  } = useQuery({
    queryKey: qk(server, 'version-types'),
    queryFn: () => versionsApi.types(server),
    staleTime: 3600_000,
  });
  const { data: state } = useQuery({
    queryKey: qk(server, 'version-installed'),
    queryFn: () => versionsApi.installed(server),
    refetchInterval: (q) => (q.state.data?.job && !q.state.data.job.finished ? 1500 : false),
  });
  const [type, setType] = useState<string | null>(null);
  const [install, setInstall] = useState<{ type: string; version: string; preselect?: string } | null>(null);

  const all = useMemo(() => Object.assign({}, ...Object.values(types ?? {})) as Record<string, McjarsType>, [types]);
  const installed = state?.installed ?? null;
  const installedType = installed ? all[installed.build.type] : undefined;
  const installedVersion = installed?.build.version_id ?? installed?.build.project_version_id ?? null;
  const outdated = !!installed && installed.build.uuid !== installed.latest.uuid;
  const job = state?.job;
  const running = !!job && !job.finished;

  useEffect(() => {
    if (job?.finished) {
      client.invalidateQueries({ queryKey: qk(server, 'overview') });
      client.invalidateQueries({ queryKey: qk(server, 'version-installed') });
    }
  }, [job?.finished]);

  if (isLoading) return <Spinner.Centered />;
  if (error || !types) return <Alert color='red'>{httpErrorToHuman(error)}</Alert>;

  return (
    <Stack>
      {install && (
        <InstallModal
          type={install.type}
          typeMeta={all[install.type]}
          version={install.version}
          preselect={install.preselect}
          onClose={() => setInstall(null)}
        />
      )}
      {job && (running || (job.finished && Date.now() - job.finished < 10 * 60_000)) && (
        <Alert
          color={job.step === 'failed' ? 'red' : job.step === 'done' ? 'green' : 'blue'}
          title={t('versions.jobTitle', {
            name: `${all[job.software]?.name ?? job.software} ${job.version} ${job.build}`,
          })}
        >
          <Stack gap={6}>
            <Text size='sm'>
              {job.step === 'failed'
                ? (job.error ?? '')
                : t(`versions.steps.${job.step}`, { done: String(job.done), total: String(job.total) })}
            </Text>
            {running && <Progress value={job.total ? (job.done / job.total) * 100 : 5} animated />}
            {job.step === 'done' && job.changed.length > 0 && (
              <Text size='xs' c='dimmed'>
                {t('versions.changed', { list: job.changed.map((c) => c.replace(/^(egg|image):/, '')).join(', ') })}
              </Text>
            )}
          </Stack>
        </Alert>
      )}
      {installed && (
        <Card withBorder className={outdated ? 'mcm-version-current mcm-version-outdated' : 'mcm-version-current'}>
          <Group wrap='nowrap' align='flex-start'>
            {installedType && <img src={installedType.icon} alt='' width={64} height={64} className='rounded' />}
            <Stack gap={2} className='min-w-0 flex-1'>
              <Group gap={6}>
                <Text fw={700} size='xl'>
                  {t('versions.running', { type: installedType?.name ?? installed.build.type })}
                </Text>
                {installedType && <TypeBadges type={installedType} />}
              </Group>
              <Text>
                {t('versions.runningVersion', { version: installedVersion ?? '?', build: installed.build.name })}
              </Text>
              {outdated && (
                <Group gap='xs' mt={4}>
                  <Text size='sm' c='yellow'>
                    <FontAwesomeIcon icon={faCircleArrowUp} /> {t('versions.newer', { build: installed.latest.name })}
                  </Text>
                  <Button
                    size='xs'
                    variant='light'
                    color='yellow'
                    disabled={running}
                    onClick={() =>
                      setInstall({
                        type: installed.build.type,
                        version: installedVersion ?? '',
                        preselect: installed.latest.uuid,
                      })
                    }
                  >
                    {t('versions.update', {})}
                  </Button>
                </Group>
              )}
            </Stack>
          </Group>
        </Card>
      )}
      {type ? (
        <VersionList
          type={type}
          typeMeta={all[type]}
          installedVersion={installed?.build.type === type ? installedVersion : null}
          onBack={() => setType(null)}
          onPick={(v) => setInstall({ type, version: v.id })}
        />
      ) : (
        Object.entries(types).map(([category, list]) => (
          <div key={category}>
            <Divider
              label={t(`versions.categories.${category}` as 'versions.categories.recommended', {})}
              labelPosition='left'
              my='xs'
            />
            <div className='mcm-version-grid'>
              {Object.entries(list).map(([id, tp]) => (
                <Card
                  key={id}
                  withBorder
                  className={`mcm-version-card ${installed?.build.type === id ? 'mcm-version-card-installed' : ''}`}
                  onClick={() => setType(id)}
                >
                  <Group wrap='nowrap' align='flex-start'>
                    <img src={tp.icon} alt='' width={48} height={48} className='rounded' />
                    <div className='min-w-0'>
                      <Group gap={6} wrap='nowrap'>
                        <Text fw={700} size='lg' truncate>
                          {tp.name}
                        </Text>
                        <TypeBadges type={tp} />
                      </Group>
                      <Text size='sm' c='dimmed' lineClamp={2}>
                        {tp.description}
                      </Text>
                      <Text size='sm' c='dimmed'>
                        {tp.versions.minecraft > 0
                          ? t('versions.countMinecraft', {
                              count: String(tp.versions.minecraft),
                              builds: String(tp.builds),
                            })
                          : t('versions.countProject', {
                              count: String(tp.versions.project),
                              builds: String(tp.builds),
                            })}
                      </Text>
                    </div>
                  </Group>
                </Card>
              ))}
            </div>
          </div>
        ))
      )}
    </Stack>
  );
}
