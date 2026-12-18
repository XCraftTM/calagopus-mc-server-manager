import {
  faBan,
  faCircle,
  faComments,
  faCrown,
  faDrumstickBite,
  faEllipsisVertical,
  faGavel,
  faHandSparkles,
  faHeart,
  faListCheck,
  faSignal,
  faUser,
  faUserPlus,
  faUsers,
} from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text, Textarea } from '@mantine/core';
import { useQueryClient } from '@tanstack/react-query';
import { memo, type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Link, useNavigate, useParams, useSearchParams } from 'react-router';
import { httpErrorToHuman } from '@/api/axios.ts';
import ActionIcon from '@/elements/buttons/ActionIcon.tsx';
import Button from '@/elements/buttons/Button.tsx';
import ServerContentContainer from '@/elements/containers/ServerContentContainer.tsx';
import Badge from '@/elements/data-display/Badge.tsx';
import Card from '@/elements/data-display/Card.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import EmptyState from '@/elements/feedback/EmptyState.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import Select from '@/elements/input/Select.tsx';
import Group from '@/elements/layout/Group.tsx';
import SegmentedControl from '@/elements/layout/SegmentedControl.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import { Modal } from '@/elements/modals/Modal.tsx';
import { type ContextMenuItem, useContextMenu } from '@/elements/overlays/ContextMenu.tsx';
import Drawer from '@/elements/overlays/Drawer.tsx';
import Tooltip from '@/elements/overlays/Tooltip.tsx';
import { usePageBreakpoint } from '@/plugins/viewport/usePageBreakpoint.ts';
import { useToast } from '@/providers/ToastProvider.tsx';
import { BulkButton } from '../components/BulkActions.tsx';
import ChatDock, { type ChatPeer } from '../components/ChatView.tsx';
import ErrorBoundary from '../components/ErrorBoundary.tsx';
import PlayerSideList from '../components/PlayerSideList.tsx';
import PluginBanner from '../components/PluginBanner.tsx';
import RankTag from '../components/RankTag.tsx';
import { PlayerHead } from '../components/Skin.tsx';
import { api, qk } from '../lib/api.ts';
import { isSubmitEnter, useIncremental } from '../lib/browser.ts';
import { useLangFns } from '../lib/gameData.ts';
import { lastSeen, relativeTime, useCan, useOverview, usePlayers, useServerUuid } from '../lib/hooks.ts';
import { useLiveStream } from '../lib/stream.ts';
import type { PlayerSummary } from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';
import { type ActionDef, type ActionTarget, usePlayerActions } from './player/PlayerActions.tsx';
import PlayerDetail from './player/PlayerPage.tsx';

type Filter = 'all' | 'online' | 'ops' | 'whitelisted' | 'banned';
type Sort = 'activity' | 'last_played' | 'last_updated' | 'name' | 'op' | 'online';

const GAMEMODE_COLOR: Record<string, string> = {
  survival: 'green',
  creative: 'yellow',
  adventure: 'orange',
  spectator: 'gray',
};

/**
 * One player of the grid. The card itself is only a click target for the mouse; the name is the link
 * (keyboard, screen readers), so the menu button next to it is not a control inside a control.
 * Re-rendered only when this player's data changed (the list refreshes every second or two).
 */
