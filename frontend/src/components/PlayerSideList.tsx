import { faMagnifyingGlass } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text } from '@mantine/core';
import { useMemo, useState } from 'react';
import { useNavigate, useSearchParams } from 'react-router';
import TextInput from '@/elements/input/TextInput.tsx';
import { relativeTime, usePlayers, useServerUuid } from '../lib/hooks.ts';
import { useExtTranslations } from '../translations.ts';
import { PlayerHead } from './Skin.tsx';

/** Compact player list docked next to a player's page on wide screens (switches player, keeps the tab). */
export default function PlayerSideList({ current }: { current: string }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const navigate = useNavigate();
  const [params] = useSearchParams();
  const { data } = usePlayers();
  const [search, setSearch] = useState('');

  const players = useMemo(() => {
    const q = search.trim().toLowerCase();
    return (data?.players ?? [])
      .filter((p) => !q || p.name?.toLowerCase().includes(q) || p.uuid.includes(q))
      .sort(
        (a, b) =>
          Number(b.online) - Number(a.online) ||
          (b.last_seen ?? 0) - (a.last_seen ?? 0) ||
          (a.name ?? '').localeCompare(b.name ?? ''),
      );
  }, [data, search]);

  const tab = params.get('tab');
  return (
    <aside className='mcm-player-aside'>
      <TextInput
        size='xs'
        leftSection={<FontAwesomeIcon icon={faMagnifyingGlass} size='xs' />}
        placeholder={t('common.search', {})}
        value={search}
        onChange={(e) => setSearch(e.currentTarget.value)}
      />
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
                {p.online ? t('players.online', {}) : relativeTime(p.last_seen)}
              </Text>
            </span>
          </button>
        ))}
      </div>
    </aside>
  );
}
