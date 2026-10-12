import {
  faBan,
  faCircle,
  faComments,
  faCrown,
  faDrumstickBite,
  faHeart,
  faListCheck,
  faMapLocationDot,
  faSignal,
  faUsers,
} from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text } from '@mantine/core';
import { useMemo, useState } from 'react';
import { useNavigate, useSearchParams } from 'react-router';
import ServerContentContainer from '@/elements/containers/ServerContentContainer.tsx';
import Badge from '@/elements/data-display/Badge.tsx';
import Card from '@/elements/data-display/Card.tsx';
import EmptyState from '@/elements/feedback/EmptyState.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import Select from '@/elements/input/Select.tsx';
import Group from '@/elements/layout/Group.tsx';
import SegmentedControl from '@/elements/layout/SegmentedControl.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import Tabs from '@/elements/layout/Tabs.tsx';
import Tooltip from '@/elements/overlays/Tooltip.tsx';
import ChatView from '../components/ChatView.tsx';
import MapView from '../components/MapView.tsx';
import PluginBanner from '../components/PluginBanner.tsx';
import { PlayerHead } from '../components/Skin.tsx';
import { useLangFns } from '../lib/gameData.ts';
import { relativeTime, useCan, usePlayers, useServerUuid } from '../lib/hooks.ts';
import type { PlayerSummary } from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';

type Filter = 'all' | 'online' | 'ops' | 'whitelisted' | 'banned';
type Sort = 'activity' | 'last_played' | 'last_updated' | 'name' | 'op' | 'online';

const GAMEMODE_COLOR: Record<string, string> = {
  survival: 'green',
  creative: 'yellow',
  adventure: 'orange',
  spectator: 'gray',
};

function PlayerCard({ p }: { p: PlayerSummary }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const navigate = useNavigate();
  const names = useLangFns();
  return (
    <Card
      withBorder
      className='mcm-player-card cursor-pointer'
      onClick={() => navigate(`/server/${server}/minecraft/players/${p.uuid}`)}
      role='link'
      tabIndex={0}
      onKeyDown={(e) => e.key === 'Enter' && navigate(`/server/${server}/minecraft/players/${p.uuid}`)}
    >
      <Group wrap='nowrap' gap='md' align='flex-start'>
        <div className='relative'>
          <PlayerHead uuid={p.uuid} name={p.name} texture={p.skin} size={44} />
          <span className={`mcm-online-dot ${p.online ? 'mcm-online' : ''}`} />
        </div>
        <Stack gap={4} className='min-w-0 flex-1'>
          <Group gap={6} wrap='nowrap'>
            <Text fw={600} truncate>
              {p.name ?? p.uuid.slice(0, 8)}
            </Text>
            {p.op_level !== null && (
              <Tooltip label={t('players.op', { level: String(p.op_level) })}>
                <FontAwesomeIcon icon={faCrown} className='text-yellow-500' />
              </Tooltip>
            )}
            {p.whitelisted && (
              <Tooltip label={t('players.whitelisted', {})}>
                <FontAwesomeIcon icon={faListCheck} className='text-blue-400' />
              </Tooltip>
            )}
            {p.banned && (
              <Tooltip label={p.banned.reason ?? t('players.banned', {})}>
                <FontAwesomeIcon icon={faBan} className='text-red-500' />
              </Tooltip>
            )}
          </Group>
          <Group gap={6}>
            {p.online ? (
              <Badge color='green' size='sm'>
                {t('players.online', {})}
              </Badge>
            ) : (
              <Badge color='gray' size='sm' variant='light'>
                {relativeTime(p.last_played ?? p.last_seen)}
              </Badge>
            )}
            {p.gamemode && (
              <Badge size='sm' variant='light' color={GAMEMODE_COLOR[p.gamemode]}>
                {t(`gamemode.${p.gamemode}`, {})}
              </Badge>
            )}
            {p.server && (
              <Badge size='sm' variant='outline'>
                {p.server}
              </Badge>
            )}
            {p.dimension && !p.server && (
              <Badge size='sm' variant='outline'>
                {names.dimension(p.dimension)}
              </Badge>
            )}
          </Group>
          {(p.health !== null || p.ping !== null) && (
            <Group gap='md' c='dimmed'>
              {p.health !== null && (
                <Text size='xs'>
                  <FontAwesomeIcon icon={faHeart} className='text-red-500 mr-1' />
                  {Math.round(p.health * 10) / 10}/{p.max_health ?? 20}
                </Text>
              )}
              {p.food !== null && (
                <Text size='xs'>
                  <FontAwesomeIcon icon={faDrumstickBite} className='text-amber-600 mr-1' />
                  {p.food}/20
                </Text>
              )}
              {p.xp_level !== null && <Text size='xs'>Lv {p.xp_level}</Text>}
              {p.ping !== null && (
                <Text size='xs'>
                  <FontAwesomeIcon icon={faSignal} className='mr-1' />
                  {p.ping} ms
                </Text>
              )}
            </Group>
          )}
        </Stack>
      </Group>
    </Card>
  );
}

