import { faBoxOpen, faBroom, faChevronDown, faCircleInfo, faGift, faXmark } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text } from '@mantine/core';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useMemo, useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import Button from '@/elements/buttons/Button.tsx';
import Card from '@/elements/data-display/Card.tsx';
import Tabs from '@/elements/layout/Tabs.tsx';
import ConfirmationModal from '@/elements/modals/ConfirmationModal.tsx';
import Menu from '@/elements/overlays/Menu.tsx';
import Tooltip from '@/elements/overlays/Tooltip.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import { ContainerGrid, PlayerInventory } from '../../components/InventoryGrid.tsx';
import ItemBuilder, { specFromView } from '../../components/ItemBuilder.tsx';
import ItemIcon from '../../components/ItemIcon.tsx';
import ItemSlot, { type DragPayload } from '../../components/ItemSlot.tsx';
import { PlayerModel } from '../../components/Skin.tsx';
import { api, qk } from '../../lib/api.ts';
import { itemName, useGameLang } from '../../lib/gameData.ts';
import { type HolderBase, ItemHolderContext } from '../../lib/holder.ts';
import { useCan, usePlayerMutations, useServerUuid } from '../../lib/hooks.ts';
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

const TEMPLATES = 'templates';
const containerGroup = (parent: string) => `container:${parent}`;
const parentOf = (group: string) => (group.startsWith('container:') ? group.slice('container:'.length) : null);
const indexOf = (slot: string) => Number(slot.split(':')[1]);
const SHULKER_SLOTS = 27;

function withContainer(parent: ItemView, entries: { slot: number; item: ItemSpec }[]): ItemSpec {
  return { ...specFromView(parent), container: entries.sort((a, b) => a.slot - b.slot) };
}

function containerEntries(parent: ItemView) {
  return (parent.container ?? []).map((c) => ({ slot: c.slot ?? 0, item: specFromView(c) }));
}

/** An item exactly as it is (its SNBT), for copies from the clipboard and the templates. */
const rawSpec = (item: ItemView): ItemSpec => ({ id: item.id, count: item.count, raw: item.raw });

/** A container tab: the slot it was opened from and what was there, so a replaced item closes it. */
interface OpenContainer {
  slot: string;
  id: string;
}

