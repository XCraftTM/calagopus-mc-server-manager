import {
  faArrowDown,
  faArrowUp,
  faCopy,
  faEarthEurope,
  faFloppyDisk,
  faGamepad,
  faGaugeHigh,
  faGears,
  faImage,
  faPlug,
  faPlus,
  faRotate,
  faServer,
  faSignal,
  faSliders,
  faTrash,
  faUserShield,
  faXmark,
  type IconDefinition,
} from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text, Textarea } from '@mantine/core';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Children, useEffect, useRef, useState } from 'react';
import { useSearchParams } from 'react-router';
import { httpErrorToHuman } from '@/api/axios.ts';
import sendPowerAction from '@/api/server/sendPowerAction.ts';
import ActionIcon from '@/elements/buttons/ActionIcon.tsx';
import Button from '@/elements/buttons/Button.tsx';
import ServerContentContainer from '@/elements/containers/ServerContentContainer.tsx';
import Badge from '@/elements/data-display/Badge.tsx';
import TitleCard from '@/elements/data-display/TitleCard.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import Select from '@/elements/input/Select.tsx';
import Switch from '@/elements/input/Switch.tsx';
import TextInput from '@/elements/input/TextInput.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import Tabs from '@/elements/layout/Tabs.tsx';
import Tooltip from '@/elements/overlays/Tooltip.tsx';
import Code from '@/elements/typography/Code.tsx';
import { useKeyboardShortcut } from '@/plugins/quick-actions/useKeyboardShortcuts.ts';
import { useServerCan } from '@/plugins/usePermissions.ts';
import { usePageBreakpoint } from '@/plugins/viewport/usePageBreakpoint.ts';
import { useToast } from '@/providers/ToastProvider.tsx';
import McText from '../components/McText.tsx';
import MotdPreview from '../components/MotdPreview.tsx';
import NumberInput from '../components/NumberField.tsx';
import PluginBanner from '../components/PluginBanner.tsx';
import ResourcePack from '../components/ResourcePack.tsx';
import ServerIcon from '../components/ServerIcon.tsx';
import { api, getAssetVersion, qk } from '../lib/api.ts';
import { parseFormatted } from '../lib/format.ts';
import { useLangFns } from '../lib/gameData.ts';
import { formatDuration, useCan, useOverview, usePlayers, useServerUuid } from '../lib/hooks.ts';
import { useLiveStream } from '../lib/stream.ts';
import type { BackendServer, SettingKind, TextComponent } from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';

function Row({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <Group justify='space-between' wrap='nowrap' gap='md'>
      <Text size='sm' c='dimmed'>
        {label}
      </Text>
      <Text component='div' size='sm' ta='right' className='break-all'>
        {children}
      </Text>
    </Group>
  );
}

const bytes = (n?: number) => (n === undefined ? '—' : `${(n / 1024 / 1024).toFixed(0)} MiB`);

/**
 * Fields side by side line up when their explanation goes below them (like the switches'): above, a longer
 * one pushed its field further down than its neighbour's.
 */
const FIELD_ORDER: ('label' | 'input' | 'description' | 'error')[] = ['label', 'input', 'description', 'error'];

