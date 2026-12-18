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
import { useNavigate, useSearchParams } from 'react-router';
import ActionIcon from '@/elements/buttons/ActionIcon.tsx';
import Button from '@/elements/buttons/Button.tsx';
import Badge from '@/elements/data-display/Badge.tsx';
import Card from '@/elements/data-display/Card.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import Tabs from '@/elements/layout/Tabs.tsx';
import Tooltip from '@/elements/overlays/Tooltip.tsx';
import ErrorBoundary from '../../components/ErrorBoundary.tsx';
import RankTag from '../../components/RankTag.tsx';
import { PlayerHead } from '../../components/Skin.tsx';
import { qk } from '../../lib/api.ts';
import { relativeTime, useCan, usePlayer, usePlayers, useServerUuid } from '../../lib/hooks.ts';
import { formatDateTime } from '../../lib/locale.ts';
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

/** One player's page (tabs, actions), shown inside the Players page next to the docked list. */
export default function PlayerDetail({ player }: { player: string }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const navigate = useNavigate();
  const client = useQueryClient();
  const can = useCan();
  const [params, setParams] = useSearchParams();
  // a link to a tab this user may not open (or of a module that is off) lands on the overview
  const allowed: Record<Tab, boolean> = {
    overview: true,
    inventory: can.mod.inventory,
    stats: true,
    advancements: true,
    location: can.map,
    history: true,
    notes: can.notes,
  };
  const asked = params.get('tab') ?? '';
  const tab: Tab = (TABS as readonly string[]).includes(asked) && allowed[asked as Tab] ? (asked as Tab) : 'overview';
  const { data, isLoading, error, isFetching } = usePlayer(player);
  // ranks come with the player list
  const { data: players } = usePlayers();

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
  // offline: what the helper sent when the player was last online, shown as such
  const session = live ?? data?.last_live ?? null;
  const lastSession = !live && !!data?.last_live;
  const frozen = data?.frozen ?? live?.frozen;
  const muted = data?.muted ?? live?.muted;

  return (
    <Stack className='min-w-0'>
      <Button
        className='mcm-only-narrow w-fit!'
        variant='subtle'
        leftSection={<FontAwesomeIcon icon={faArrowLeft} />}
        onClick={() => navigate(`/server/${server}/minecraft/players`)}
      >
        {t('player.back', {})}
      </Button>

      {isLoading ? (
        <Spinner.Centered />
      ) : error || !data ? (
        <Alert color='red'>{t('player.loadFailed', {})}</Alert>
      ) : (
        <>
          <Card withBorder className='mcm-player-head-card'>
            <div className='mcm-player-refresh'>
              <Tooltip label={t('common.refresh', {})}>
                <ActionIcon
                  variant='default'
                  size='lg'
                  aria-label={t('common.refresh', {})}
                  onClick={() => client.invalidateQueries({ queryKey: qk(server, 'player', player) })}
                >
                  <FontAwesomeIcon icon={faRotate} spin={isFetching} />
                </ActionIcon>
              </Tooltip>
            </div>
            <Group wrap='nowrap' align='center' gap='lg'>
              <PlayerHead uuid={player} name={name} texture={data.summary.skin} size={72} />
              <Stack gap={6} className='min-w-0'>
                <Group gap='xs'>
                  <RankTag rank={data.summary.rank ?? players?.players.find((p) => p.uuid === player)?.rank} />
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
                  {frozen && <Badge color='cyan'>{t('player.frozen', {})}</Badge>}
                  {muted && <Badge color='orange'>{t('player.muted', {})}</Badge>}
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
                <Group gap='md' className='mcm-player-meta'>
                  <Text size='xs' c='dimmed'>
                    {data.source === 'live'
                      ? t('player.sourceLive', {})
                      : data.source === 'saved'
                        ? t('player.sourceSaved', { time: relativeTime(data.saved_at) })
                        : t('player.sourceNone', {})}
                  </Text>
                  {lastSession && (
                    <Tooltip label={t('player.lastSessionHelp', { time: formatDateTime(data.last_live_at!) })}>
                      <Text size='xs' c='dimmed' fw={600}>
                        <FontAwesomeIcon icon={faClockRotateLeft} className='mr-1' />
                        {t('player.lastSession', { time: relativeTime(data.last_live_at) })}
                      </Text>
                    </Tooltip>
                  )}
                  {typeof session?.ping === 'number' && (
                    <Text size='xs' c='dimmed'>
                      {`${t('player.ping', {})}: ${t('players.pingMs', { ping: String(session.ping) })}`}
                    </Text>
                  )}
                  {session?.client_brand && (
                    <Text
                      size='xs'
                      c='dimmed'
                    >{`${t('player.client', {})}: ${session.client_brand}${session.client_version ? ` ${session.client_version}` : ''}`}</Text>
                  )}
                  {session?.locale && (
                    <Text size='xs' c='dimmed'>{`${t('player.locale', {})}: ${session.locale}`}</Text>
                  )}
                  {session?.ip && <Text size='xs' c='dimmed'>{`${t('player.ip', {})}: ${session.ip}`}</Text>}
                  {session?.server && (
                    <Text size='xs' c='dimmed'>{`${t('player.backend', {})}: ${session.server}`}</Text>
                  )}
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
                {can.mod.inventory && (
                  <Tabs.Tab value='inventory' leftSection={<FontAwesomeIcon icon={faBoxesStacked} />}>
                    {t('player.tabs.inventory', {})}
                  </Tabs.Tab>
                )}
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
              {/* a tab that cannot draw its data (an item the page has never seen) fails alone */}
              <Tabs.Panel value='overview' pt='md'>
                <ErrorBoundary>
                  <OverviewTab detail={data} />
                </ErrorBoundary>
              </Tabs.Panel>
              {can.mod.inventory && (
                <Tabs.Panel value='inventory' pt='md'>
                  <ErrorBoundary>
                    <InventoryTab detail={data} />
                  </ErrorBoundary>
                </Tabs.Panel>
              )}
              <Tabs.Panel value='stats' pt='md'>
                <ErrorBoundary>
                  <StatsTab uuid={player} />
                </ErrorBoundary>
              </Tabs.Panel>
              <Tabs.Panel value='advancements' pt='md'>
                <ErrorBoundary>
                  <AdvancementsTab uuid={player} />
                </ErrorBoundary>
              </Tabs.Panel>
              {can.map && (
                <Tabs.Panel value='location' pt='md'>
                  <ErrorBoundary>
                    <LocationTab detail={data} />
                  </ErrorBoundary>
                </Tabs.Panel>
              )}
              <Tabs.Panel value='history' pt='md'>
                <ErrorBoundary>
                  <HistoryTab uuid={player} />
                </ErrorBoundary>
              </Tabs.Panel>
              {can.notes && (
                <Tabs.Panel value='notes' pt='md'>
                  <ErrorBoundary>
                    <NotesTab uuid={player} />
                  </ErrorBoundary>
                </Tabs.Panel>
              )}
            </Tabs>
          )}
          {!data.data && (
            <div className='grid grid-cols-1 md:grid-cols-2 gap-4'>
              <PlayerActions detail={data} section='player' />
              <PlayerActions detail={data} section='moderation' />
            </div>
          )}
          {!data.data && (
            <Tabs value={tab === 'notes' || tab === 'history' ? tab : 'history'} onChange={setTab} keepMounted={false}>
              <Tabs.List>
                <Tabs.Tab value='history'>{t('player.tabs.history', {})}</Tabs.Tab>
                {can.notes && <Tabs.Tab value='notes'>{t('player.tabs.notes', {})}</Tabs.Tab>}
              </Tabs.List>
              <Tabs.Panel value='history' pt='md'>
                <ErrorBoundary>
                  <HistoryTab uuid={player} />
                </ErrorBoundary>
              </Tabs.Panel>
              {can.notes && (
                <Tabs.Panel value='notes' pt='md'>
                  <ErrorBoundary>
                    <NotesTab uuid={player} />
                  </ErrorBoundary>
                </Tabs.Panel>
              )}
            </Tabs>
          )}
        </>
      )}
    </Stack>
  );
}
