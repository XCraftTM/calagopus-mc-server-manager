import { Text } from '@mantine/core';
import type { ReactNode } from 'react';
import { useNavigate, useSearchParams } from 'react-router';
import { relativeTime, useServerUuid } from '../lib/hooks.ts';
import type { PlayerSummary } from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';
import { PlayerHead } from './Skin.tsx';

/** Compact player list docked next to a player's page on wide screens (switches player, keeps the tab). */
export default function PlayerSideList({
  current,
  players,
  children,
}: {
  current: string;
  /** already filtered and sorted (the page's search box, filter and sort) */
  players: PlayerSummary[];
  /** the filter/sort controls */
  children?: ReactNode;
}) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const navigate = useNavigate();
  const [params] = useSearchParams();

  const tab = params.get('tab');
  return (
    <aside className='mcm-player-aside'>
      {children}
      <div className='mcm-player-aside-list'>
        {players.map((p) => (
          <button
            key={p.uuid}
            type='button'
            className={`mcm-player-aside-row ${p.uuid === current ? 'mcm-player-aside-active' : ''}`}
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
              <Text size='sm' fw={500} truncate>
                {p.name ?? p.uuid.slice(0, 8)}
              </Text>
              <Text size='xs' c='dimmed' truncate>
                {p.online ? t('players.online', {}) : relativeTime(p.last_played ?? p.last_seen)}
              </Text>
            </span>
          </button>
        ))}
      </div>
    </aside>
  );
}