function SettingInput({
  name: plainName,
  setting,
  value,
  onChange,
  proxy,
  live,
  motdPreview,
}: {
  name: string;
  setting: { key: string; kind: SettingKind };
  value: string;
  onChange: (v: string) => void;
  /** Velocity: the MOTD is MiniMessage */
  proxy?: boolean;
  /** while the server runs: whether a change applies at once (else after a restart) */
  live?: boolean | null;
  /** the server list preview under the MOTD */
  motdPreview?: (motd: TextComponent) => React.ReactNode;
}) {
  const { t } = useExtTranslations();
  const kind = setting.kind;
  const known = t(`quick.descriptions.${setting.key.replace(/[^a-z0-9]/gi, '_')}` as 'quick.descriptions.motd', {});
  const description = known.startsWith('quick.descriptions.') ? setting.key : known;
  const name =
    live === false ? (
      <span className='inline-flex items-center gap-2'>
        {plainName}
        <Tooltip label={t('quick.afterRestartHelp', {})}>
          <Badge size='xs' variant='light' color='gray'>
            {t('quick.afterRestart', {})}
          </Badge>
        </Tooltip>
      </span>
    ) : (
      plainName
    );
  switch (kind.type) {
    case 'bool':
      return (
        <Switch
          label={name}
          description={description}
          checked={value === 'true'}
          onChange={(e) => onChange(String(e.currentTarget.checked))}
        />
      );
    case 'int':
      return (
        <NumberInput
          label={name}
          description={description}
          inputWrapperOrder={FIELD_ORDER}
          min={kind.min}
          max={kind.max}
          value={value === '' ? '' : Number(value)}
          onChange={(v) => onChange(v === '' ? '' : String(Math.round(Number(v))))}
        />
      );
    case 'choice':
      return (
        <Select
          label={name}
          description={description}
          inputWrapperOrder={FIELD_ORDER}
          value={value}
          onChange={(v) => v && onChange(v)}
          data={kind.options.map((o) => ({
            value: o,
            label:
              setting.key === 'gamemode'
                ? t(`gamemode.${o}` as 'gamemode.survival', {})
                : t(`quick.choices.${o}` as 'quick.choices.easy', {}),
          }))}
        />
      );
    case 'text':
      if (proxy && setting.key === 'motd')
        return (
          <Stack gap={4}>
            <Textarea
              label={name}
              description={description}
              autosize
              minRows={1}
              maxRows={3}
              maxLength={kind.max}
              value={value}
              onChange={(e) => onChange(e.currentTarget.value)}
            />
            <Text size='xs' c='dimmed'>
              {t('quick.proxy.motdHint', {})}
            </Text>
            {motdPreview?.(parseFormatted(value, { miniMessage: true }))}
          </Stack>
        );
      return (
        <Stack gap={4}>
          <Textarea
            label={name}
            description={description}
            autosize
            minRows={1}
            maxRows={2}
            maxLength={kind.max}
            value={setting.key === 'motd' ? value.replace(/§/g, '&') : value}
            onChange={(e) =>
              onChange(
                setting.key === 'motd'
                  ? // the MOTD keeps legacy codes: typed as &, stored as §
                    e.currentTarget.value.replace(/&([0-9a-fk-or])/gi, '§$1')
                  : e.currentTarget.value,
              )
            }
          />
          {setting.key === 'motd' && (
            <>
              {/* the hint belongs to the field, above the preview and its font switch */}
              <Text size='xs' c='dimmed'>
                {t('format.hint', {})}
              </Text>
              {motdPreview?.(value)}
            </>
          )}
        </Stack>
      );
  }
}

/** Velocity's backend servers and the order players are sent to them. */
function BackendServers({
  servers,
  order,
  onServers,
  onOrder,
}: {
  servers: BackendServer[];
  order: string[];
  onServers: (s: BackendServer[]) => void;
  onOrder: (o: string[]) => void;
}) {
  const { t } = useExtTranslations();
  const move = (i: number, d: number) => {
    const next = [...order];
    const [x] = next.splice(i, 1);
    next.splice(i + d, 0, x);
    onOrder(next);
  };
  const names = servers.map((s) => s.name).filter(Boolean);
  return (
    <Stack>
      <Stack gap='xs'>
        {servers.map((s, i) => (
          <Group key={i} gap='xs' wrap='nowrap' align='flex-end'>
            <TextInput
              className='flex-1'
              label={i === 0 ? t('quick.proxy.name', {}) : undefined}
              value={s.name}
              maxLength={64}
              onChange={(e) => {
                const name = e.currentTarget.value.replace(/[^A-Za-z0-9_-]/g, '');
                onServers(servers.map((x, j) => (j === i ? { ...x, name } : x)));
                // keep the connection order pointing at the renamed server
                if (order.includes(s.name)) onOrder(order.map((o) => (o === s.name ? name : o)));
              }}
            />
            <TextInput
              className='flex-[2]'
              label={i === 0 ? t('quick.proxy.address', {}) : undefined}
              placeholder='127.0.0.1:25566'
              value={s.address}
              maxLength={255}
              onChange={(e) => {
                const address = e.currentTarget.value.replace(/\s/g, '');
                onServers(servers.map((x, j) => (j === i ? { ...x, address } : x)));
              }}
            />
            <ActionIcon
              variant='subtle'
              color='red'
              size='lg'
              aria-label={t('common.remove', {})}
              onClick={() => {
                onServers(servers.filter((_, j) => j !== i));
                onOrder(order.filter((o) => o !== s.name));
              }}
            >
              <FontAwesomeIcon icon={faTrash} />
            </ActionIcon>
          </Group>
        ))}
        <Button
          className='w-fit!'
          variant='default'
          leftSection={<FontAwesomeIcon icon={faPlus} />}
          onClick={() => onServers([...servers, { name: '', address: '' }])}
        >
          {t('quick.proxy.addServer', {})}
        </Button>
      </Stack>
      <Stack gap='xs'>
        <Text size='sm' fw={600}>
          {t('quick.proxy.tryOrder', {})}
        </Text>
        <Text size='xs' c='dimmed'>
          {t('quick.proxy.tryHelp', {})}
        </Text>
        {order.map((name, i) => (
          <Group key={name} gap='xs' wrap='nowrap'>
            <Badge variant='light' className='min-w-8'>
              {i + 1}
            </Badge>
            <Text size='sm' className='flex-1'>
              {name}
            </Text>
            <ActionIcon variant='subtle' disabled={i === 0} onClick={() => move(i, -1)} aria-label='up'>
              <FontAwesomeIcon icon={faArrowUp} />
            </ActionIcon>
            <ActionIcon variant='subtle' disabled={i === order.length - 1} onClick={() => move(i, 1)} aria-label='down'>
              <FontAwesomeIcon icon={faArrowDown} />
            </ActionIcon>
            <ActionIcon
              variant='subtle'
              color='red'
              onClick={() => onOrder(order.filter((o) => o !== name))}
              aria-label={t('common.remove', {})}
            >
              <FontAwesomeIcon icon={faXmark} />
            </ActionIcon>
          </Group>
        ))}
        {names.some((n) => !order.includes(n)) && (
          <Select
            className='max-w-xs'
            placeholder={t('quick.proxy.addToOrder', {})}
            value={null}
            onChange={(v) => v && onOrder([...order, v])}
            data={names.filter((n) => !order.includes(n))}
          />
        )}
      </Stack>
    </Stack>
  );
}

