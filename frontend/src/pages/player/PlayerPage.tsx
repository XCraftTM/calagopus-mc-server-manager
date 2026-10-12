import {
  faArrowLeft,
  faBoxesStacked,
  faChartColumn,
  faClockRotateLeft,
  faCopy,
  faMapLocationDot,
  faNoteSticky,
  faRotate,
  faTrophy,
  faUser,
} from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text, Title } from '@mantine/core';
import { useQueryClient } from '@tanstack/react-query';
import { useNavigate, useParams, useSearchParams } from 'react-router';
import ActionIcon from '@/elements/buttons/ActionIcon.tsx';
import Button from '@/elements/buttons/Button.tsx';
import ServerContentContainer from '@/elements/containers/ServerContentContainer.tsx';
import Badge from '@/elements/data-display/Badge.tsx';
import Card from '@/elements/data-display/Card.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import Tabs from '@/elements/layout/Tabs.tsx';
import Tooltip from '@/elements/overlays/Tooltip.tsx';
import PlayerSideList from '../../components/PlayerSideList.tsx';
import { PlayerHead } from '../../components/Skin.tsx';
import { qk } from '../../lib/api.ts';
import { relativeTime, useCan, usePlayer, useServerUuid } from '../../lib/hooks.ts';
import { useExtTranslations } from '../../translations.ts';
import AdvancementsTab from './AdvancementsTab.tsx';
import HistoryTab from './HistoryTab.tsx';
import InventoryTab from './InventoryTab.tsx';
import LocationTab from './LocationTab.tsx';
import NotesTab from './NotesTab.tsx';
import OverviewTab from './OverviewTab.tsx';
import PlayerActions from './PlayerActions.tsx';
import StatsTab from './StatsTab.tsx';

const TABS = ['overview', 'inventory', 'stats', 'advancements', 'location', 'history', 'notes'] as const;
type Tab = (typeof TABS)[number];

