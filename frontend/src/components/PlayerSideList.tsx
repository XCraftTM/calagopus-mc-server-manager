import { faEllipsisVertical } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text } from '@mantine/core';
import type { ReactNode } from 'react';
import { useNavigate, useSearchParams } from 'react-router';
import { useIncremental } from '../lib/browser.ts';
import { lastSeen, relativeTime, useServerUuid } from '../lib/hooks.ts';
import type { PlayerSummary } from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';
import RankTag from './RankTag.tsx';
import { PlayerHead } from './Skin.tsx';

/** Rows rendered at first and added per step while scrolling. */
const STEP = 80;

/** Compact player list docked on the left on wide screens (switches player, keeps the tab). */
export default function PlayerSideList({
  current,
  players,
  onMenu,
  children,
}: {
  current: string | null;
  /** already filtered and sorted (the page's search box, filter and sort) */
  players: PlayerSummary[];
  /** right-click / ⋮: the player's quick actions */
  onMenu?: (p: PlayerSummary, x: number, y: number) => void;
  /** the filter/sort controls */
  children?: ReactNode;
}) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const navigate = useNavigate();
  const [params] = useSearchParams();

  const tab = params.get('tab');
  // long lists render as far as they are scrolled; the open player is always among the rows
  const list = useIncremental(players.length, STEP, {
    atLeast: current ? players.findIndex((p) => p.uuid === current) + 1 : 0,
  });
  return (
    <div className='mcm-player-aside-players'>
      {children}
      <div className='mcm-player-aside-list'>
        {players.length === 0 && (
          <Text size='xs' c='dimmed' p='xs'>
            {t('players.empty', {})}
          </Text>
        )}
        {players.slice(0, list.count).map((p) => (
          <div
            key={p.uuid}
            className={`mcm-player-aside-row ${p.uuid === current ? 'mcm-player-aside-active' : ''}`}
            onContextMenu={
              onMenu
                ? (e) => {
                    e.preventDefault();
                    onMenu(p, e.clientX, e.clientY);
                  }
                : undefined
            }
          >
            <button
              type='button'
              className='mcm-player-aside-main'
              aria-current={p.uuid === current ? 'page' : undefined}
              onClick={() =>
                navigate(`/server/${server}/minecraft/players/${p.uuid}${tab ? `?tab=${encodeURIComponent(tab)}` : ''}`)
              }
            >
              <span className='relative'>
                <PlayerHead uuid={p.uuid} name={p.name} texture={p.skin} size={28} />
                <span className={`mcm-online-dot ${p.online ? 'mcm-online' : ''}`} />
              </span>
              <span className='min-w-0'>
                <span className='mcm-name-row'>
                  <RankTag rank={p.rank} size='xs' />
                  <Text size='sm' fw={500} truncate>
                    {p.name ?? p.uuid.slice(0, 8)}
                  </Text>
                </span>
                <Text size='xs' c='dimmed' truncate>
                  {p.online
                    ? t('players.online', {})
                    : p.has_data || p.last_played || p.last_seen
                      ? relativeTime(lastSeen(p))
                      : t('players.neverJoined', {})}
                </Text>
              </span>
            </button>
            {onMenu && (
              <button
                type='button'
                className='mcm-player-aside-menu'
                aria-label={t('actions.titleFor', { name: p.name ?? p.uuid.slice(0, 8) })}
                onClick={(e) => {
                  const r = e.currentTarget.getBoundingClientRect();
                  onMenu(p, r.left, r.bottom);
                }}
              >
                <FontAwesomeIcon icon={faEllipsisVertical} />
              </button>
            )}
          </div>
        ))}
        {list.more && <div ref={list.sentinel} className='mcm-list-sentinel' />}
      </div>
    </div>
  );
}