/** server.properties keys and game rules people change most, applied live where the game can. */
type SectionId = 'general' | 'gameplay' | 'world' | 'access' | 'performance' | 'ping' | 'advanced';

/**
 * Cards in two columns on wide screens, each column stacked on its own: in a grid a short card left a gap
 * below it when its neighbour was taller. Cards alternate left and right, in order.
 */
/** What the server's TPS values average over, by how many it reports (Paper: 3, some forks add the last 5 s). */
const TPS_WINDOWS: Record<number, string[]> = {
  3: ['1 min', '5 min', '15 min'],
  4: ['5 s', '1 min', '5 min', '15 min'],
};

function TwoColumns({ children }: { children: React.ReactNode }) {
  const wide = usePageBreakpoint('xl');
  const cards = Children.toArray(children).filter(Boolean);
  if (!wide) return <Stack>{cards}</Stack>;
  return (
    <div className='grid grid-cols-2 gap-4 items-start'>
      <Stack>{cards.filter((_, i) => i % 2 === 0)}</Stack>
      <Stack>{cards.filter((_, i) => i % 2 === 1)}</Stack>
    </div>
  );
}

const SECTION_ICONS: Record<SectionId, IconDefinition> = {
  general: faSliders,
  gameplay: faGamepad,
  world: faEarthEurope,
  access: faUserShield,
  performance: faGaugeHigh,
  ping: faSignal,
  advanced: faGears,
};

/** Which card a setting goes in (server.properties, velocity.toml and BungeeCord's config.yml keys). */
function sectionOf(key: string, proxy: boolean): SectionId {
  const k = key.replace(/^listeners\./, '');
  if (/^(motd|max-players|show-max-players|max_players|player_limit)$/.test(k)) return 'general';
  if (proxy) {
    if (
      /^(online-mode|online_mode|force-key-authentication|enforce_secure_profile|prevent|player-info-forwarding|ip_forward|kick-existing|force_default)/.test(
        k,
      )
    )
      return 'access';
    if (/ping|query|sample-players/.test(k)) return 'ping';
    return 'advanced';
  }
  if (/^(difficulty|gamemode|force-gamemode|hardcore|pvp|allow-flight|enable-command-block)$/.test(k))
    return 'gameplay';
  if (/^(allow-nether|spawn-|generate-structures|level-)/.test(k)) return 'world';
  if (/^(white-list|enforce-whitelist|online-mode|player-idle-timeout|enforce-secure-profile)$/.test(k))
    return 'access';
  if (/distance|^network-|^entity-/.test(k)) return 'performance';
  return 'advanced';
}