const PlayerCard = memo(
  function PlayerCard({ p, onMenu }: { p: PlayerSummary; onMenu?: (p: PlayerSummary, x: number, y: number) => void }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const navigate = useNavigate();
  const names = useLangFns();
  const to = `/server/${server}/minecraft/players/${p.uuid}`;
  return (
    <Card
      withBorder
      className='mcm-player-card cursor-pointer'
      onClick={(e) => {
        // the name link and the menu button handle their own clicks
        if (!(e.target as HTMLElement).closest('a, button')) navigate(to);
      }}
      onContextMenu={
        onMenu
          ? (e) => {
              e.preventDefault();
              onMenu(p, e.clientX, e.clientY);
            }
          : undefined
      }
    >
      {onMenu && (
        <div className='mcm-player-card-menu'>
          <ActionIcon
            variant='subtle'
            aria-label={t('actions.titleFor', { name: p.name ?? p.uuid.slice(0, 8) })}
            onClick={(e) => {
              e.stopPropagation();
              const r = e.currentTarget.getBoundingClientRect();
              onMenu(p, r.left, r.bottom);
            }}
          >
            <FontAwesomeIcon icon={faEllipsisVertical} />
          </ActionIcon>
        </div>
      )}
      <Group wrap='nowrap' gap='md' align='flex-start'>
        <div className='relative'>
          <PlayerHead uuid={p.uuid} name={p.name} texture={p.skin} size={44} />
          <span className={`mcm-online-dot ${p.online ? 'mcm-online' : ''}`} />
        </div>
        <Stack gap={4} className='min-w-0 flex-1'>
          <Group gap={6} wrap='nowrap'>
            <RankTag rank={p.rank} />
            <Text fw={600} truncate component={Link} to={to} className='mcm-player-card-link'>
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
                {p.has_data || p.last_played || p.last_seen ? relativeTime(lastSeen(p)) : t('players.neverJoined', {})}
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
              {p.xp_level !== null && <Text size='xs'>{t('players.level', { level: String(p.xp_level) })}</Text>}
              {p.ping !== null && (
                <Text size='xs'>
                  <FontAwesomeIcon icon={faSignal} className='mr-1' />
                  {t('players.pingMs', { ping: String(p.ping) })}
                </Text>
              )}
            </Group>
          )}
        </Stack>
      </Group>
    </Card>
  );
  },
  (a, b) => !a.onMenu === !b.onMenu && (a.p === b.p || JSON.stringify(a.p) === JSON.stringify(b.p)),
);

const FILTERS: Filter[] = ['all', 'online', 'ops', 'whitelisted', 'banned'];
const SORTS: Sort[] = ['activity', 'last_played', 'last_updated', 'online', 'op', 'name'];
const SORT_LABELS: Record<Sort, string> = {
  activity: 'activity',
  last_played: 'lastPlayed',
  last_updated: 'lastUpdated',
  online: 'online',
  op: 'op',
  name: 'name',
};

/** Filter and sort, kept for the session (the list and the docked list share them). */
function useListPrefs() {
  const read = <T extends string>(key: string, allowed: T[], fallback: T): T => {
    try {
      const v = sessionStorage.getItem(`mcm-players-${key}`) as T | null;
      return v && allowed.includes(v) ? v : fallback;
    } catch {
      return fallback;
    }
  };
  const [filter, setFilterState] = useState<Filter>(() => read('filter', FILTERS, 'all'));
  const [sort, setSortState] = useState<Sort>(() => read('sort', SORTS, 'activity'));
  const store = (key: string, v: string) => {
    try {
      sessionStorage.setItem(`mcm-players-${key}`, v);
    } catch {
      // private mode: just not remembered
    }
  };
  return {
    filter,
    sort,
    setFilter: (f: Filter) => {
      setFilterState(f);
      store('filter', f);
    },
    setSort: (v: Sort) => {
      setSortState(v);
      store('sort', v);
    },
  };
}

function usePlayerListing(search: string, filter: Filter, sort: Sort) {
  const { data, isLoading, error } = usePlayers();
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
    const played = (p: PlayerSummary) => lastSeen(p) ?? 0;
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
      banned: all.filter((p) => p.banned).length,
    };
  }, [data]);
  return { players, counts, isLoading, error };
}

