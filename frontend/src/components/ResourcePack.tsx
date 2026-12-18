import {
  faCircleCheck,
  faCircleXmark,
  faCloudArrowUp,
  faFloppyDisk,
  faImage,
  faRotate,
  faTrash,
  faUpload,
} from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Progress, Text } from '@mantine/core';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useRef, useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import sendPowerAction from '@/api/server/sendPowerAction.ts';
import Button from '@/elements/buttons/Button.tsx';
import Badge from '@/elements/data-display/Badge.tsx';
import TitleCard from '@/elements/data-display/TitleCard.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import Select from '@/elements/input/Select.tsx';
import Switch from '@/elements/input/Switch.tsx';
import TextInput from '@/elements/input/TextInput.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import Code from '@/elements/typography/Code.tsx';
import { useServerCan } from '@/plugins/usePermissions.ts';
import { useToast } from '@/providers/ToastProvider.tsx';
import { api, qk } from '../lib/api.ts';
import { useServerUuid } from '../lib/hooks.ts';
import type { ServerPack } from '../lib/types.ts';
import { uploadToServer } from '../lib/upload.ts';
import { useExtTranslations } from '../translations.ts';
import McText from './McText.tsx';
import { formatBytes } from './WorldTransfer.tsx';

/**
 * The server resource pack: what players get (icon, description, size, SHA-1 check), the
 * `server.properties` settings, and hosting a pack from the server's files in the panel.
 */
/** The form's values from the saved settings (the prompt is stored as a text component: a JSON string shows as its text). */
function formFrom(data: ServerPack) {
  let prompt = data.prompt;
  try {
    const v = JSON.parse(prompt);
    if (typeof v === 'string') prompt = v;
  } catch {
    // not JSON
  }
  return { url: data.url, sha1: data.sha1, required: data.required, prompt };
}