export default function InventoryTab({ detail }: { detail: PlayerDetail }) {
  const { t } = useExtTranslations();
  const lang = useGameLang();
  const can = useCan();
  const server = useServerUuid();
  const client = useQueryClient();
  const { addToast } = useToast();
  const view = detail.data!;
  const m = usePlayerMutations(view.uuid, detail.summary.name);
  const editable = can.inventory && detail.editable;
  const [tab, setTab] = useState<string>('player');
  // the player holds these items: compasses point from them, clocks show their world's time
  const { data: world } = useQuery({
    queryKey: qk(server, 'world'),
    queryFn: () => api.world(server),
    retry: false,
    staleTime: 30_000,
  });
  const holder = useMemo<HolderBase>(
    () => ({
      dimension: view.dimension,
      pos: view.pos,
      yaw: view.rotation[0],
      selectedSlot: view.selected_slot,
      dayTime: world?.time ?? null,
      day: world?.day ?? null,
      spawn: world?.spawn ? [world.spawn.x, world.spawn.y, world.spawn.z] : null,
      lastDeath: view.last_death
        ? [view.last_death.dimension, [view.last_death.x, view.last_death.y, view.last_death.z]]
        : null,
    }),
    [view.dimension, view.pos, view.rotation, view.selected_slot, view.last_death, world?.time, world?.spawn],
  );
  // other storages: nothing in hand
  const holderStored = useMemo(() => ({ ...holder, selectedSlot: null }), [holder]);
  const [open, setOpen] = useState<OpenContainer[]>([]);
  const [builder, setBuilder] = useState<{ group: string; slot: string; item: ItemView | null } | null>(null);
  const [confirm, setConfirm] = useState<{ label: string; run: () => Promise<unknown> } | null>(null);

  const { data: templateData } = useQuery({
    queryKey: qk(server, 'item-templates'),
    queryFn: () => api.itemTemplates(server),
    staleTime: 60_000,
  });
  const templates = templateData?.templates ?? [];
  const templateSlots = templateData?.slots ?? 6;
  const templateAt = (slot: string) => templates.find((x) => x.slot === indexOf(slot))?.item ?? null;
  const setTemplate = async (idx: number, raw: string | null, toast = false) => {
    try {
      await api.setItemTemplate(server, idx, raw);
      await client.invalidateQueries({ queryKey: qk(server, 'item-templates') });
      if (toast) addToast(t('inventory.templateSaved', {}), 'success');
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
    }
  };

  // a container tab closes when its item is gone, moved, placed or replaced by another item
  useEffect(() => {
    setOpen((o) => {
      const next = o.filter((c) => {
        const item = itemAt(view, c.slot);
        return !!item && item.container_kind !== null && item.id === c.id;
      });
      return next.length === o.length ? o : next;
    });
  }, [view]);
  useEffect(() => {
    if (tab !== 'player' && tab !== 'ender' && !open.some((c) => c.slot === tab)) setTab('player');
  }, [open, tab]);
  /** Our own changes to these top-level slots close their container tabs at once. */
  const closeSlots = (slots: (string | null)[]) =>
    setOpen((o) => o.filter((c) => !slots.some((s) => s === c.slot || (s && s.endsWith(':') && c.slot.startsWith(s)))));

  const send = (ops: InventoryOp[]) => m.inventory(ops).catch(() => undefined);

  const resolve = (p: DragPayload): ItemView | null => {
    if (p.group === TEMPLATES) return templateAt(p.slot);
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

  /** One slot set to `spec` (into a container: the container item rewritten). */
  const setSlot = (target: DragPayload, spec: ItemSpec | null) => {
    const pending = new Map<string, { slot: number; item: ItemSpec }[]>();
    const ops = opsForSet(target, spec, pending);
    for (const [parent, entries] of pending) {
      const p = itemAt(view, parent);
      if (p) ops.push({ op: 'set', slot: parent, item: withContainer(p, entries) });
    }
    if (!parentOf(target.group)) closeSlots([target.slot]);
    return m.inventory(ops);
  };

  const nests = (target: DragPayload, item: ItemView | null) => {
    if (parentOf(target.group) && item?.container_kind === 'shulker') {
      addToast(t('inventory.noNesting', {}), 'warning');
      return true;
    }
    return false;
  };

  const move = (from: DragPayload, to: DragPayload) => {
    // into the templates: a copy (the player keeps the item); between templates: swapped
    if (to.group === TEMPLATES) {
      const a = resolve(from);
      if (from.group === TEMPLATES) {
        const b = templateAt(to.slot);
        void setTemplate(indexOf(to.slot), a?.raw ?? null);
        void setTemplate(indexOf(from.slot), b?.raw ?? null);
      } else if (a?.raw) {
        void setTemplate(indexOf(to.slot), a.raw, true);
      }
      return;
    }
    if (!editable) return;
    // out of the templates: a copy (the template stays)
    if (from.group === TEMPLATES) {
      const item = templateAt(from.slot);
      if (!item || nests(to, item)) return;
      setSlot(to, rawSpec(item)).catch(() => undefined);
      return;
    }
    const fromParent = parentOf(from.group),
      toParent = parentOf(to.group);
    if (!fromParent && !toParent) {
      closeSlots([from.slot, to.slot]);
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
    closeSlots([fromParent ? null : from.slot, toParent ? null : to.slot]);
    send(ops);
  };

  const remove = (group: string) => (slot: string) => {
    setSlot({ group, slot }, null).catch(() => undefined);
  };

  const paste = (group: string) => async (slot: string, raw: string) => {
    try {
      const item = await api.parseItem(server, raw);
      if (group === TEMPLATES) {
        await setTemplate(indexOf(slot), raw);
        return;
      }
      if (nests({ group, slot }, item)) return;
      await setSlot({ group, slot }, { id: item.id, count: item.count, raw });
    } catch (e) {
      addToast(httpErrorToHuman(e) || t('inventory.pasteInvalid', {}), 'error');
    }
  };

  const save = async (spec: ItemSpec) => {
    if (!builder) return;
    await setSlot({ group: builder.group, slot: builder.slot }, spec);
  };

  const firstEmpty = (prefix: 'inv' | 'ender') => {
    const list = prefix === 'inv' ? view.inventory : view.ender_chest;
    const used = new Set(list.map((i) => i.slot));
    for (let i = 0; i < (prefix === 'inv' ? 36 : 27); i++) if (!used.has(i)) return `${prefix}:${i}`;
    return null;
  };

  const duplicate = () => (_slot: string, item: ItemView) => {
    const free = firstEmpty('inv');
    if (!free) {
      addToast(t('inventory.full', {}), 'warning');
      return;
    }
    send([{ op: 'set', slot: free, item: specFromView(item) }]);
  };

  const openContainer = (slot: string) => {
    const item = itemAt(view, slot);
    if (!item) return;
    setOpen((o) => (o.some((c) => c.slot === slot) ? o : [...o, { slot, id: item.id }]));
    setTab(slot);
  };

  const handlers = (group: string) => ({
    onMove: move,
    onEdit: (slot: string, item: ItemView | null) => setBuilder({ group, slot, item }),
    onDelete: remove(group),
    onDuplicate: duplicate(),
    onOpen: group === 'player' ? openContainer : undefined,
    onPaste: paste(group),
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
    () =>
      open
        .map((c) => ({ slot: c.slot, item: itemAt(view, c.slot) }))
        .filter((c): c is { slot: string; item: ItemView } => !!c.item && c.item.container_kind !== null),
    [open, view],
  );
  const current = openContainers.find((c) => c.slot === tab) ?? null;

  // Give and Clear work on the open tab: inventory, ender chest or the open container
  const give = () => {
    if (current) {
      const items = current.item.container ?? [];
      const used = new Set(items.map((i) => i.slot ?? 0));
      const limit = current.item.container_kind === 'bundle' ? used.size + 1 : SHULKER_SLOTS;
      let free: number | null = null;
      for (let i = 0; i < limit; i++)
        if (!used.has(i)) {
          free = i;
          break;
        }
      if (free === null) addToast(t('inventory.full', {}), 'warning');
      else setBuilder({ group: containerGroup(current.slot), slot: `c:${free}`, item: null });
      return;
    }
    const free = firstEmpty(tab === 'ender' ? 'ender' : 'inv');
    if (free) setBuilder({ group: 'player', slot: free, item: null });
    else addToast(t('inventory.full', {}), 'warning');
  };
  const clearOp = (target: Extract<InventoryOp, { op: 'clear' }>['target']) => ({
    label: t(`inventory.clearTargets.${target}`, {}),
    run: () => {
      closeSlots(
        target === 'inventory'
          ? ['inv:']
          : target === 'armor'
            ? ['armor:', 'offhand']
            : target === 'ender'
              ? ['ender:']
              : ['inv:', 'armor:', 'offhand', 'ender:'],
      );
      return send([{ op: 'clear', target }]);
    },
  });

  const templateColumn = (
    <div className='mcm-inv-templates'>
      <Text size='xs' fw={600} c='dimmed' className='mcm-inv-templates-title'>
        {t('inventory.templates', {})}
        <Tooltip label={t('inventory.templatesHelp', {})} multiline w={240}>
          <FontAwesomeIcon icon={faCircleInfo} className='ml-1' />
        </Tooltip>
      </Text>
      <div className='mcm-grid mcm-template-slots'>
        {Array.from({ length: templateSlots }, (_, i) => (
          <ItemSlot
            key={i}
            group={TEMPLATES}
            slot={`tpl:${i}`}
            item={templates.find((x) => x.slot === i)?.item ?? null}
            editable
            onMove={move}
            onDelete={(slot) => void setTemplate(indexOf(slot), null)}
            onPaste={paste(TEMPLATES)}
          />
        ))}
      </div>
    </div>
  );

  return (
    <div className='mcm-inv-layout'>
      <div className='mcm-inv-tools'>
        {editable && (
          <div className='mcm-inv-buttons'>
            <Button variant='light' leftSection={<FontAwesomeIcon icon={faGift} />} onClick={give}>
              {t('inventory.give', {})}
            </Button>
            {tab === 'player' ? (
              <Menu position='bottom-start'>
                <Menu.Target>
                  <Button
                    variant='default'
                    leftSection={<FontAwesomeIcon icon={faBroom} />}
                    rightSection={<FontAwesomeIcon icon={faChevronDown} />}
                  >
                    {t('inventory.clear', {})}
                  </Button>
                </Menu.Target>
                <Menu.Dropdown>
                  {(['inventory', 'armor', 'all'] as const).map((target) => (
                    <Menu.Item
                      key={target}
                      color={target === 'all' ? 'red' : undefined}
                      onClick={() => setConfirm(clearOp(target))}
                    >
                      {t(`inventory.clearTargets.${target}`, {})}
                    </Menu.Item>
                  ))}
                </Menu.Dropdown>
              </Menu>
            ) : (
              <Button
                variant='default'
                leftSection={<FontAwesomeIcon icon={faBroom} />}
                onClick={() =>
                  setConfirm(
                    current
                      ? {
                          label: t('inventory.clearContainer', {}),
                          run: () => setSlot({ group: 'player', slot: current.slot }, withContainer(current.item, [])),
                        }
                      : clearOp('ender'),
                  )
                }
              >
                {t('inventory.clear', {})}
              </Button>
            )}
          </div>
        )}
        {templateColumn}
      </div>

      <div className='mcm-inv-main'>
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
                      closeSlots([slot]);
                    }}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') closeSlots([slot]);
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
            <ItemHolderContext.Provider value={holder}>
              <Card withBorder className='mcm-inventory-card'>
                <PlayerInventory
                  inventory={view.inventory}
                  equipment={view.equipment}
                  // the off-hand came with 1.9 (data version 169)
                  offhand={view.data_version >= 169}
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
            </ItemHolderContext.Provider>
            <Text size='xs' c='dimmed' mt='xs'>
              {editable ? t('inventory.help', {}) : t('inventory.readOnly', {})}
            </Text>
          </Tabs.Panel>

          <Tabs.Panel value='ender' pt='md'>
            <ItemHolderContext.Provider value={holderStored}>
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
            </ItemHolderContext.Provider>
          </Tabs.Panel>

          {openContainers.map(({ slot, item }) => (
            <Tabs.Panel key={slot} value={slot} pt='md'>
              <ItemHolderContext.Provider value={holderStored}>
                <Card withBorder className='mcm-inventory-card'>
                  <ContainerGrid
                    group={containerGroup(slot)}
                    prefix='c:'
                    rows={
                      item.container_kind === 'bundle'
                        ? Math.max(1, Math.ceil((item.container?.length ?? 0) / 9) + 1)
                        : 3
                    }
                    items={item.container ?? []}
                    editable={editable}
                    {...handlers(containerGroup(slot))}
                  />
                </Card>
              </ItemHolderContext.Provider>
              <Text size='xs' c='dimmed' mt='xs'>
                {t('inventory.containerHelp', {})}
              </Text>
            </Tabs.Panel>
          ))}
        </Tabs>
      </div>

      <ItemBuilder opened={!!builder} initial={builder?.item ?? null} onClose={() => setBuilder(null)} onSave={save} />
      <ConfirmationModal
        opened={!!confirm}
        onClose={() => setConfirm(null)}
        title={t('inventory.clearConfirmTitle', {})}
        confirm={t('inventory.clear', {})}
        onConfirmed={async () => {
          if (confirm) await confirm.run().catch(() => undefined);
          setConfirm(null);
        }}
      >
        {confirm?.label ?? ''}
      </ConfirmationModal>
    </div>
  );
}
