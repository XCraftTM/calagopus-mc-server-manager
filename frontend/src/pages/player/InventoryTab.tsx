import { faBoxOpen, faBroom, faChevronDown, faGift, faXmark } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text } from '@mantine/core';
import { useEffect, useMemo, useState } from 'react';
import Button from '@/elements/buttons/Button.tsx';
import Card from '@/elements/data-display/Card.tsx';
import Group from '@/elements/layout/Group.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import Tabs from '@/elements/layout/Tabs.tsx';
import ConfirmationModal from '@/elements/modals/ConfirmationModal.tsx';
import Menu from '@/elements/overlays/Menu.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import { ContainerGrid, PlayerInventory } from '../../components/InventoryGrid.tsx';
import ItemBuilder, { specFromView } from '../../components/ItemBuilder.tsx';
import ItemIcon from '../../components/ItemIcon.tsx';
import type { DragPayload } from '../../components/ItemSlot.tsx';
import { PlayerModel } from '../../components/Skin.tsx';
import { itemName, useGameLang } from '../../lib/gameData.ts';
import { useCan, usePlayerMutations } from '../../lib/hooks.ts';
import { flatten } from '../../lib/text.ts';
import type { InventoryOp, ItemSpec, ItemView, PlayerDetail, PlayerView } from '../../lib/types.ts';
import { useExtTranslations } from '../../translations.ts';

/** Item currently in a player storage slot (`inv:N`, `ender:N`, `armor:head`, `offhand`). */
function itemAt(view: PlayerView, slot: string): ItemView | null {
  const [kind, idx] = slot.split(':');
  if (kind === 'inv') return view.inventory.find((i) => i.slot === Number(idx)) ?? null;
  if (kind === 'ender') return view.ender_chest.find((i) => i.slot === Number(idx)) ?? null;
  if (kind === 'armor') return view.equipment[idx as 'head' | 'chest' | 'legs' | 'feet'] ?? null;
  if (kind === 'offhand') return view.equipment.offhand;
  return null;
}

const containerGroup = (parent: string) => `container:${parent}`;
const parentOf = (group: string) => (group.startsWith('container:') ? group.slice('container:'.length) : null);
const indexOf = (slot: string) => Number(slot.split(':')[1]);

function withContainer(parent: ItemView, entries: { slot: number; item: ItemSpec }[]): ItemSpec {
  return { ...specFromView(parent), container: entries.sort((a, b) => a.slot - b.slot) };
}

function containerEntries(parent: ItemView) {
  return (parent.container ?? []).map((c) => ({ slot: c.slot ?? 0, item: specFromView(c) }));
}

