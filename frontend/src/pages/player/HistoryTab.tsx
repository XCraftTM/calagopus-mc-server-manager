import {
  faArrowRightArrowLeft,
  faArrowRightFromBracket,
  faArrowRightToBracket,
  faDoorOpen,
  faEarthEurope,
  faGamepad,
  faKhanda,
  faSkull,
  faTrophy,
} from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text } from '@mantine/core';
import { useQuery } from '@tanstack/react-query';
import { useMemo } from 'react';
import Card from '@/elements/data-display/Card.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import Timeline from '@/elements/layout/Timeline.tsx';
import McText from '../../components/McText.tsx';
import { api, qk } from '../../lib/api.ts';
import { useLangFns } from '../../lib/gameData.ts';
import { formatDuration, useServerUuid } from '../../lib/hooks.ts';
import { formatDateTime } from '../../lib/locale.ts';
import type { HistoryEvent } from '../../lib/types.ts';
import { useExtTranslations } from '../../translations.ts';

const ICONS: Record<string, typeof faSkull> = {
  join: faArrowRightToBracket,
  quit: faArrowRightFromBracket,
  kick: faDoorOpen,
  death: faSkull,
  kill: faKhanda,
  advancement: faTrophy,
  gamemode: faGamepad,
  world: faEarthEurope,
  server: faArrowRightArrowLeft,
};

/** Local calendar date (`YYYY-MM-DD`) so day slicing and bucketing agree across timezones. */
function localDay(d: Date) {
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

/** Online minutes per day for the last 30 days, from join/quit pairs. */
function activity(events: HistoryEvent[]) {
  const days = new Map<string, number>();
  for (const e of events) {
    if (e.type !== 'quit' || typeof e.session_ms !== 'number') continue;
    const end = e.t;
    let start = end - (e.session_ms as number);
    while (start < end) {
      const d = new Date(start);
      const dayEnd = new Date(d.getFullYear(), d.getMonth(), d.getDate() + 1).getTime();
      const slice = Math.min(end, dayEnd) - start;
      const key = localDay(d);
      days.set(key, (days.get(key) ?? 0) + slice);
      start += slice;
    }
  }
  const now = new Date();
  const out: { day: string; minutes: number }[] = [];
  for (let i = 29; i >= 0; i--) {
    const key = localDay(new Date(now.getFullYear(), now.getMonth(), now.getDate() - i));
    out.push({ day: key, minutes: Math.round((days.get(key) ?? 0) / 60000) });
  }
  return out;
}

export default function HistoryTab({ uuid }: { uuid: string }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const names = useLangFns();
  const { data, isLoading, error } = useQuery({
    queryKey: qk(server, 'history', uuid),
    queryFn: () => api.history(server, uuid),
    refetchInterval: 30_000,
  });

  const days = useMemo(() => activity(data ?? []), [data]);
  const maxMinutes = Math.max(1, ...days.map((d) => d.minutes));
  const sessions = (data ?? []).filter((e) => e.type === 'quit' && typeof e.session_ms === 'number');
  const totalMs = sessions.reduce((a, e) => a + (e.session_ms as number), 0);

  const describe = (e: HistoryEvent): React.ReactNode => {
    const where =
      typeof e.x === 'number'
        ? ` · ${names.dimension(String(e.dimension ?? 'minecraft:overworld'))} ${Math.floor(e.x as number)}, ${Math.floor(e.y as number)}, ${Math.floor(e.z as number)}`
        : '';
    switch (e.type) {
      case 'join':
        return t('history.join', {}) + where;
      case 'quit':
        return `${t('history.quit', {})}${typeof e.session_ms === 'number' ? ` (${formatDuration(e.session_ms as number)})` : ''}${where}`;
      case 'kick':
        return `${t('history.kick', {})}: ${String(e.reason ?? '')}`;
      case 'death':
        return e.message ? (
          <McText component={String(e.message)} scale={1} shadow={false} />
        ) : (
          t('history.death', {}) + where
        );
      case 'kill':
        return t('history.kill', { victim: String(e.victim ?? '?') }) + where;
      case 'advancement':
        return t('history.advancement', {
          name:
            names.lang?.[`advancements.${String(e.advancement).split(':')[1]?.replace(/\//g, '.')}.title`] ??
            String(e.advancement),
        });
      case 'gamemode':
        return t('history.gamemode', { from: String(e.from), to: String(e.to) });
      case 'world':
        return t('history.world', {
          from: names.dimension(String(e.from)),
          to: names.dimension(String(e.dimension ?? '')),
        });
      case 'server':
        return t('history.server', { server: String(e.server) });
      default:
        return e.type;
    }
  };

  if (isLoading) return <Spinner.Centered />;
  if (error) return <Alert color='red'>{t('history.failed', {})}</Alert>;
  if (!data || data.length === 0) return <Alert color='gray'>{t('history.empty', {})}</Alert>;

  return (
    <Stack>
      <Card withBorder>
        <Group justify='space-between' mb='sm'>
          <Text fw={600}>{t('history.activity', {})}</Text>
          <Text size='sm' c='dimmed'>
            {t('history.summary', { sessions: String(sessions.length), time: formatDuration(totalMs) })}
          </Text>
        </Group>
        <div className='mcm-activity' role='img' aria-label={t('history.activity', {})}>
          {days.map((d) => (
            <span
              key={d.day}
              title={`${d.day}: ${d.minutes} min`}
              style={{ height: `${Math.max(2, (d.minutes / maxMinutes) * 100)}%` }}
              className={d.minutes ? '' : 'mcm-activity-empty'}
            />
          ))}
        </div>
      </Card>
      <Card withBorder>
        <Timeline bulletSize={26} lineWidth={2}>
          {[...data]
            .reverse()
            .slice(0, 300)
            .map((e, i) => (
              <Timeline.Item
                key={`${e.t}-${i}`}
                bullet={<FontAwesomeIcon icon={ICONS[e.type] ?? faGamepad} size='xs' />}
              >
                <Text size='sm'>{describe(e)}</Text>
                <Text size='xs' c='dimmed'>
                  {formatDateTime(e.t)}
                  {e.ip ? ` · ${String(e.ip)}` : ''}
                </Text>
              </Timeline.Item>
            ))}
        </Timeline>
      </Card>
    </Stack>
  );
}
