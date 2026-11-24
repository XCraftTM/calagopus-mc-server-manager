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

/** An item for each general statistic, like a stats screen would draw one. */
const CUSTOM_ICONS: Record<string, string> = {
  animals_bred: 'wheat',
  aviate_one_cm: 'elytra',
  bell_ring: 'bell',
  boat_one_cm: 'oak_boat',
  clean_armor: 'leather_chestplate',
  clean_banner: 'white_banner',
  clean_shulker_box: 'shulker_box',
  climb_one_cm: 'ladder',
  crouch_one_cm: 'leather_boots',
  damage_absorbed: 'golden_apple',
  damage_blocked_by_shield: 'shield',
  damage_dealt: 'iron_sword',
  damage_dealt_absorbed: 'iron_sword',
  damage_dealt_resisted: 'iron_sword',
  damage_resisted: 'iron_chestplate',
  damage_taken: 'red_dye',
  deaths: 'skeleton_skull',
  drop: 'dropper',
  eat_cake_slice: 'cake',
  enchant_item: 'enchanting_table',
  fall_one_cm: 'feather',
  fill_cauldron: 'cauldron',
  fish_caught: 'fishing_rod',
  fly_one_cm: 'phantom_membrane',
  happy_ghast_one_cm: 'white_harness',
  horse_one_cm: 'saddle',
  inspect_dispenser: 'dispenser',
  inspect_dropper: 'dropper',
  inspect_hopper: 'hopper',
  interact_with_anvil: 'anvil',
  interact_with_beacon: 'beacon',
  interact_with_blast_furnace: 'blast_furnace',
  interact_with_brewingstand: 'brewing_stand',
  interact_with_campfire: 'campfire',
  interact_with_cartography_table: 'cartography_table',
  interact_with_crafting_table: 'crafting_table',
  interact_with_furnace: 'furnace',
  interact_with_grindstone: 'grindstone',
  interact_with_lectern: 'lectern',
  interact_with_loom: 'loom',
  interact_with_smithing_table: 'smithing_table',
  interact_with_smoker: 'smoker',
  interact_with_stonecutter: 'stonecutter',
  jump: 'slime_ball',
  leave_game: 'oak_door',
  minecart_one_cm: 'minecart',
  mob_kills: 'zombie_head',
  nautilus_one_cm: 'nautilus_shell',
  open_barrel: 'barrel',
  open_chest: 'chest',
  open_enderchest: 'ender_chest',
  open_shulker_box: 'shulker_box',
  pig_one_cm: 'carrot_on_a_stick',
  play_noteblock: 'note_block',
  play_one_minute: 'clock',
  play_record: 'music_disc_13',
  play_time: 'clock',
  player_kills: 'diamond_sword',
  pot_flower: 'flower_pot',
  raid_trigger: 'ominous_bottle',
  raid_win: 'totem_of_undying',
  sleep_in_bed: 'red_bed',
  sneak_time: 'leather_leggings',
  sprint_one_cm: 'sugar',
  strider_one_cm: 'warped_fungus_on_a_stick',
  swim_one_cm: 'water_bucket',
  talked_to_villager: 'emerald',
  target_hit: 'target',
  time_since_death: 'totem_of_undying',
  time_since_rest: 'white_bed',
  total_world_time: 'grass_block',
  traded_with_villager: 'emerald',
  trigger_trapped_chest: 'trapped_chest',
  tune_noteblock: 'note_block',
  use_cauldron: 'cauldron',
  walk_on_water_one_cm: 'lily_pad',
  walk_one_cm: 'leather_boots',
  walk_under_water_one_cm: 'turtle_helmet',
};

const UNITS = ['distance', 'time', 'damage', 'count'] as const;
type Unit = (typeof UNITS)[number];

/** What a general statistic counts: rows of different units are grouped and get their own bar scale. */
function unitOf(key: string): Unit {
  const k = idPath(key);
  if (TIME_STATS.includes(k)) return 'time';
  if (k.endsWith('_one_cm')) return 'distance';
  if (k.startsWith('damage_')) return 'damage';
  return 'count';
}

export function formatStat(key: string, value: number) {
  switch (unitOf(key)) {
    case 'time':
      return formatDuration((value / 20) * 1000);
    case 'distance':
      return value >= 100000 ? `${(value / 100000).toFixed(2)} km` : `${(value / 100).toFixed(1)} m`;
    case 'damage':
      return `${(value / 20).toFixed(1)} ♥`;
    default:
      return formatNumber(value);
  }
}

const ON_FOOT = ['walk_one_cm', 'sprint_one_cm', 'crouch_one_cm', 'walk_on_water_one_cm', 'walk_under_water_one_cm'];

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
    [
      t('stats.walked', {}),
      formatStat(
        'walk_one_cm',
        ON_FOOT.reduce((a, k) => a + c(k), 0),
      ),
    ],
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
    return (
      entries
        .map(([k, v]) => ({ key: k, label: label(k), value: v, unit: category === 'custom' ? unitOf(k) : 'count' }))
        .filter((r) => !q || r.label.toLowerCase().includes(q) || r.key.includes(q))
        // general statistics mix distances, times and counts: one group per unit, so the bars compare like with like
        .sort((a, b) => UNITS.indexOf(a.unit) - UNITS.indexOf(b.unit) || b.value - a.value)
    );
  }, [stats, category, search, names]);
  const max = useMemo(() => {
    const m: Partial<Record<Unit, number>> = {};
    for (const r of rows) m[r.unit] = Math.max(m[r.unit] ?? 1, r.value);
    return m;
  }, [rows]);
  const grouped = new Set(rows.map((r) => r.unit)).size > 1;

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
            {rows.flatMap((r, i) => [
              ...(grouped && rows[i - 1]?.unit !== r.unit
                ? [
                    <Table.Tr key={`unit-${r.unit}`} className='mcm-stat-group'>
                      <Table.Td colSpan={4}>
                        <Text size='xs' fw={600} c='dimmed' tt='uppercase'>
                          {t(`stats.units.${r.unit}`, {})}
                        </Text>
                      </Table.Td>
                    </Table.Tr>,
                  ]
                : []),
              <Table.Tr key={r.key}>
                <Table.Td width={44}>
                  {category !== 'custom' ? (
                    <ItemIcon
                      item={viewFromSpec({
                        id: category === 'killed' || category === 'killed_by' ? `${r.key}_spawn_egg` : r.key,
                        count: 1,
                      })}
                      size={24}
                    />
                  ) : (
                    CUSTOM_ICONS[idPath(r.key)] && (
                      <ItemIcon
                        item={viewFromSpec({ id: `minecraft:${CUSTOM_ICONS[idPath(r.key)]}`, count: 1 })}
                        size={24}
                      />
                    )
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
                    <span style={{ width: `${(r.value / (max[r.unit] ?? 1)) * 100}%` }} />
                  </div>
                </Table.Td>
                <Table.Td ta='right' width={140}>
                  <Text size='sm' fw={600}>
                    {category === 'custom' ? formatStat(r.key, r.value) : formatNumber(r.value)}
                  </Text>
                </Table.Td>
              </Table.Tr>,
            ])}
          </Table.Tbody>
        </Table>
      </Card>
    </Stack>
  );
}