/** Filter (all, online, operators, …) and sort controls; `compact` for the docked list. */
function ListControls({
  prefs,
  counts,
  compact,
  extra,
}: {
  prefs: ReturnType<typeof useListPrefs>;
  counts: { online: number; banned: number };
  compact?: boolean;
  /** shown first (the whitelist button) */
  extra?: ReactNode;
}) {
  const { t } = useExtTranslations();
  const filterData = [
    { value: 'all', label: t('players.filter.all', {}) },
    { value: 'online', label: `${t('players.filter.online', {})} (${counts.online})` },
    { value: 'ops', label: t('players.filter.ops', {}) },
    { value: 'whitelisted', label: t('players.filter.whitelisted', {}) },
    { value: 'banned', label: `${t('players.filter.banned', {})} (${counts.banned})` },
  ];
  const sortData = SORTS.map((v) => ({
    value: v,
    label: t(`players.sort.${SORT_LABELS[v]}` as 'players.sort.name', {}),
  }));
  if (compact) {
    // the buttons get their own row: the docked list is narrow
    return (
      <Stack gap={6}>
        {extra && (
          <Group gap={6} wrap='nowrap'>
            {extra}
          </Group>
        )}
        <Group gap={6} wrap='nowrap'>
          <Select
            className='min-w-0 flex-1'
            size='xs'
            value={prefs.filter}
            onChange={(v) => v && prefs.setFilter(v as Filter)}
            data={filterData}
          />
          <Select
            className='min-w-0 flex-1'
            size='xs'
            value={prefs.sort}
            onChange={(v) => v && prefs.setSort(v as Sort)}
            data={sortData}
          />
        </Group>
      </Stack>
    );
  }
  return (
    <Group justify='space-between'>
      <Group gap='sm' className='min-w-0 max-w-full'>
        {extra}
        <div className='mcm-filter-scroll'>
          <SegmentedControl value={prefs.filter} onChange={(v) => prefs.setFilter(v as Filter)} data={filterData} />
        </div>
      </Group>
      <Select
        className='w-56'
        leftSection={<FontAwesomeIcon icon={faCircle} size='xs' />}
        value={prefs.sort}
        onChange={(v) => prefs.setSort((v as Sort) ?? 'activity')}
        data={sortData}
      />
    </Group>
  );
}

/** Right-click / ⋯ menu of a player card: the quick actions, the rest in submenus. */
function usePlayerMenu() {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const navigate = useNavigate();
  const host = usePlayerActions();
  const { showMenu } = useContextMenu();
  const { data } = usePlayers();
  const { data: overview } = useOverview();
  const item = (d: ActionDef): ContextMenuItem => ({
    type: 'action',
    icon: d.icon,
    label: d.label,
    color: d.danger ? 'red' : undefined,
    disabled: d.disabled,
    onClick: d.run,
  });
  const open = (p: PlayerSummary, x: number, y: number) => {
    const target: ActionTarget = {
      uuid: p.uuid,
      name: p.name,
      online: p.online,
      proxy: !!overview?.info.is_proxy,
      plugin: !!data?.plugin,
      banned: !!p.banned,
      opped: p.op_level !== null,
      whitelisted: p.whitelisted,
    };
    const defs = host.actions(target);
    const quick = (section: string) => defs.filter((d) => d.quick && d.section === section).map(item);
    const more = (section: string) => defs.filter((d) => !d.quick && d.section === section).map(item);
    const items: ContextMenuItem[] = [
      {
        type: 'action',
        icon: faUser,
        label: t('actions.openPlayer', {}),
        onClick: () => navigate(`/server/${server}/minecraft/players/${p.uuid}`),
      },
      { type: 'divider' },
      ...quick('player'),
      ...quick('moderation'),
    ];
    const playerMore = more('player');
    const moderationMore = more('moderation');
    if (playerMore.length || moderationMore.length) items.push({ type: 'divider' });
    if (playerMore.length)
      items.push({ type: 'action', icon: faHandSparkles, label: t('actions.player', {}), items: playerMore as never });
    if (moderationMore.length)
      items.push({ type: 'action', icon: faGavel, label: t('actions.moderation', {}), items: moderationMore as never });
    showMenu(x, y, items);
  };
  return { open, modal: host.modal };
}