function PlayerList({ search }: { search: string }) {
  const { t } = useExtTranslations();
  const { data, isLoading } = usePlayers();
  const [filter, setFilter] = useState<Filter>('all');
  const [sort, setSort] = useState<Sort>('activity');

  const players = useMemo(() => {
    const q = search.trim().toLowerCase();
    const list = (data?.players ?? []).filter((p) => {
      if (q && !(p.name?.toLowerCase().includes(q) || p.uuid.includes(q))) return false;
      switch (filter) {
        case 'online':
          return p.online;
        case 'ops':
          return p.op_level !== null;
        case 'whitelisted':
          return p.whitelisted;
        case 'banned':
          return !!p.banned;
        default:
          return true;
      }
    });
    const byName = (a: PlayerSummary, b: PlayerSummary) => (a.name ?? '').localeCompare(b.name ?? '');
    const played = (p: PlayerSummary) => p.last_played ?? p.last_seen ?? 0;
    return [...list].sort((a, b) => {
      switch (sort) {
        case 'name':
          return byName(a, b);
        case 'online':
          return Number(b.online) - Number(a.online) || byName(a, b);
        case 'last_played':
          return played(b) - played(a) || byName(a, b);
        case 'last_updated':
          return (b.data_updated ?? 0) - (a.data_updated ?? 0) || byName(a, b);
        case 'op':
          return (b.op_level ?? -1) - (a.op_level ?? -1) || byName(a, b);
        default:
          return Number(b.online) - Number(a.online) || played(b) - played(a);
      }
    });
  }, [data, search, filter, sort]);

  const counts = useMemo(() => {
    const all = data?.players ?? [];
    return {
      online: data?.online_count ?? all.filter((p) => p.online).length,
      total: all.length,
      ops: all.filter((p) => p.op_level !== null).length,
      banned: all.filter((p) => p.banned).length,
    };
  }, [data]);

  return (
    <Stack>
      <Group justify='space-between'>
        <SegmentedControl
          value={filter}
          onChange={(v) => setFilter(v as Filter)}
          data={[
            { value: 'all', label: t('players.filter.all', {}) },
            { value: 'online', label: `${t('players.filter.online', {})} (${counts.online})` },
            { value: 'ops', label: t('players.filter.ops', {}) },
            { value: 'whitelisted', label: t('players.filter.whitelisted', {}) },
            { value: 'banned', label: `${t('players.filter.banned', {})} (${counts.banned})` },
          ]}
        />
        <Select
          className='w-48'
          leftSection={<FontAwesomeIcon icon={faCircle} size='xs' />}
          value={sort}
          onChange={(v) => setSort((v as Sort) ?? 'activity')}
          data={[
            { value: 'activity', label: t('players.sort.activity', {}) },
            { value: 'online', label: t('players.sort.online', {}) },
            { value: 'name', label: t('players.sort.name', {}) },
          ]}
        />
      </Group>
      {isLoading ? (
        <Spinner.Centered />
      ) : players.length === 0 ? (
        <EmptyState icon={faUsers} title={t('players.emptyTitle', {})} description={t('players.empty', {})} />
      ) : (
        <div className='grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3 gap-3'>
          {players.map((p) => (
            <PlayerCard key={p.uuid} p={p} />
          ))}
        </div>
      )}
    </Stack>
  );
}

const VIEWS = ['list', 'map', 'chat'] as const;
type View = (typeof VIEWS)[number];

/** Players, the world map and the chat as tabs of one page. */
export default function PlayersPage() {
  const { t } = useExtTranslations();
  const can = useCan();
  const { data } = usePlayers();
  const [search, setSearch] = useState('');
  const [params, setParams] = useSearchParams();
  const allowed: Record<View, boolean> = { list: can.read, map: can.map, chat: can.chat };
  const requested = params.get('view') as View | null;
  const view: View =
    requested && VIEWS.includes(requested) && allowed[requested]
      ? requested
      : (VIEWS.find((v) => allowed[v]) ?? 'list');
  const online = data?.online_count ?? (data?.players ?? []).filter((p) => p.online).length;

  return (
    <ServerContentContainer
      title={t('players.title', {})}
      subtitle={t('players.subtitle', {
        online: String(online),
        max: String(data?.max_players ?? '?'),
        total: String(data?.players.length ?? 0),
      })}
      {...(view === 'list' ? { search, setSearch } : {})}
    >
      <Stack>
        <PluginBanner compact />
        <Tabs
          value={view}
          onChange={(v) =>
            setParams(
              (p) => {
                p.set('view', v ?? 'list');
                return p;
              },
              { replace: true },
            )
          }
          keepMounted={false}
        >
          <Tabs.List>
            {can.read && (
              <Tabs.Tab value='list' leftSection={<FontAwesomeIcon icon={faUsers} />}>
                {t('players.tabs.list', {})}
              </Tabs.Tab>
            )}
            {can.map && (
              <Tabs.Tab value='map' leftSection={<FontAwesomeIcon icon={faMapLocationDot} />}>
                {t('players.tabs.map', {})}
              </Tabs.Tab>
            )}
            {can.chat && (
              <Tabs.Tab value='chat' leftSection={<FontAwesomeIcon icon={faComments} />}>
                {t('players.tabs.chat', {})}
              </Tabs.Tab>
            )}
          </Tabs.List>
          <Tabs.Panel value='list' pt='md'>
            <PlayerList search={search} />
          </Tabs.Panel>
          <Tabs.Panel value='map' pt='md'>
            <MapView />
          </Tabs.Panel>
          <Tabs.Panel value='chat' pt='md'>
            <ChatView />
          </Tabs.Panel>
        </Tabs>
      </Stack>
    </ServerContentContainer>
  );
}