const SECTION_ORDER: SectionId[] = ['general', 'gameplay', 'world', 'access', 'performance', 'ping', 'advanced'];

function sections(keys: string[], proxy: boolean) {
  return SECTION_ORDER.map((id) => ({ id, keys: keys.filter((k) => sectionOf(k, proxy) === id) })).filter(
    (s) => s.keys.length > 0,
  );
}

function SettingsForm({ icon, online, usesPacks }: { icon: boolean; online: number; usesPacks: boolean }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const client = useQueryClient();
  const { addToast } = useToast();
  const canRestart = useServerCan('control.restart');
  const key = qk(server, 'quick-settings');
  const { data, isLoading, error } = useQuery({ queryKey: key, queryFn: () => api.quickSettings(server) });
  const [props, setProps] = useState<Record<string, string>>({});
  const [servers, setServers] = useState<BackendServer[]>([]);
  const [order, setOrder] = useState<string[]>([]);
  const [saving, setSaving] = useState(false);
  const [restart, setRestart] = useState<string[]>([]);
  const [iconVersion, setIconVersion] = useState(() => Date.now());
  const [stale, setStale] = useState(false);
  const loadedBase = useRef<{
    props: Record<string, string>;
    servers: BackendServer[];
    order: string[];
    sig: string;
  } | null>(null);
  const saveRef = useRef<() => Promise<void>>(async () => undefined);

  const baseProps = loadedBase.current?.props ?? {};
  const changedProps = Object.fromEntries(
    (data?.properties ?? [])
      .filter((p) => props[p.key] !== undefined && props[p.key] !== (baseProps[p.key] ?? p.value))
      .map((p) => [p.key, props[p.key]]),
  );
  const serversChanged =
    !!data?.proxy &&
    loadedBase.current !== null &&
    (JSON.stringify(servers) !== JSON.stringify(loadedBase.current.servers) ||
      JSON.stringify(order) !== JSON.stringify(loadedBase.current.order));
  const dirty = Object.keys(changedProps).length > 0 || serversChanged;
  const dirtyRef = useRef(false);
  dirtyRef.current = dirty;

  useEffect(() => {
    if (!data) return;
    const nextProps = Object.fromEntries(data.properties.map((p) => [p.key, p.value]));
    const nextServers = data.proxy?.servers ?? [];
    const nextOrder = data.proxy?.try_order ?? [];
    const sig = JSON.stringify({ nextProps, nextServers, nextOrder });
    if (loadedBase.current !== null && dirtyRef.current) {
      if (sig !== loadedBase.current.sig) setStale(true);
      return;
    }
    loadedBase.current = { props: nextProps, servers: nextServers, order: nextOrder, sig };
    setProps(nextProps);
    setServers(nextServers);
    setOrder(nextOrder);
    setStale(false);
  }, [data]);

  const reloadFromServer = () => {
    if (!data) return;
    const nextProps = Object.fromEntries(data.properties.map((p) => [p.key, p.value]));
    const nextServers = data.proxy?.servers ?? [];
    const nextOrder = data.proxy?.try_order ?? [];
    const sig = JSON.stringify({ nextProps, nextServers, nextOrder });
    loadedBase.current = { props: nextProps, servers: nextServers, order: nextOrder, sig };
    setProps(nextProps);
    setServers(nextServers);
    setOrder(nextOrder);
    setStale(false);
  };
  // Ctrl+S like the rest of the panel
  useKeyboardShortcut('s', () => void saveRef.current(), { id: 'general.save', enabled: dirty && !saving });

  if (isLoading) return <Spinner.Centered />;
  if (error || !data) return <Alert color='red'>{error ? httpErrorToHuman(error) : t('quick.failed', {})}</Alert>;

  const maxKey =
    data.properties.find((p) => /^(max-players|max_players|show-max-players|player_limit)$/.test(p.key))?.key ??
    'max-players';
  const label = (k: string) => {
    const known = t(`quick.labels.${k.replace(/[^a-z0-9]/gi, '_')}` as 'quick.labels.motd', {});
    return known.startsWith('quick.labels.') ? k : known;
  };

  const save = async () => {
    setSaving(true);
    try {
      const r = await api.saveQuickSettings(server, {
        properties: changedProps,
        ...(serversChanged ? { servers, try_order: order } : {}),
      });
      setRestart(r.restart);
      addToast(
        data.running
          ? r.restart.length
            ? t('quick.savedRestart', {})
            : t('quick.appliedLive', {})
          : t('quick.saved', {}),
        'success',
      );
      loadedBase.current = null;
      setStale(false);
      await client.invalidateQueries({ queryKey: key });
      client.invalidateQueries({ queryKey: qk(server, 'overview') });
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
    } finally {
      setSaving(false);
    }
  };

  saveRef.current = save;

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
      {restart.length > 0 && (
        <Alert color='yellow' title={t('quick.restartTitle', {})}>
          <Stack gap='xs'>
            <Text size='sm'>{t('quick.restartText', { keys: restart.map(label).join(', ') })}</Text>
            {canRestart && (
              <Button
                className='w-fit!'
                color='yellow'
                leftSection={<FontAwesomeIcon icon={faRotate} />}
                onClick={() => {
                  sendPowerAction(server, 'restart')
                    .then(() => {
                      setRestart([]);
                      addToast(t('quick.restarting', {}), 'success');
                    })
                    .catch((e) => {
                      addToast(httpErrorToHuman(e), 'error');
                    });
                }}
              >
                {t('quick.restartNow', {})}
              </Button>
            )}
          </Stack>
        </Alert>
      )}
      <TwoColumns>
        {sections(
          data.properties.map((p) => p.key),
          !!data.proxy,
        ).map((section) => (
          <TitleCard
            key={section.id}
            title={t(`quick.sections.${section.id}` as 'quick.sections.general', {})}
            icon={<FontAwesomeIcon icon={SECTION_ICONS[section.id]} />}
          >
            <div className='grid grid-cols-1 md:grid-cols-2 gap-4'>
              {section.id === 'general' && !data.proxy && icon && (
                <div className='md:col-span-2'>
                  <ServerIcon version={iconVersion} onChanged={() => setIconVersion(Date.now())} />
                </div>
              )}
              {data.properties
                .filter((p) => section.keys.includes(p.key))
                .map((p) => (
                  <div key={p.key} className={p.kind.type === 'text' ? 'md:col-span-2' : ''}>
                    <SettingInput
                      name={label(p.key)}
                      setting={p}
                      value={props[p.key] ?? p.value}
                      onChange={(v) => setProps({ ...props, [p.key]: v })}
                      proxy={!!data.proxy}
                      live={data.live ? data.live.includes(p.key) : null}
                      motdPreview={(motd) => (
                        <MotdPreview
                          motd={motd}
                          online={online}
                          max={Number(props[maxKey] ?? data.properties.find((x) => x.key === maxKey)?.value ?? 20)}
                          iconVersion={iconVersion}
                          usesPacks={usesPacks}
                        />
                      )}
                    />
                  </div>
                ))}
            </div>
          </TitleCard>
        ))}
        {data.proxy && (
          <TitleCard key='servers' title={t('quick.proxy.servers', {})} icon={<FontAwesomeIcon icon={faServer} />}>
            <BackendServers servers={servers} order={order} onServers={setServers} onOrder={setOrder} />
          </TitleCard>
        )}
      </TwoColumns>
      <Stack gap={6}>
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
        <Text size='xs' c='dimmed'>
          {data.proxy
            ? t('quick.proxy.help', {})
            : data.running
              ? t('quick.runningHelp', {})
              : t('quick.stoppedHelp', {})}
        </Text>
      </Stack>
    </Stack>
  );
}

