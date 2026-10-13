import {
  faArrowDown,
  faArrowUp,
  faEarthEurope,
  faFloppyDisk,
  faGaugeHigh,
  faGavel,
  faPlug,
  faPlus,
  faRotate,
  faServer,
  faSliders,
  faTrash,
  faXmark,
} from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text, Textarea } from '@mantine/core';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useRef, useState } from 'react';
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
import Code from '@/elements/typography/Code.tsx';
import { useKeyboardShortcut } from '@/plugins/quick-actions/useKeyboardShortcuts.ts';
import { useServerCan } from '@/plugins/usePermissions.ts';
import { useToast } from '@/providers/ToastProvider.tsx';
import McText from '../components/McText.tsx';
import NumberInput from '../components/NumberField.tsx';
import PluginBanner from '../components/PluginBanner.tsx';
import WorldControls from '../components/WorldControls.tsx';
import { api, qk } from '../lib/api.ts';
import { parseFormatted } from '../lib/format.ts';
import { useLangFns } from '../lib/gameData.ts';
import { formatDuration, useCan, useOverview, usePlayers, useServerUuid } from '../lib/hooks.ts';
import type { BackendServer, SettingKind } from '../lib/types.ts';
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

function SettingInput({
  name,
  setting,
  value,
  onChange,
  proxy,
}: {
  name: string;
  setting: { key: string; kind: SettingKind };
  value: string;
  onChange: (v: string) => void;
  /** Velocity: the MOTD is MiniMessage */
  proxy?: boolean;
}) {
  const { t } = useExtTranslations();
  const kind = setting.kind;
  const description = setting.key;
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
            <div className='mcm-motd-preview'>
              <McText component={parseFormatted(value, { miniMessage: true })} scale={2} />
            </div>
            <Text size='xs' c='dimmed'>
              {t('quick.proxy.motdHint', {})}
            </Text>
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
              <div className='mcm-motd-preview'>
                <McText component={value} scale={2} />
              </div>
              <Text size='xs' c='dimmed'>
                {t('format.hint', {})}
              </Text>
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
function SettingsForm() {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const client = useQueryClient();
  const { addToast } = useToast();
  const canRestart = useServerCan('control.restart');
  const key = qk(server, 'quick-settings');
  const { data, isLoading, error } = useQuery({ queryKey: key, queryFn: () => api.quickSettings(server) });
  const [props, setProps] = useState<Record<string, string>>({});
  const [rules, setRules] = useState<Record<string, string>>({});
  const [servers, setServers] = useState<BackendServer[]>([]);
  const [order, setOrder] = useState<string[]>([]);
  const [saving, setSaving] = useState(false);
  const [restart, setRestart] = useState<string[]>([]);
  const saveRef = useRef<() => Promise<void>>(async () => undefined);

  useEffect(() => {
    if (!data) return;
    setProps(Object.fromEntries(data.properties.map((p) => [p.key, p.value])));
    setRules(Object.fromEntries(data.game_rules.map((r) => [r.key, r.value])));
    setServers(data.proxy?.servers ?? []);
    setOrder(data.proxy?.try_order ?? []);
  }, [data]);

  const changedProps = Object.fromEntries(
    (data?.properties ?? [])
      .filter((p) => props[p.key] !== undefined && props[p.key] !== p.value)
      .map((p) => [p.key, props[p.key]]),
  );
  const changedRules = Object.fromEntries(
    (data?.game_rules ?? [])
      .filter((r) => rules[r.key] !== undefined && rules[r.key] !== r.value)
      .map((r) => [r.key, rules[r.key]]),
  );
  const serversChanged =
    !!data?.proxy &&
    (JSON.stringify(servers) !== JSON.stringify(data.proxy.servers) ||
      JSON.stringify(order) !== JSON.stringify(data.proxy.try_order));
  const dirty = Object.keys(changedProps).length + Object.keys(changedRules).length > 0 || serversChanged;
  // Ctrl+S like the rest of the panel
  useKeyboardShortcut('s', () => void saveRef.current(), { id: 'general.save', enabled: dirty && !saving });

  if (isLoading) return <Spinner.Centered />;
  if (error || !data) return <Alert color='red'>{error ? httpErrorToHuman(error) : t('quick.failed', {})}</Alert>;

  const label = (k: string) => {
    const known = t(`quick.labels.${k.replace(/[^a-z0-9]/gi, '_')}` as 'quick.labels.motd', {});
    return known.startsWith('quick.labels.') ? k : known;
  };

  const save = async () => {
    setSaving(true);
    try {
      const r = await api.saveQuickSettings(server, {
        properties: changedProps,
        game_rules: changedRules,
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
      <div className='grid grid-cols-1 xl:grid-cols-2 gap-4'>
        <TitleCard
          title={data.proxy ? t('quick.proxy.title', {}) : t('quick.server', {})}
          icon={<FontAwesomeIcon icon={faSliders} />}
        >
          <div className='grid grid-cols-1 md:grid-cols-2 gap-4'>
            {data.properties.map((p) => (
              <div key={p.key} className={p.kind.type === 'text' ? 'md:col-span-2' : ''}>
                <SettingInput
                  name={label(p.key)}
                  setting={p}
                  value={props[p.key] ?? p.value}
                  onChange={(v) => setProps({ ...props, [p.key]: v })}
                  proxy={!!data.proxy}
                />
              </div>
            ))}
          </div>
        </TitleCard>
        {data.proxy ? (
          <TitleCard title={t('quick.proxy.servers', {})} icon={<FontAwesomeIcon icon={faServer} />}>
            <BackendServers servers={servers} order={order} onServers={setServers} onOrder={setOrder} />
          </TitleCard>
        ) : (
          <TitleCard title={t('quick.gameRules', {})} icon={<FontAwesomeIcon icon={faGavel} />}>
            {data.game_rules.length === 0 ? (
              <Text size='sm' c='dimmed'>
                {t('quick.noGameRules', {})}
              </Text>
            ) : (
              <div className='grid grid-cols-1 md:grid-cols-2 gap-4'>
                {data.game_rules.map((r) => (
                  <SettingInput
                    key={r.key}
                    name={label(r.key)}
                    setting={r}
                    value={rules[r.key] ?? r.value}
                    onChange={(v) => setRules({ ...rules, [r.key]: v })}
                  />
                ))}
              </div>
            )}
          </TitleCard>
        )}
      </div>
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
          <Button
            variant='default'
            disabled={!dirty || saving}
            onClick={() => {
              setProps(Object.fromEntries(data.properties.map((p) => [p.key, p.value])));
              setRules(Object.fromEntries(data.game_rules.map((r) => [r.key, r.value])));
              setServers(data.proxy?.servers ?? []);
              setOrder(data.proxy?.try_order ?? []);
            }}
          >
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
          {can.settings && <SettingsForm />}
          {can.settings && info.layout && <WorldControls />}
          <div className='grid grid-cols-1 lg:grid-cols-2 gap-4'>
            <TitleCard title={t('overview.software', {})} icon={<FontAwesomeIcon icon={faServer} />}>
              <Stack gap='xs'>
                <Row label={t('overview.softwareName', {})}>
                  <Badge>{info.software ?? t('common.unknown', {})}</Badge>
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
                    <Code>{info.jar_sha256.slice(0, 16)}…</Code>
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
                    <Row label={t('overview.platform', {})}>{`${info.plugin.software} (${info.plugin.platform})`}</Row>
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
                      <Badge color={tps >= 19 ? 'green' : tps >= 15 ? 'yellow' : 'red'}>
                        {live.tps!.map((v) => v.toFixed(1)).join(' / ')}
                      </Badge>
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
                  {players.ping.version && <Row label={t('overview.reportedVersion', {})}>{players.ping.version}</Row>}
                </Stack>
              </TitleCard>
            )}

            {info.layout && (
              <TitleCard title={t('overview.world', {})} icon={<FontAwesomeIcon icon={faEarthEurope} />}>
                <Stack gap='xs'>
                  <Row label={t('overview.levelName', {})}>{info.layout.level_name}</Row>
                  <Row label={t('overview.layout', {})}>
                    <Badge color={info.layout.kind === 'modern' ? 'blue' : 'gray'}>
                      {info.layout.kind === 'modern' ? t('overview.layoutModern', {}) : t('overview.layoutLegacy', {})}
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
        </Stack>
      )}
    </ServerContentContainer>
  );
}