export default function ResourcePack() {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const client = useQueryClient();
  const { addToast } = useToast();
  const canRestart = useServerCan('control.restart');
  const canUpload = useServerCan('files.create');
  const canReadFiles = useServerCan('files.read-content');
  const key = qk(server, 'resource-pack');
  const { data, isLoading, error } = useQuery({
    queryKey: key,
    queryFn: () => api.resourcePack(server),
  });
  const [form, setForm] = useState({ url: '', sha1: '', required: false, prompt: '' });
  const [saving, setSaving] = useState(false);
  const [restart, setRestart] = useState(false);
  const [stale, setStale] = useState(false);
  const [file, setFile] = useState<string | null>(null);
  const [hosting, setHosting] = useState(false);
  const [progress, setProgress] = useState<number | null>(null);
  const input = useRef<HTMLInputElement>(null);
  const loadedBase = useRef<{ form: ReturnType<typeof formFrom>; sig: string } | null>(null);

  const saved = loadedBase.current?.form ?? (data ? formFrom(data) : form);
  const dirty =
    loadedBase.current !== null &&
    (form.url !== saved.url ||
      form.sha1 !== saved.sha1 ||
      form.required !== saved.required ||
      form.prompt !== saved.prompt);
  const dirtyRef = useRef(false);
  dirtyRef.current = dirty;

  useEffect(() => {
    if (!data) return;
    if (!file && data.files.length) setFile(data.files[0].path);
    const next = formFrom(data);
    const sig = JSON.stringify(next);
    if (loadedBase.current !== null && dirtyRef.current) {
      if (sig !== loadedBase.current.sig) setStale(true);
      return;
    }
    loadedBase.current = { form: next, sig };
    setForm(next);
    setStale(false);
  }, [data]);

  if (isLoading) return <Spinner.Centered />;
  if (error || !data) return <Alert color='red'>{httpErrorToHuman(error)}</Alert>;

  const reloadFromServer = () => {
    const next = formFrom(data);
    loadedBase.current = { form: next, sig: JSON.stringify(next) };
    setForm(next);
    setStale(false);
  };
  const done = async (needsRestart: boolean) => {
    setRestart(needsRestart);
    loadedBase.current = null;
    setStale(false);
    await client.invalidateQueries({ queryKey: key });
    client.invalidateQueries({ queryKey: qk(server, 'overview') });
  };
  const save = async () => {
    setSaving(true);
    try {
      const r = await api.setResourcePack(server, form);
      addToast(t('content.pack.saved', {}), 'success');
      await done(r.restart);
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
    } finally {
      setSaving(false);
    }
  };
  const host = async (path: string) => {
    setHosting(true);
    try {
      const r = await api.hostResourcePack(server, path);
      addToast(t('content.pack.hosted', {}), 'success');
      await done(r.restart);
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
    } finally {
      setHosting(false);
    }
  };
  const p = data.preview;

  return (
    <Stack>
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
      {restart && (
        <Alert color='yellow' title={t('quick.restartTitle', {})}>
          <Stack gap='xs'>
            <Text size='sm'>{t('content.pack.restart', {})}</Text>
            {canRestart && (
              <Button
                className='w-fit!'
                color='yellow'
                leftSection={<FontAwesomeIcon icon={faRotate} />}
                onClick={() => {
                  sendPowerAction(server, 'restart')
                    .then(() => setRestart(false))
                    .catch((e) => addToast(httpErrorToHuman(e), 'error'));
                }}
              >
                {t('quick.restartNow', {})}
              </Button>
            )}
          </Stack>
        </Alert>
      )}
      <div className='grid grid-cols-1 xl:grid-cols-2 gap-4 items-start'>
        {/* left: what players get and hosting; right: the settings */}
        <Stack>
          <TitleCard title={t('content.pack.current', {})} icon={<FontAwesomeIcon icon={faImage} />}>
            {!data.url ? (
              <Text size='sm' c='dimmed'>
                {t('content.pack.none', {})}
              </Text>
            ) : p ? (
              <Stack gap='sm'>
                <Group wrap='nowrap' align='flex-start'>
                  <span className='mcm-server-icon'>
                    {p.has_icon ? (
                      <img src={api.resourcePackIconUrl(server, p.sha1)} alt='' width={64} height={64} />
                    ) : (
                      <FontAwesomeIcon icon={faImage} />
                    )}
                  </span>
                  <div className='mcm-motd-preview min-w-0 flex-1'>
                    <McText component={p.description || ''} scale={2} />
                  </div>
                </Group>
                <Group gap='xs'>
                  <Badge variant='light'>{formatBytes(p.size)}</Badge>
                  {p.format !== null && (
                    <Badge variant='light'>{t('content.pack.format', { format: String(p.format) })}</Badge>
                  )}
                  {p.sha1_matches === true && (
                    <Badge color='green' leftSection={<FontAwesomeIcon icon={faCircleCheck} />}>
                      {t('content.pack.sha1Ok', {})}
                    </Badge>
                  )}
                  {p.sha1_matches === false && (
                    <Badge color='red' leftSection={<FontAwesomeIcon icon={faCircleXmark} />}>
                      {t('content.pack.sha1Bad', {})}
                    </Badge>
                  )}
                  {data.hosted_url === data.url && <Badge color='blue'>{t('content.pack.hostedBadge', {})}</Badge>}
                </Group>
                {p.sha1_matches === false && (
                  <Alert color='red' className='break-all'>
                    {t('content.pack.sha1BadHelp', { sha1: p.sha1 })}
                  </Alert>
                )}
                {p.sha1_matches === null && (
                  <Group gap='xs'>
                    <Text size='xs' c='dimmed'>
                      {t('content.pack.noSha1', {})}
                    </Text>
                    <Button size='compact-xs' variant='light' onClick={() => setForm({ ...form, sha1: p.sha1 })}>
                      {t('content.pack.useSha1', {})}
                    </Button>
                  </Group>
                )}
              </Stack>
            ) : (
              <Alert color='yellow' className='break-all'>
                {data.preview_error ?? t('content.pack.noPreview', {})}
              </Alert>
            )}
          </TitleCard>
          <TitleCard title={t('content.pack.hostTitle', {})} icon={<FontAwesomeIcon icon={faCloudArrowUp} />}>
            {!data.hosting_allowed ? (
              <Text size='sm' c='dimmed'>
                {t('content.pack.hostingOff', {})}
              </Text>
            ) : (
              <Stack>
                <Text size='sm' c='dimmed'>
                  {t('content.pack.hostHelp', {})}
                </Text>
                {data.files.length > 0 && (
                  <Group gap='xs' align='flex-end'>
                    <Select
                      className='flex-1 min-w-[14rem]'
                      label={t('content.pack.file', {})}
                      value={file}
                      onChange={setFile}
                      data={data.files.map((f) => ({ value: f.path, label: `${f.path} (${formatBytes(f.size)})` }))}
                    />
                    <Button
                      leftSection={<FontAwesomeIcon icon={faCloudArrowUp} />}
                      disabled={!file || !canReadFiles}
                      loading={hosting}
                      onClick={() => {
                        if (file) void host(file);
                      }}
                    >
                      {t('content.pack.host', {})}
                    </Button>
                  </Group>
                )}
                <Group gap='xs'>
                  <Button
                    variant='light'
                    leftSection={<FontAwesomeIcon icon={faUpload} />}
                    disabled={!canUpload || !canReadFiles || progress !== null}
                    onClick={() => input.current?.click()}
                  >
                    {t('content.pack.upload', {})}
                  </Button>
                  {data.hosted_url && (
                    <Button
                      variant='default'
                      color='red'
                      leftSection={<FontAwesomeIcon icon={faTrash} />}
                      onClick={async () => {
                        try {
                          await api.unhostResourcePack(server);
                          addToast(t('content.pack.unhosted', {}), 'success');
                          await done(data.running);
                        } catch (e) {
                          addToast(httpErrorToHuman(e), 'error');
                        }
                      }}
                    >
                      {t('content.pack.unhost', {})}
                    </Button>
                  )}
                </Group>
                {progress !== null && <Progress value={progress} animated={progress >= 100} />}
                {data.hosted_url && (
                  <Text size='xs' c='dimmed' className='break-all'>
                    {t('content.pack.hostedAt', {})} <Code>{data.hosted_url}</Code>
                  </Text>
                )}
                <input
                  ref={input}
                  type='file'
                  accept='.zip'
                  hidden
                  onChange={async (e) => {
                    const f = e.currentTarget.files?.[0];
                    e.currentTarget.value = '';
                    if (!f) return;
                    setProgress(0);
                    try {
                      const directory = await api.resourcePackUploadTarget(server);
                      const name = await uploadToServer(
                        server,
                        directory,
                        f,
                        setProgress,
                        new AbortController().signal,
                      );
                      setProgress(100);
                      await host(`${directory}/${name}`);
                    } catch (err) {
                      addToast(httpErrorToHuman(err), 'error');
                    } finally {
                      setProgress(null);
                    }
                  }}
                />
              </Stack>
            )}
          </TitleCard>
        </Stack>
        <TitleCard title={t('content.pack.settings', {})} icon={<FontAwesomeIcon icon={faFloppyDisk} />}>
          <Stack>
            <TextInput
              label={t('content.pack.url', {})}
              description={t('content.pack.urlHelp', {})}
              value={form.url}
              onChange={(e) => setForm({ ...form, url: e.currentTarget.value.trim() })}
            />
            <TextInput
              label='SHA-1'
              description={t('content.pack.sha1Help', {})}
              value={form.sha1}
              maxLength={40}
              ff='monospace'
              onChange={(e) => setForm({ ...form, sha1: e.currentTarget.value.trim() })}
            />
            <Switch
              label={t('content.pack.required', {})}
              description={t('content.pack.requiredHelp', {})}
              checked={form.required}
              onChange={(e) => setForm({ ...form, required: e.currentTarget.checked })}
            />
            <TextInput
              label={t('content.pack.prompt', {})}
              description={t('content.pack.promptHelp', {})}
              value={form.prompt}
              maxLength={500}
              onChange={(e) => setForm({ ...form, prompt: e.currentTarget.value })}
            />
            <Group gap='xs'>
              <Button
                leftSection={<FontAwesomeIcon icon={faFloppyDisk} />}
                disabled={!dirty}
                loading={saving}
                onClick={() => void save()}
              >
                {t('common.save', {})}
              </Button>
              <Button variant='default' disabled={!dirty || saving} onClick={reloadFromServer}>
                {t('common.reset', {})}
              </Button>
            </Group>
          </Stack>
        </TitleCard>
      </div>
    </Stack>
  );
}
