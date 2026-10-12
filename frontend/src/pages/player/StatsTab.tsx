import { Table, Text } from '@mantine/core';
import { useQuery } from '@tanstack/react-query';
import { useMemo, useState } from 'react';
import Card from '@/elements/data-display/Card.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import TextInput from '@/elements/input/TextInput.tsx';
import Group from '@/elements/layout/Group.tsx';
import SegmentedControl from '@/elements/layout/SegmentedControl.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import { viewFromSpec } from '../../components/ItemBuilder.tsx';
import ItemIcon from '../../components/ItemIcon.tsx';
import { api, qk } from '../../lib/api.ts';
import { idPath, useLangFns } from '../../lib/gameData.ts';
import { formatDuration, useServerUuid } from '../../lib/hooks.ts';
import { formatNumber } from '../../lib/locale.ts';
import { useExtTranslations } from '../../translations.ts';

const CATEGORIES = [
  'custom',
  'mined',
  'crafted',
  'used',
  'broken',
  'picked_up',
  'dropped',
  'killed',
  'killed_by',
] as const;
type Category = (typeof CATEGORIES)[number];

const TIME_STATS = [
  'play_time',
  'play_one_minute',
  'time_since_death',
  'time_since_rest',
  'total_world_time',
  'sneak_time',
];

export function formatStat(key: string, value: number) {
  const k = idPath(key);
  if (TIME_STATS.includes(k)) return formatDuration((value / 20) * 1000);
  if (k.endsWith('_one_cm'))
    return value >= 100000 ? `${(value / 100000).toFixed(2)} km` : `${(value / 100).toFixed(1)} m`;
  if (k.startsWith('damage_')) return `${(value / 20).toFixed(1)} ♥`;
  return formatNumber(value);
}

function sum(map: Record<string, number> | undefined) {
  return Object.values(map ?? {}).reduce((a, b) => a + b, 0);
}

export default function StatsTab({ uuid }: { uuid: string }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const names = useLangFns();
  const { data, isLoading, error } = useQuery({
    queryKey: qk(server, 'stats', uuid),
    queryFn: () => api.stats(server, uuid),
  });
  const [category, setCategory] = useState<Category>('custom');
  const [search, setSearch] = useState('');

  const stats = data?.stats ?? {};
  const get = (cat: string) => stats[`minecraft:${cat}`] ?? {};
  const custom = get('custom');
  const c = (k: string) => custom[`minecraft:${k}`] ?? 0;

  const highlights: [string, string][] = [
    [t('stats.playTime', {}), formatStat('play_time', c('play_time') || c('play_one_minute'))],
    [t('stats.deaths', {}), formatNumber(c('deaths'))],
    [t('stats.mobKills', {}), formatNumber(c('mob_kills'))],
    [t('stats.playerKills', {}), formatNumber(c('player_kills'))],
    [t('stats.walked', {}), formatStat('walk_one_cm', c('walk_one_cm') + c('sprint_one_cm'))],
    [t('stats.blocksMined', {}), formatNumber(sum(get('mined')))],
    [t('stats.itemsCrafted', {}), formatNumber(sum(get('crafted')))],
    [
      t('stats.blocksPlaced', {}),
      formatNumber(
        sum(
          Object.fromEntries(
            Object.entries(get('used')).filter(([k]) => !/sword|axe|pickaxe|shovel|hoe|bow|potion|_egg/.test(k)),
          ),
        ),
      ),
    ],
    [t('stats.damageDealt', {}), formatStat('damage_dealt', c('damage_dealt'))],
    [t('stats.damageTaken', {}), formatStat('damage_taken', c('damage_taken'))],
    [t('stats.jumps', {}), formatNumber(c('jump'))],
    [t('stats.itemsBroken', {}), formatNumber(sum(get('broken')))],
  ];

  const rows = useMemo(() => {
    const entries = Object.entries(stats[`minecraft:${category}`] ?? {});
    const label = (k: string) =>
      category === 'custom'
        ? names.stat(k)
        : category === 'killed' || category === 'killed_by'
          ? names.entity(k)
          : names.item(k);
    const q = search.trim().toLowerCase();
    return entries
      .map(([k, v]) => ({ key: k, label: label(k), value: v }))
      .filter((r) => !q || r.label.toLowerCase().includes(q) || r.key.includes(q))
      .sort((a, b) => b.value - a.value);
  }, [stats, category, search, names]);
  const max = Math.max(1, ...rows.map((r) => r.value));

  if (isLoading) return <Spinner.Centered />;
  if (error) return <Alert color='red'>{t('stats.failed', {})}</Alert>;
  if (Object.keys(stats).length === 0) return <Alert color='gray'>{t('stats.empty', {})}</Alert>;

  return (
    <Stack>
      <div className='grid grid-cols-2 md:grid-cols-3 xl:grid-cols-6 gap-3'>
        {highlights.map(([label, value]) => (
          <Card key={label} withBorder p='sm'>
            <Text size='xs' c='dimmed'>
              {label}
            </Text>
            <Text fw={700} size='lg'>
              {value}
            </Text>
          </Card>
        ))}
      </div>
      <Group justify='space-between'>
        <SegmentedControl
          value={category}
          onChange={(v) => setCategory(v as Category)}
          data={CATEGORIES.map((cat) => ({
            value: cat,
            label: `${t(`stats.categories.${cat}`, {})} (${Object.keys(stats[`minecraft:${cat}`] ?? {}).length})`,
          }))}
        />
        <TextInput
          placeholder={t('common.search', {})}
          value={search}
          onChange={(e) => setSearch(e.currentTarget.value)}
          className='w-56'
        />
      </Group>
      <Card withBorder p={0}>
        <Table striped highlightOnHover>
          <Table.Tbody>
            {rows.map((r) => (
              <Table.Tr key={r.key}>
                <Table.Td width={44}>
                  {category !== 'custom' && (
                    <ItemIcon
                      item={viewFromSpec({
                        id: category === 'killed' || category === 'killed_by' ? `${r.key}_spawn_egg` : r.key,
                        count: 1,
                      })}
                      size={24}
                    />
                  )}
                </Table.Td>
                <Table.Td>
                  <Text size='sm'>{r.label}</Text>
                  <Text size='xs' c='dimmed'>
                    {r.key}
                  </Text>
                </Table.Td>
                <Table.Td width='35%'>
                  <div className='mcm-statbar'>
                    <span style={{ width: `${(r.value / max) * 100}%` }} />
                  </div>
                </Table.Td>
                <Table.Td ta='right' width={140}>
                  <Text size='sm' fw={600}>
                    {category === 'custom' ? formatStat(r.key, r.value) : formatNumber(r.value)}
                  </Text>
                </Table.Td>
              </Table.Tr>
            ))}
          </Table.Tbody>
        </Table>
      </Card>
    </Stack>
  );
}
