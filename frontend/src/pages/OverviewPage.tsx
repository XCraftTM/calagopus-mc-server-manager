import { faCube, faEarthEurope, faGaugeHigh, faPlug, faRotate, faServer } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text } from '@mantine/core';
import { useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import Button from '@/elements/buttons/Button.tsx';
import ServerContentContainer from '@/elements/containers/ServerContentContainer.tsx';
import Badge from '@/elements/data-display/Badge.tsx';
import TitleCard from '@/elements/data-display/TitleCard.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import Code from '@/elements/typography/Code.tsx';
import McText from '../components/McText.tsx';
import PluginBanner from '../components/PluginBanner.tsx';
import { api, qk } from '../lib/api.ts';
import { useLangFns } from '../lib/gameData.ts';
import { formatDuration, useOverview, usePlayers, useServerUuid } from '../lib/hooks.ts';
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

export default function OverviewPage() {
  const { t } = useExtTranslations();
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
      title={t('overview.pageTitle', {})}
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
          <div className='grid grid-cols-1 lg:grid-cols-2 gap-4'>
            <TitleCard title={t('overview.software', {})} icon={<FontAwesomeIcon icon={faServer} />}>
              <Stack gap='xs'>
                <Row label={t('overview.softwareName', {})}>
                  <Badge>{info.software ?? t('common.unknown', {})}</Badge>
                </Row>
                <Row label={t('overview.minecraftVersion', {})}>
                  {info.minecraft_version ?? t('common.unknown', {})}
                </Row>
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

            <TitleCard title={t('overview.plugin', {})} icon={<FontAwesomeIcon icon={faPlug} />}>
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
                  <Row label={t('overview.memory', {})}>{`${bytes(live.memory_used)} / ${bytes(live.memory_max)}`}</Row>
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

            <TitleCard title={t('overview.properties', {})} icon={<FontAwesomeIcon icon={faCube} />}>
              <Stack gap='xs'>
                {(
                  [
                    'online-mode',
                    'white-list',
                    'max-players',
                    'difficulty',
                    'gamemode',
                    'hardcore',
                    'pvp',
                    'view-distance',
                    'simulation-distance',
                    'resource-pack',
                  ] as const
                )
                  .filter((k) => info.properties[k] !== undefined)
                  .map((k) => (
                    <Row key={k} label={k}>
                      <Code>{info.properties[k] || '—'}</Code>
                    </Row>
                  ))}
              </Stack>
            </TitleCard>
          </div>
        </Stack>
      )}
    </ServerContentContainer>
  );
}