/** Whitelists someone by name, also players who never joined; several names at once too. */
function WhitelistButton({ icon = false }: { icon?: boolean }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const client = useQueryClient();
  const { addToast } = useToast();
  const [opened, setOpened] = useState(false);
  const [names, setNames] = useState('');
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState<{ name: string; error: string }[]>([]);
  const list = [...new Set(names.split(/[\s,;]+/).filter(Boolean))];
  const valid = list.length > 0 && list.length <= 200 && list.every((n) => /^[A-Za-z0-9_]{1,16}$/.test(n));
  const submit = async () => {
    setBusy(true);
    setFailed([]);
    try {
      if (list.length === 1) {
        await api.whitelistName(server, list[0]);
        addToast(t('players.whitelistAdded', { name: list[0] }), 'success');
        setOpened(false);
        setNames('');
      } else {
        const r = await api.bulkWhitelist(server, list);
        const bad = r.results.filter((x) => !x.ok).map((x) => ({ name: x.name ?? '?', error: x.error ?? '' }));
        setFailed(bad);
        addToast(
          bad.length
            ? t('bulk.partial', { ok: String(r.succeeded), failed: String(r.failed) })
            : t('players.whitelistAddedMany', { count: String(r.succeeded) }),
          bad.length ? 'warning' : 'success',
        );
        // keep only the names that failed, to fix and retry
        setNames(bad.map((b) => b.name).join('\n'));
        if (!bad.length) setOpened(false);
      }
      client.invalidateQueries({ queryKey: qk(server, 'players') });
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      {icon ? (
        <Tooltip label={t('players.whitelistButton', {})}>
          <ActionIcon
            variant='light'
            size='input-xs'
            aria-label={t('players.whitelistButton', {})}
            onClick={() => setOpened(true)}
          >
            <FontAwesomeIcon icon={faUserPlus} />
          </ActionIcon>
        </Tooltip>
      ) : (
        <Button leftSection={<FontAwesomeIcon icon={faUserPlus} />} onClick={() => setOpened(true)}>
          {t('players.whitelistButton', {})}
        </Button>
      )}
      <Modal
        className='mcm-root'
        opened={opened}
        onClose={() => setOpened(false)}
        title={t('players.whitelistButton', {})}
      >
        <form
          onSubmit={(e) => {
            e.preventDefault();
            if (valid) void submit();
          }}
        >
          <Stack>
            <Textarea
              label={t('players.whitelistNames', {})}
              description={t('players.whitelistHelp', {})}
              value={names}
              autosize
              minRows={1}
              maxRows={8}
              onChange={(e) => setNames(e.currentTarget.value)}
              onKeyDown={(e) => {
                // Enter adds the single name; Shift+Enter starts the next line
                if (isSubmitEnter(e) && !e.shiftKey && list.length <= 1) {
                  e.preventDefault();
                  if (valid) void submit();
                }
              }}
              data-autofocus
            />
            {failed.length > 0 && (
              <div className='mcm-bulk-errors'>
                {failed.map((f) => (
                  <Text key={f.name} size='xs'>
                    <b>{f.name}</b>: {f.error}
                  </Text>
                ))}
              </div>
            )}
            <Group gap='xs'>
              <Button
                type='submit'
                leftSection={<FontAwesomeIcon icon={faUserPlus} />}
                loading={busy}
                disabled={!valid}
              >
                {list.length > 1
                  ? t('players.whitelistAddMany', { count: String(list.length) })
                  : t('actions.whitelistAdd', {})}
              </Button>
              <Button variant='default' onClick={() => setOpened(false)}>
                {t('common.cancel', {})}
              </Button>
            </Group>
          </Stack>
        </form>
      </Modal>
    </>
  );
}

/** The buttons next to the list's filters: whitelist by name, bulk actions and broadcast. */
function ListExtras({ icon = false }: { icon?: boolean }) {
  const can = useCan();
  return (
    <>
      {can.moderate && <WhitelistButton icon={icon} />}
      <BulkButton icon={icon} />
      <BulkButton icon={icon} broadcast />
    </>
  );
}

/** Cards rendered at first and added per step while scrolling (a big server has thousands of players). */
const GRID_STEP = 60;

function PlayerGrid({ search, prefs }: { search: string; prefs: ReturnType<typeof useListPrefs> }) {
  const { t } = useExtTranslations();
  const { players, counts, isLoading, error } = usePlayerListing(search, prefs.filter, prefs.sort);
  const menu = usePlayerMenu();
  // one callback for every card, always opening with the newest data
  const open = useRef(menu.open);
  open.current = menu.open;
  const onMenu = useCallback((p: PlayerSummary, x: number, y: number) => open.current(p, x, y), []);
  const list = useIncremental(players.length, GRID_STEP, { resetKey: `${search}|${prefs.filter}|${prefs.sort}` });
  return (
    <Stack>
      <ListControls prefs={prefs} counts={counts} extra={<ListExtras />} />
      {isLoading ? (
        <Spinner.Centered />
      ) : error && players.length === 0 ? (
        <Alert color='red'>{httpErrorToHuman(error)}</Alert>
      ) : players.length === 0 ? (
        <EmptyState icon={faUsers} title={t('players.emptyTitle', {})} description={t('players.empty', {})} />
      ) : (
        <>
          <div className='grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3 gap-3'>
            {players.slice(0, list.count).map((p) => (
              <PlayerCard key={p.uuid} p={p} onMenu={onMenu} />
            ))}
          </div>
          {list.more && <div ref={list.sentinel} className='mcm-list-sentinel' />}
        </>
      )}
      {menu.modal}
    </Stack>
  );
}

/** Nothing picked yet: the right side of the desktop layout. */
function NoPlayerSelected() {
  const { t } = useExtTranslations();
  const can = useCan();
  return (
    <div className='mcm-no-player'>
      <EmptyState icon={faUser} title={t('players.selectTitle', {})} description={t('players.selectHelp', {})}>
        {can.moderate && <WhitelistButton />}
      </EmptyState>
    </div>
  );
}

/**
 * Desktop: the (filtered, sorted) player list and the chat docked on the left, the selected
 * player (or nothing yet) on the right.
 */
function PlayerWorkspace({
  player,
  search,
  prefs,
  chat,
}: {
  player: string | undefined;
  search: string;
  prefs: ReturnType<typeof useListPrefs>;
  chat: boolean;
}) {
  const { players, counts } = usePlayerListing(search, prefs.filter, prefs.sort);
  const menu = usePlayerMenu();
  const peer = usePeer(player);
  const aside = useRef<HTMLElement>(null);
  // the docked column reaches from where it currently starts to the bottom of the screen
  useEffect(() => {
    const update = () => {
      const el = aside.current;
      if (el) el.style.setProperty('--mcm-aside-top', `${Math.max(16, Math.round(el.getBoundingClientRect().top))}px`);
    };
    update();
    // banners above it come and go
    const observer = new ResizeObserver(update);
    const page = aside.current?.parentElement?.parentElement;
    if (page) observer.observe(page);
    window.addEventListener('scroll', update, { capture: true, passive: true });
    window.addEventListener('resize', update);
    return () => {
      observer.disconnect();
      window.removeEventListener('scroll', update, { capture: true });
      window.removeEventListener('resize', update);
    };
  }, []);
  return (
    <div className='mcm-player-layout'>
      <aside ref={aside} className={`mcm-player-aside ${chat ? 'mcm-player-aside-chat' : ''}`}>
        <PlayerSideList current={player ?? null} players={players} onMenu={menu.open}>
          <ListControls prefs={prefs} counts={counts} compact extra={<ListExtras icon />} />
        </PlayerSideList>
        {chat && (
          <ErrorBoundary>
            <ChatDock current={peer} />
          </ErrorBoundary>
        )}
      </aside>
      {player ? (
        // keyed: nothing typed or opened for one player (vitals, a note, the item builder, a teleport
        // target) survives the switch to another
        <ErrorBoundary key={player}>
          <PlayerDetail key={player} player={player} />
        </ErrorBoundary>
      ) : (
        <NoPlayerSelected />
      )}
      {menu.modal}
    </div>
  );
}

/** Name and uuid of the open player, for their private chat. */
function usePeer(player: string | undefined): ChatPeer | null {
  const { data } = usePlayers();
  return useMemo(() => {
    if (!player) return null;
    const p = data?.players.find((x) => x.uuid === player);
    return p?.name ? { uuid: p.uuid, name: p.name } : null;
  }, [player, data]);
}

/** Phones and tablets: the chat behind a floating button, as a sheet from the bottom. */
function MobileChat({ player }: { player: string | undefined }) {
  const { t } = useExtTranslations();
  const [opened, setOpened] = useState(false);
  const peer = usePeer(player);
  return (
    <>
      <button type='button' className='mcm-chat-fab' aria-label={t('chat.open', {})} onClick={() => setOpened(true)}>
        <FontAwesomeIcon icon={faComments} />
      </button>
      <Drawer
        className='mcm-root'
        opened={opened}
        onClose={() => setOpened(false)}
        position='bottom'
        size='85%'
        title={t('chat.title', {})}
        classNames={{ body: 'mcm-chat-drawer-body', content: 'mcm-chat-drawer' }}
      >
        <ChatDock current={peer} />
      </Drawer>
    </>
  );
}

/**
 * The player list and the chat. Wide screens keep the list and chat docked on the left with the
 * selected player on the right; narrower ones show the cards, then the player, with the chat
 * behind a button.
 */
export default function PlayersPage() {
  const { t } = useExtTranslations();
  const can = useCan();
  const { player } = useParams<{ player?: string }>();
  const { data } = usePlayers();
  // the list, the open player and the world (clocks, compasses) arrive over one live stream
  const [params] = useSearchParams();
  // only what this user may see: the server leaves the rest out anyway
  useLiveStream(useServerUuid(), [
    ...(can.read ? ['players'] : []),
    ...(can.read && player ? [`player:${player}`] : []),
    // the Location tab's map: positions several times a second
    ...(can.map && player && params.get('tab') === 'location' ? ['positions'] : []),
    ...(can.settings ? ['world'] : []),
  ]);
  const [search, setSearch] = useState('');
  const prefs = useListPrefs();
  const server = useServerUuid();
  const navigate = useNavigate();
  // the docked layout needs about 1280px (the same breakpoint as the CSS)
  const wide = usePageBreakpoint('xl');
  const { data: overview } = useOverview();
  const proxy = !!overview?.info.is_proxy;
  // a proxy has no log chat; its chat comes from the helper plugin only
  const chat = can.chat && (!proxy || !!overview?.info.plugin);
  const online = data?.online_count ?? (data?.players ?? []).filter((p) => p.online).length;

  // old links: ?view=map
  useEffect(() => {
    if (params.get('view') === 'map') navigate(`/server/${server}/minecraft/map`, { replace: true });
  }, [params]);

  return (
    <ServerContentContainer
      title={t('players.title', {})}
      subtitle={t('players.subtitle', {
        online: String(online),
        max: String(data?.max_players ?? '?'),
        total: String(data?.players.length ?? 0),
      })}
      {...(can.read ? { search, setSearch } : {})}
    >
      <Stack>
        <PluginBanner compact />
        {!can.read ? (
          chat && (
            <Card withBorder padding={0} className='mcm-chat-standalone'>
              <ChatDock current={null} />
            </Card>
          )
        ) : wide ? (
          <PlayerWorkspace player={player} search={search} prefs={prefs} chat={chat} />
        ) : player ? (
          <ErrorBoundary key={player}>
            <PlayerDetail key={player} player={player} />
          </ErrorBoundary>
        ) : (
          <PlayerGrid search={search} prefs={prefs} />
        )}
        {can.read && !wide && chat && <MobileChat player={player} />}
      </Stack>
    </ServerContentContainer>
  );
}