export default function PlayerPage() {
  const { t } = useExtTranslations();
  const { player = '' } = useParams<{ player: string }>();
  const server = useServerUuid();
  const navigate = useNavigate();
  const client = useQueryClient();
  const can = useCan();
  const [params, setParams] = useSearchParams();
  const tab: Tab = (TABS as readonly string[]).includes(params.get('tab') ?? '')
    ? (params.get('tab') as Tab)
    : 'overview';
  const { data, isLoading, error, isFetching } = usePlayer(player);

  const setTab = (v: string | null) =>
    setParams(
      (p) => {
        p.set('tab', v ?? 'overview');
        return p;
      },
      { replace: true },
    );

  const name = data?.summary.name ?? data?.data?.name ?? null;
  const live = data?.live;

  return (
    <ServerContentContainer title={name ?? t('player.title', {})} hideTitleComponent>
      <div className='mcm-player-layout'>
        <PlayerSideList current={player} />
        <Stack className='min-w-0'>
          <Group justify='space-between'>
            <Button
              variant='subtle'
              leftSection={<FontAwesomeIcon icon={faArrowLeft} />}
              onClick={() => navigate(`/server/${server}/minecraft/players`)}
            >
              {t('player.back', {})}
            </Button>
            <Group gap='xs'>
              <Button
                variant='default'
                leftSection={<FontAwesomeIcon icon={faRotate} spin={isFetching} />}
                onClick={() => client.invalidateQueries({ queryKey: qk(server, 'player', player) })}
              >
                {t('common.refresh', {})}
              </Button>
            </Group>
          </Group>

          {isLoading ? (
            <Spinner.Centered />
          ) : error || !data ? (
            <Alert color='red'>{t('player.loadFailed', {})}</Alert>
          ) : (
            <>
              <Card withBorder>
                <Group wrap='nowrap' align='center' gap='lg'>
                  <PlayerHead uuid={player} name={name} texture={data.summary.skin} size={72} />
                  <Stack gap={6} className='min-w-0'>
                    <Group gap='xs'>
                      <Title order={2}>{name ?? player}</Title>
                      {data.online_state === 'online' ? (
                        <Badge color='green'>{t('players.online', {})}</Badge>
                      ) : data.online_state === 'offline' ? (
                        <Badge color='gray'>{t('players.offline', {})}</Badge>
                      ) : (
                        <Badge color='yellow'>{t('player.onlineUnknown', {})}</Badge>
                      )}
                      {data.summary.op_level !== null && (
                        <Badge color='yellow' variant='light'>
                          {t('players.op', { level: String(data.summary.op_level) })}
                        </Badge>
                      )}
                      {data.summary.whitelisted && <Badge variant='light'>{t('players.whitelisted', {})}</Badge>}
                      {data.summary.banned && (
                        <Tooltip label={data.summary.banned.reason ?? ''}>
                          <Badge color='red'>{t('players.banned', {})}</Badge>
                        </Tooltip>
                      )}
                      {live?.frozen && <Badge color='cyan'>{t('player.frozen', {})}</Badge>}
                      {live?.muted && <Badge color='orange'>{t('player.muted', {})}</Badge>}
                    </Group>
                    <Group gap={4}>
                      <Text size='xs' c='dimmed' ff='monospace'>
                        {player}
                      </Text>
                      <ActionIcon
                        size='xs'
                        variant='subtle'
                        onClick={() => navigator.clipboard?.writeText(player)}
                        aria-label={t('player.copyUuid', {})}
                      >
                        <FontAwesomeIcon icon={faCopy} />
                      </ActionIcon>
                    </Group>
                    <Group gap='md'>
                      <Text size='xs' c='dimmed'>
                        {data.source === 'live'
                          ? t('player.sourceLive', {})
                          : data.source === 'saved'
                            ? t('player.sourceSaved', { time: relativeTime(data.saved_at) })
                            : t('player.sourceNone', {})}
                      </Text>
                      {live?.ping !== undefined && (
                        <Text size='xs' c='dimmed'>{`${t('player.ping', {})}: ${live.ping} ms`}</Text>
                      )}
                      {live?.client_brand && (
                        <Text
                          size='xs'
                          c='dimmed'
                        >{`${t('player.client', {})}: ${live.client_brand}${live.client_version ? ` ${live.client_version}` : ''}`}</Text>
                      )}
                      {live?.locale && <Text size='xs' c='dimmed'>{`${t('player.locale', {})}: ${live.locale}`}</Text>}
                      {live?.ip && <Text size='xs' c='dimmed'>{`IP: ${live.ip}`}</Text>}
                      {live?.server && <Text size='xs' c='dimmed'>{`${t('player.backend', {})}: ${live.server}`}</Text>}
                    </Group>
                  </Stack>
                </Group>
              </Card>

              {data.edit_channel === 'file' && <Alert color='blue'>{t('player.channelFile', {})}</Alert>}
              {data.edit_channel === 'console' && <Alert color='yellow'>{t('player.channelConsole', {})}</Alert>}
              {data.edit_channel === 'none' && data.source !== 'none' && (
                <Alert color='yellow'>{t('player.channelNone', {})}</Alert>
              )}
              {data.source === 'none' && !live?.proxy && <Alert color='gray'>{t('player.noData', {})}</Alert>}

              {data.data && (
                <Tabs value={tab} onChange={setTab} keepMounted={false}>
                  <Tabs.List>
                    <Tabs.Tab value='overview' leftSection={<FontAwesomeIcon icon={faUser} />}>
                      {t('player.tabs.overview', {})}
                    </Tabs.Tab>
                    <Tabs.Tab value='inventory' leftSection={<FontAwesomeIcon icon={faBoxesStacked} />}>
                      {t('player.tabs.inventory', {})}
                    </Tabs.Tab>
                    <Tabs.Tab value='stats' leftSection={<FontAwesomeIcon icon={faChartColumn} />}>
                      {t('player.tabs.stats', {})}
                    </Tabs.Tab>
                    <Tabs.Tab value='advancements' leftSection={<FontAwesomeIcon icon={faTrophy} />}>
                      {t('player.tabs.advancements', {})}
                    </Tabs.Tab>
                    {can.map && (
                      <Tabs.Tab value='location' leftSection={<FontAwesomeIcon icon={faMapLocationDot} />}>
                        {t('player.tabs.location', {})}
                      </Tabs.Tab>
                    )}
                    <Tabs.Tab value='history' leftSection={<FontAwesomeIcon icon={faClockRotateLeft} />}>
                      {t('player.tabs.history', {})}
                    </Tabs.Tab>
                    {can.notes && (
                      <Tabs.Tab value='notes' leftSection={<FontAwesomeIcon icon={faNoteSticky} />}>
                        {t('player.tabs.notes', {})}
                      </Tabs.Tab>
                    )}
                  </Tabs.List>
                  <Tabs.Panel value='overview' pt='md'>
                    <OverviewTab detail={data} />
                  </Tabs.Panel>
                  <Tabs.Panel value='inventory' pt='md'>
                    <InventoryTab detail={data} />
                  </Tabs.Panel>
                  <Tabs.Panel value='stats' pt='md'>
                    <StatsTab uuid={player} />
                  </Tabs.Panel>
                  <Tabs.Panel value='advancements' pt='md'>
                    <AdvancementsTab uuid={player} />
                  </Tabs.Panel>
                  <Tabs.Panel value='location' pt='md'>
                    <LocationTab detail={data} />
                  </Tabs.Panel>
                  <Tabs.Panel value='history' pt='md'>
                    <HistoryTab uuid={player} />
                  </Tabs.Panel>
                  <Tabs.Panel value='notes' pt='md'>
                    <NotesTab uuid={player} />
                  </Tabs.Panel>
                </Tabs>
              )}
              {!data.data && (
                <div className='grid grid-cols-1 md:grid-cols-2 gap-4'>
                  <PlayerActions detail={data} section='player' />
                  <PlayerActions detail={data} section='moderation' />
                </div>
              )}
              {!data.data && (
                <Tabs value={tab === 'notes' || tab === 'history' ? tab : 'history'} onChange={setTab}>
                  <Tabs.List>
                    <Tabs.Tab value='history'>{t('player.tabs.history', {})}</Tabs.Tab>
                    {can.notes && <Tabs.Tab value='notes'>{t('player.tabs.notes', {})}</Tabs.Tab>}
                  </Tabs.List>
                  <Tabs.Panel value='history' pt='md'>
                    <HistoryTab uuid={player} />
                  </Tabs.Panel>
                  <Tabs.Panel value='notes' pt='md'>
                    <NotesTab uuid={player} />
                  </Tabs.Panel>
                </Tabs>
              )}
            </>
          )}
        </Stack>
      </div>
    </ServerContentContainer>
  );
}
