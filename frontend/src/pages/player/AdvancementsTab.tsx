import { Progress, Text } from '@mantine/core';
import { useQuery } from '@tanstack/react-query';
import { useMemo, useState } from 'react';
import Card from '@/elements/data-display/Card.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import Group from '@/elements/layout/Group.tsx';
import SegmentedControl from '@/elements/layout/SegmentedControl.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import Tooltip from '@/elements/overlays/Tooltip.tsx';
import { useServerStore } from '@/stores/server.ts';
import { viewFromSpec } from '../../components/ItemBuilder.tsx';
import ItemIcon from '../../components/ItemIcon.tsx';
import McText from '../../components/McText.tsx';
import { api, assetUrl, qk } from '../../lib/api.ts';
import { useGameLang } from '../../lib/gameData.ts';
import { useServerUuid } from '../../lib/hooks.ts';
import { plainText } from '../../lib/text.ts';
import type { AdvancementDef } from '../../lib/types.ts';
import { useExtTranslations } from '../../translations.ts';

const TAB_ORDER = ['story', 'nether', 'end', 'adventure', 'husbandry'];

function Frame({ def, done }: { def: AdvancementDef; done: boolean }) {
  const server = useServerStore((s) => s.server.uuid);
  const frame = def.frame === 'goal' ? 'goal' : def.frame === 'challenge' ? 'challenge' : 'task';
  return (
    <span className='mcm-adv-frame'>
      <img
        src={assetUrl(
          server,
          `assets/minecraft/textures/gui/sprites/advancements/${frame}_frame_${done ? 'obtained' : 'unobtained'}.png`,
        )}
        alt=''
      />
      {def.icon && <ItemIcon item={viewFromSpec({ id: def.icon, count: 1 })} size={32} />}
    </span>
  );
}

export default function AdvancementsTab({ uuid }: { uuid: string }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const lang = useGameLang();
  const { data, isLoading, error } = useQuery({
    queryKey: qk(server, 'advancements', uuid),
    queryFn: () => api.advancements(server, uuid),
  });
  const [show, setShow] = useState<'all' | 'done' | 'todo'>('all');

  const groups = useMemo(() => {
    if (!data) return [];
    const progress = new Map(data.progress.map((p) => [p.id, p]));
    const defs = data.definitions.length
      ? data.definitions
      : data.progress.map(
          (p) =>
            ({
              id: p.id,
              parent: null,
              title: p.id,
              description: '',
              icon: null,
              frame: 'task',
              hidden: false,
              requirements: Object.keys(p.criteria).length || 1,
            }) as AdvancementDef,
        );
    const byTab = new Map<string, { def: AdvancementDef; done: boolean; got: number }[]>();
    for (const def of defs) {
      const p = progress.get(def.id);
      const done = !!p?.done;
      if (def.hidden && !p) continue;
      if (show === 'done' && !done) continue;
      if (show === 'todo' && done) continue;
      const tab = def.id.split(':')[1]?.split('/')[0] ?? 'other';
      const list = byTab.get(tab) ?? [];
      list.push({ def, done, got: Object.keys(p?.criteria ?? {}).length });
      byTab.set(tab, list);
    }
    return [...byTab.entries()].sort(([a], [b]) => (TAB_ORDER.indexOf(a) + 1 || 99) - (TAB_ORDER.indexOf(b) + 1 || 99));
  }, [data, show]);

  if (isLoading) return <Spinner.Centered />;
  if (error || !data) return <Alert color='red'>{t('advancements.failed', {})}</Alert>;

  const total = data.definitions.length || data.progress.length;
  const doneCount = data.progress.filter(
    (p) => p.done && (data.definitions.length === 0 || data.definitions.some((d) => d.id === p.id)),
  ).length;

  return (
    <Stack>
      <Card withBorder>
        <Group justify='space-between' mb='xs'>
          <Text fw={600}>{t('advancements.progress', { done: String(doneCount), total: String(total) })}</Text>
          <SegmentedControl
            value={show}
            onChange={(v) => setShow(v as typeof show)}
            data={[
              { value: 'all', label: t('advancements.all', {}) },
              { value: 'done', label: t('advancements.done', {}) },
              { value: 'todo', label: t('advancements.todo', {}) },
            ]}
          />
        </Group>
        <Progress value={total ? (doneCount / total) * 100 : 0} />
      </Card>
      {groups.map(([tab, items]) => {
        const root = items.find((i) => !i.def.parent);
        return (
          <Card key={tab} withBorder>
            <Text fw={600} mb='sm'>
              {root ? plainText(root.def.title, lang) : tab}
            </Text>
            <div className='mcm-adv-grid'>
              {items.map(({ def, done, got }) => (
                <Tooltip
                  key={def.id}
                  multiline
                  w={260}
                  label={
                    <Stack gap={4}>
                      <McText
                        component={def.title}
                        base={{ color: def.frame === 'challenge' ? 'dark_purple' : done ? 'yellow' : 'white' }}
                        scale={2}
                      />
                      <McText component={def.description} base={{ color: 'green' }} scale={1} shadow={false} />
                      {def.requirements > 1 && (
                        <Text size='xs'>
                          {t('advancements.criteria', { got: String(got), total: String(def.requirements) })}
                        </Text>
                      )}
                    </Stack>
                  }
                >
                  <div className={`mcm-adv ${done ? 'mcm-adv-done' : ''}`}>
                    <Frame def={def} done={done} />
                    <Text size='xs' ta='center' lineClamp={2}>
                      {plainText(def.title, lang)}
                    </Text>
                  </div>
                </Tooltip>
              ))}
            </div>
          </Card>
        );
      })}
    </Stack>
  );
}