export default function InventoryTab({ detail }: { detail: PlayerDetail }) {
  const { t } = useExtTranslations();
  const lang = useGameLang();
  const can = useCan();
  const { addToast } = useToast();
  const view = detail.data!;
  const m = usePlayerMutations(view.uuid, detail.summary.name);
  const editable = can.inventory && detail.editable;
  const [tab, setTab] = useState<string>('player');
  const [open, setOpen] = useState<string[]>([]);
  const [builder, setBuilder] = useState<{ group: string; slot: string; item: ItemView | null } | null>(null);
  const [clear, setClear] = useState<Extract<InventoryOp, { op: 'clear' }> | null>(null);

  // close tabs whose container is gone (moved, deleted, replaced)
  useEffect(() => {
    setOpen((o) => o.filter((s) => itemAt(view, s)?.container));
  }, [view]);
  useEffect(() => {
    if (tab !== 'player' && tab !== 'ender' && !open.includes(tab)) setTab('player');
  }, [open, tab]);

  const send = (ops: InventoryOp[]) => m.inventory(ops).catch(() => undefined);

  const resolve = (p: DragPayload): ItemView | null => {
    const parent = parentOf(p.group);
    if (!parent) return itemAt(view, p.slot);
    return itemAt(view, parent)?.container?.find((c) => c.slot === indexOf(p.slot)) ?? null;
  };

  const opsForSet = (
    target: DragPayload,
    spec: ItemSpec | null,
    pending: Map<string, { slot: number; item: ItemSpec }[]>,
  ): InventoryOp[] => {
    const parent = parentOf(target.group);
    if (!parent) return [{ op: 'set', slot: target.slot, item: spec }];
    const parentItem = itemAt(view, parent);
    if (!parentItem) return [];
    const entries = pending.get(parent) ?? containerEntries(parentItem);
    const idx = indexOf(target.slot);
    const next = entries.filter((e) => e.slot !== idx);
    if (spec) next.push({ slot: idx, item: spec });
    pending.set(parent, next);
    return [];
  };

  const move = (from: DragPayload, to: DragPayload) => {
    if (!editable) return;
    const fromParent = parentOf(from.group),
      toParent = parentOf(to.group);
    if (!fromParent && !toParent) {
      send([{ op: 'move', from: from.slot, to: to.slot }]);
      return;
    }
    const a = resolve(from),
      b = resolve(to);
    if ((toParent && a?.container_kind === 'shulker') || (fromParent && b?.container_kind === 'shulker')) {
      addToast(t('inventory.noNesting', {}), 'warning');
      return;
    }
    if (toParent && toParent === from.slot) return; // dropping a container into itself
    const pending = new Map<string, { slot: number; item: ItemSpec }[]>();
    const ops: InventoryOp[] = [
      ...opsForSet(to, a ? specFromView(a) : null, pending),
      ...opsForSet(from, b ? specFromView(b) : null, pending),
    ];
    for (const [parent, entries] of pending) {
      const p = itemAt(view, parent);
      if (p) ops.unshift({ op: 'set', slot: parent, item: withContainer(p, entries) });
    }
    send(ops);
  };

  const remove = (group: string) => (slot: string) => {
    const pending = new Map<string, { slot: number; item: ItemSpec }[]>();
    const ops = opsForSet({ group, slot }, null, pending);
    for (const [parent, entries] of pending) {
      const p = itemAt(view, parent);
      if (p) ops.push({ op: 'set', slot: parent, item: withContainer(p, entries) });
    }
    send(ops);
  };

  const save = async (spec: ItemSpec) => {
    if (!builder) return;
    const pending = new Map<string, { slot: number; item: ItemSpec }[]>();
    const ops = opsForSet({ group: builder.group, slot: builder.slot }, spec, pending);
    for (const [parent, entries] of pending) {
      const p = itemAt(view, parent);
      if (p) ops.push({ op: 'set', slot: parent, item: withContainer(p, entries) });
    }
    await m.inventory(ops);
  };

  const firstEmpty = () => {
    const used = new Set(view.inventory.map((i) => i.slot));
    for (let i = 0; i < 36; i++) if (!used.has(i)) return `inv:${i}`;
    return null;
  };

  const duplicate = (group: string) => (_slot: string, item: ItemView) => {
    const free = firstEmpty();
    if (!free) {
      addToast(t('inventory.full', {}), 'warning');
      return;
    }
    void group;
    send([{ op: 'set', slot: free, item: specFromView(item) }]);
  };

  const openContainer = (slot: string) => {
    setOpen((o) => (o.includes(slot) ? o : [...o, slot]));
    setTab(slot);
  };

  const handlers = (group: string) => ({
    onMove: move,
    onEdit: (slot: string, item: ItemView | null) => setBuilder({ group, slot, item }),
    onDelete: remove(group),
    onDuplicate: duplicate(group),
    onOpen: group === 'player' ? openContainer : undefined,
  });

  const containerTitle = (slot: string) => {
    const item = itemAt(view, slot);
    if (!item) return slot;
    return item.name
      ? flatten(item.name, lang)
          .map((s) => s.text)
          .join('')
      : itemName(lang, item.id);
  };

  const openContainers = useMemo(
    () => open.map((slot) => ({ slot, item: itemAt(view, slot) })).filter((c) => c.item?.container),
    [open, view],
  );

  return (
    <Stack>
      {editable && (
        <Group justify='flex-start' gap='xs'>
          <Button
            variant='light'
            leftSection={<FontAwesomeIcon icon={faGift} />}
            onClick={() => {
              const free = firstEmpty();
              if (free) setBuilder({ group: 'player', slot: free, item: null });
              else addToast(t('inventory.full', {}), 'warning');
            }}
          >
            {t('inventory.give', {})}
          </Button>
          <Menu position='bottom-start'>
            <Menu.Target>
              <Button
                variant='default'
                color='red'
                leftSection={<FontAwesomeIcon icon={faBroom} />}
                rightSection={<FontAwesomeIcon icon={faChevronDown} />}
              >
                {t('inventory.clear', {})}
              </Button>
            </Menu.Target>
            <Menu.Dropdown>
              {(['inventory', 'armor', 'ender', 'all'] as const).map((target) => (
                <Menu.Item
                  key={target}
                  color={target === 'all' ? 'red' : undefined}
                  onClick={() => setClear({ op: 'clear', target })}
                >
                  {t(`inventory.clearTargets.${target}`, {})}
                </Menu.Item>
              ))}
            </Menu.Dropdown>
          </Menu>
        </Group>
      )}

      <Tabs value={tab} onChange={(v) => setTab(v ?? 'player')}>
        <Tabs.List>
          <Tabs.Tab value='player'>{t('inventory.player', {})}</Tabs.Tab>
          <Tabs.Tab value='ender'>{t('inventory.enderChest', {})}</Tabs.Tab>
          {openContainers.map(({ slot, item }) => (
            <Tabs.Tab
              key={slot}
              value={slot}
              leftSection={item ? <ItemIcon item={item} size={16} /> : <FontAwesomeIcon icon={faBoxOpen} />}
              rightSection={
                <span
                  role='button'
                  tabIndex={0}
                  className='mcm-tab-close'
                  aria-label={t('inventory.closeContainer', {})}
                  onClick={(e) => {
                    e.stopPropagation();
                    setOpen((o) => o.filter((s) => s !== slot));
                  }}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') setOpen((o) => o.filter((s) => s !== slot));
                  }}
                >
                  <FontAwesomeIcon icon={faXmark} size='xs' />
                </span>
              }
            >
              {containerTitle(slot)}
            </Tabs.Tab>
          ))}
        </Tabs.List>

        <Tabs.Panel value='player' pt='md'>
          <Card withBorder className='mcm-inventory-card'>
            <PlayerInventory
              inventory={view.inventory}
              equipment={view.equipment}
              selected={view.selected_slot}
              editable={editable}
              center={
                <PlayerModel
                  uuid={view.uuid}
                  name={detail.summary.name}
                  texture={detail.summary.skin}
                  size={150}
                  equipment={view.equipment}
                  mainHand={view.inventory.find((i) => i.slot === view.selected_slot) ?? null}
                />
              }
              {...handlers('player')}
            />
          </Card>
          <Text size='xs' c='dimmed' mt='xs'>
            {editable ? t('inventory.help', {}) : t('inventory.readOnly', {})}
          </Text>
        </Tabs.Panel>

        <Tabs.Panel value='ender' pt='md'>
          <Card withBorder className='mcm-inventory-card'>
            <ContainerGrid
              group='player'
              prefix='ender:'
              items={view.ender_chest}
              editable={editable}
              {...handlers('player')}
              onOpen={openContainer}
            />
          </Card>
        </Tabs.Panel>

        {openContainers.map(({ slot, item }) => (
          <Tabs.Panel key={slot} value={slot} pt='md'>
            <Card withBorder className='mcm-inventory-card'>
              <ContainerGrid
                group={containerGroup(slot)}
                prefix='c:'
                rows={
                  item!.container_kind === 'bundle' ? Math.max(1, Math.ceil((item!.container?.length ?? 0) / 9) + 1) : 3
                }
                items={item!.container ?? []}
                editable={editable}
                {...handlers(containerGroup(slot))}
              />
            </Card>
            <Text size='xs' c='dimmed' mt='xs'>
              {t('inventory.containerHelp', {})}
            </Text>
          </Tabs.Panel>
        ))}
      </Tabs>

      <ItemBuilder opened={!!builder} initial={builder?.item ?? null} onClose={() => setBuilder(null)} onSave={save} />
      <ConfirmationModal
        opened={!!clear}
        onClose={() => setClear(null)}
        title={t('inventory.clearConfirmTitle', {})}
        confirm={t('inventory.clear', {})}
        onConfirmed={async () => {
          if (clear) await send([clear]);
          setClear(null);
        }}
      >
        {clear ? t(`inventory.clearTargets.${clear.target}`, {}) : ''}
      </ConfirmationModal>
    </Stack>
  );
}