export default function QuickSettingsPage() {
  const { t } = useExtTranslations();
  const can = useCan();
  const server = useServerUuid();
  // online players and the server's numbers (TPS, memory) over the live stream
  useLiveStream(server, can.read ? ['players'] : []);
  const client = useQueryClient();
  const names = useLangFns();
  const { data, isLoading } = useOverview();
  const { data: players } = usePlayers();
  const [refreshing, setRefreshing] = useState(false);

  const refresh = async () => {
    setRefreshing(true);
    try {
      client.setQueryData(qk(server, 'overview'), await api.overview(server, true));
      client.invalidateQueries({ queryKey: qk(server, 'players') });
    } finally {
      setRefreshing(false);
    }
  };

  const info = data?.info;
  const live = players?.server ?? null;
  const [params, setParams] = useSearchParams();
  const defaultTab = can.settings ? 'settings' : 'info';
  const tab = params.get('tab') ?? defaultTab;
  const setTab = (v: string) =>
    setParams(
      (p) => {
        p.set('tab', v);
        return p;
      },
      { replace: true },
    );
  const tps = live?.tps?.[0];

  return (
    <ServerContentContainer
      title={t('quick.title', {})}
      contentRight={
        <Button
          variant='default'
          leftSection={<FontAwesomeIcon icon={faRotate} />}
          loading={refreshing}
          onClick={refresh}
        >
          {t('common.refresh', {})}
        </Button>
      }
    >
      {isLoading || !info ? (
        <Spinner.Centered />
      ) : (
        <Stack>
          <PluginBanner />
          <Tabs value={tab} onChange={(v) => setTab(v ?? defaultTab)} keepMounted={false}>
            <Tabs.List>
              {can.settings && (
                <Tabs.Tab value='settings' leftSection={<FontAwesomeIcon icon={faSliders} />}>
                  {t('quick.tabs.settings', {})}
                </Tabs.Tab>
              )}
              {can.settings && !info.is_proxy && (
                <Tabs.Tab value='pack' leftSection={<FontAwesomeIcon icon={faImage} />}>
                  {t('quick.tabs.pack', {})}
                </Tabs.Tab>
              )}
              <Tabs.Tab value='info' leftSection={<FontAwesomeIcon icon={faServer} />}>
                {t('quick.tabs.info', {})}
              </Tabs.Tab>
            </Tabs.List>
            <Tabs.Panel value='settings' pt='md'>
              {can.settings && (
                <SettingsForm
                  icon={!!info.layout}
                  online={players?.players.filter((p) => p.online).length ?? 0}
                  usesPacks={!!info.properties['resource-pack'] || !!getAssetVersion()}
                />
              )}
            </Tabs.Panel>
            <Tabs.Panel value='pack' pt='md'>
              {can.settings && !info.is_proxy && <ResourcePack />}
            </Tabs.Panel>
            <Tabs.Panel value='info' pt='md'>
              <div className='grid grid-cols-1 lg:grid-cols-2 gap-4'>
                <TitleCard title={t('overview.software', {})} icon={<FontAwesomeIcon icon={faServer} />}>
                  <Stack gap='xs'>
                    <Row label={t('overview.softwareName', {})}>
                      <Badge>{info.software ?? t('common.unknown', {})}</Badge>
                      {info.software_version && <span className='ml-2 font-mono text-sm'>{info.software_version}</span>}
                    </Row>
                    {info.is_proxy ? (
                      <Row label={t('overview.proxyVersion', {})}>
                        {info.plugin?.software_version ?? info.mcjars?.version ?? t('common.unknown', {})}
                      </Row>
                    ) : (
                      <Row label={t('overview.minecraftVersion', {})}>
                        {info.minecraft_version ?? t('common.unknown', {})}
                      </Row>
                    )}
                    {info.mcjars && (
                      <>
                        <Row label={t('overview.build', {})}>
                          {info.mcjars.build}
                          {info.mcjars.latest_build && info.mcjars.latest_build !== info.mcjars.build && (
                            <Badge color='yellow' ml='xs'>
                              {t('overview.newerBuild', { build: info.mcjars.latest_build })}
                            </Badge>
                          )}
                        </Row>
                        {info.mcjars.java && <Row label={t('overview.java', {})}>{`Java ${info.mcjars.java}+`}</Row>}
                      </>
                    )}
                    <Row label={t('overview.jar', {})}>{info.jar ? <Code>{info.jar}</Code> : '—'}</Row>
                    {info.jar_sha256 && (
                      <Row label='SHA-256'>
                        <Group gap={4} wrap='nowrap'>
                          <Tooltip label={<span className='font-mono'>{info.jar_sha256}</span>} maw='none'>
                            <Code>{info.jar_sha256.slice(0, 16)}…</Code>
                          </Tooltip>
                          <ActionIcon
                            size='xs'
                            variant='subtle'
                            aria-label={t('common.copy', {})}
                            onClick={() => navigator.clipboard?.writeText(info.jar_sha256!)}
                          >
                            <FontAwesomeIcon icon={faCopy} />
                          </ActionIcon>
                        </Group>
                      </Row>
                    )}
                    <Text size='xs' c='dimmed'>
                      {info.mcjars ? t('overview.detectedMcjars', {}) : t('overview.detectedFiles', {})}
                    </Text>
                  </Stack>
                </TitleCard>

                <TitleCard
                  title={
                    ['fabric', 'forge', 'neoforge'].includes(info.plugin_platform)
                      ? t('overview.pluginMod', {})
                      : t('overview.plugin', {})
                  }
                  icon={<FontAwesomeIcon icon={faPlug} />}
                >
                  <Stack gap='xs'>
                    <Row label={t('overview.pluginStatus', {})}>
                      {info.plugin ? (
                        <Badge color='green'>{t('overview.connected', {})}</Badge>
                      ) : info.plugin_installed ? (
                        <Badge color='yellow'>{t('overview.installedOffline', {})}</Badge>
                      ) : (
                        <Badge color='gray'>{t('overview.notInstalled', {})}</Badge>
                      )}
                    </Row>
                    {info.plugin && (
                      <>
                        <Row label={t('overview.pluginVersion', {})}>{info.plugin.plugin_version}</Row>
                        <Row
                          label={t('overview.platform', {})}
                        >{`${info.plugin.software} (${info.plugin.platform})`}</Row>
                        {info.plugin.data_version && <Row label='DataVersion'>{info.plugin.data_version}</Row>}
                      </>
                    )}
                    {!info.plugin && info.plugin_error && (
                      <Text size='xs' c='dimmed'>
                        {info.plugin_error}
                      </Text>
                    )}
                  </Stack>
                </TitleCard>

                {live && (
                  <TitleCard title={t('overview.performance', {})} icon={<FontAwesomeIcon icon={faGaugeHigh} />}>
                    <Stack gap='xs'>
                      {tps !== undefined && (
                        <Row label='TPS'>
                          <Tooltip
                            label={TPS_WINDOWS[live.tps!.length]?.join(' / ') ?? ''}
                            disabled={!TPS_WINDOWS[live.tps!.length]}
                          >
                            <Badge color={tps >= 19 ? 'green' : tps >= 15 ? 'yellow' : 'red'}>
                              {live.tps!.map((v) => v.toFixed(1)).join(' / ')}
                            </Badge>
                          </Tooltip>
                        </Row>
                      )}
                      {live.mspt !== undefined && <Row label='MSPT'>{live.mspt.toFixed(1)} ms</Row>}
                      {live.memory_max !== undefined && (
                        <Row
                          label={t('overview.memory', {})}
                        >{`${bytes(live.memory_used)} / ${bytes(live.memory_max)}`}</Row>
                      )}
                      <Row
                        label={t('overview.players', {})}
                      >{`${players?.online_count ?? 0} / ${live.max_players ?? '?'}`}</Row>
                      {live.uptime_ms !== undefined && (
                        <Row label={t('overview.uptime', {})}>{formatDuration(live.uptime_ms)}</Row>
                      )}
                      {live.plugins !== undefined && <Row label={t('overview.pluginCount', {})}>{live.plugins}</Row>}
                    </Stack>
                  </TitleCard>
                )}

                {!live && players?.ping && (
                  <TitleCard title={t('overview.status', {})} icon={<FontAwesomeIcon icon={faGaugeHigh} />}>
                    <Stack gap='xs'>
                      <McText component={players.ping.motd} scale={2} />
                      <Row label={t('overview.players', {})}>{`${players.ping.online} / ${players.ping.max}`}</Row>
                      {players.ping.version && (
                        <Row label={t('overview.reportedVersion', {})}>{players.ping.version}</Row>
                      )}
                    </Stack>
                  </TitleCard>
                )}

                {info.layout && (
                  <TitleCard title={t('overview.world', {})} icon={<FontAwesomeIcon icon={faEarthEurope} />}>
                    <Stack gap='xs'>
                      <Row label={t('overview.levelName', {})}>{info.layout.level_name}</Row>
                      <Row label={t('overview.layout', {})}>
                        <Badge color={info.layout.kind === 'modern' ? 'blue' : 'gray'}>
                          {info.layout.kind === 'modern'
                            ? t('overview.layoutModern', {})
                            : t('overview.layoutLegacy', {})}
                        </Badge>
                      </Row>
                      <Row label={t('overview.playerData', {})}>
                        <Code>{info.layout.player_data}</Code>
                      </Row>
                      {info.layout.dimensions.map((d) => (
                        <Row key={d.id} label={names.dimension(d.id)}>
                          <Code>{d.path}</Code>
                        </Row>
                      ))}
                    </Stack>
                  </TitleCard>
                )}
              </div>
            </Tabs.Panel>
          </Tabs>
        </Stack>
      )}
    </ServerContentContainer>
  );
}
