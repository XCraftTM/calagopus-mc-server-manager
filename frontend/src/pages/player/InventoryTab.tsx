import {
  faBoxOpen,
  faBroom,
  faChevronDown,
  faCircleInfo,
  faGift,
  faRotateLeft,
  faXmark,
} from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text } from '@mantine/core';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useMemo, useRef, useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import Button from '@/elements/buttons/Button.tsx';
import Card from '@/elements/data-display/Card.tsx';
import Tabs from '@/elements/layout/Tabs.tsx';
import ConfirmationModal from '@/elements/modals/ConfirmationModal.tsx';
import Menu from '@/elements/overlays/Menu.tsx';
import Tooltip from '@/elements/overlays/Tooltip.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import { ContainerGrid, PlayerInventory } from '../../components/InventoryGrid.tsx';
import InventorySnapshots from '../../components/InventorySnapshots.tsx';
import ItemBuilder from '../../components/ItemBuilder.tsx';
import ItemIcon from '../../components/ItemIcon.tsx';
import ItemSlot, { type DragPayload } from '../../components/ItemSlot.tsx';
import { PlayerModel } from '../../components/Skin.tsx';
import { api, httpStatus, qk } from '../../lib/api.ts';
import { closeTabWithFocus } from '../../lib/browser.ts';
import { itemName, useGameLang } from '../../lib/gameData.ts';
import { type HolderBase, ItemHolderContext } from '../../lib/holder.ts';
import { useCan, useServerUuid } from '../../lib/hooks.ts';
import {
  type Built,
  buildClearContainer,
  buildGive,
  buildMove,
  buildSet,
  containerGroup,
  createQueue,
  firstEmpty,
  firstEmptyIn,
  indexOf,
  itemAt,
  nests,
  parentOf,
  rawSpec,
  resolveItem,
  type SlotRef,
  seenFp,
  specFromView,
  TEMPLATES,
} from '../../lib/inventoryOps.ts';
import { pickSlot } from '../../lib/slotMove.ts';
import { plainText } from '../../lib/text.ts';
import type { InventoryOp, ItemSpec, ItemView, PlayerDetail, PlayerView } from '../../lib/types.ts';
import { useExtTranslations } from '../../translations.ts';

/** A container tab: the slot it was opened from and what was there, so a replaced item closes it. */
interface OpenContainer {
  slot: string;
  id: string;
}

/** The slot's content when the user acted on it; a change that finds something else there is not sent. */
interface Seen {
  ref: SlotRef;
  fp: string;
}

/** The open item builder: the slot it edits, or (`give`) the storage whose first free slot gets the item. */
interface BuilderState {
  group: string;
  slot: string;
  item: ItemView | null;
  /** what was in the slot when the builder opened */
  seen: string;
  give?: 'inv' | 'ender' | { parent: string };
}

type Outcome = 'done' | 'conflict' | 'refused' | 'failed';

export default function InventoryTab({ detail }: { detail: PlayerDetail }) {
  const { t } = useExtTranslations();
  const lang = useGameLang();
  const can = useCan();
  const server = useServerUuid();
  const client = useQueryClient();
  const { addToast } = useToast();
  const view = detail.data!;
  const uuid = view.uuid;
  const playerName = detail.summary.name;
  const editable = can.inventory && detail.editable;
  // templates are the panel user's own, but keeping one needs the inventory permission
  const canTemplates = can.inventory;
  const [tab, setTab] = useState<string>('player');
  // the player holds these items: compasses point from them, clocks show their world's time
  const { data: world } = useQuery({
    queryKey: qk(server, 'world'),
    queryFn: () => api.world(server),
    retry: false,
    staleTime: 30_000,
    // the world's clock and spawn belong to the settings permission; without it items show without them
    enabled: can.settings,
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
  const [builder, setBuilder] = useState<BuilderState | null>(null);
  const [confirm, setConfirm] = useState<{ label: string; run: () => Promise<unknown> } | null>(null);

  const { data: templateData } = useQuery({
    queryKey: qk(server, 'item-templates'),
    queryFn: () => api.itemTemplates(server),
    staleTime: 60_000,
  });
  const templates = templateData?.templates ?? [];
  const templateSlots = templateData?.slots ?? 6;
  const templateAt = (slot: string) => templates.find((x) => x.slot === indexOf(slot))?.item ?? null;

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
  /** The top-level slots among `refs` (slots inside a container leave its tab open). */
  const topLevel = (...refs: SlotRef[]) => refs.map((r) => (parentOf(r.group) ? null : r.slot));

  // ------------------------------------------------------------------ changes, one after another
  //
  // Every change is built from the newest view right before it is sent, carries what that view holds
  // in the slots it touches (`expect`), and the next one waits until the view after it has arrived.
  // So two quick drops into one shulker box can't write the box without the first item, and a slot
  // the player changed in the meantime is never overwritten: the server answers 409 instead.
  const queue = useMemo(() => createQueue(), []);
  const [waiting, setWaiting] = useState(0);
  useEffect(() => queue.subscribe(setWaiting), [queue]);
  // a slot picked up for a move belongs to this player's tab
  useEffect(() => () => pickSlot(null), []);
  const playerKey = qk(server, 'player', uuid);
  const shown = useRef(view);
  shown.current = view;
  const latest = (): PlayerView => client.getQueryData<PlayerDetail>(playerKey)?.data ?? shown.current;
  const refetch = async () => {
    await client.refetchQueries({ queryKey: playerKey, exact: true });
    void client.invalidateQueries({ queryKey: qk(server, 'players') });
  };
  /** What the user sees in these slots right now. */
  const see = (...refs: SlotRef[]): Seen[] => refs.map((ref) => ({ ref, fp: seenFp(resolveItem(shown.current, ref)) }));
  const appliedToast = (channel: string) =>
    t(channel === 'plugin' ? 'toast.appliedLive' : channel === 'file' ? 'toast.appliedFile' : 'toast.appliedConsole', {});
  const refusedToast = (reason: 'nesting' | 'self' | 'full') =>
    addToast(
      t(reason === 'nesting' ? 'inventory.noNesting' : reason === 'self' ? 'inventory.intoItself' : 'inventory.full', {}),
      'warning',
    );

  const mutate = (
    seen: Seen[],
    build: (view: PlayerView) => Built,
    options: { closes?: (string | null)[]; conflict?: string; onDone?: (channel: string) => void } = {},
  ) =>
    queue.run(async (): Promise<Outcome> => {
      const conflict = () => addToast(options.conflict ?? t('inventory.changed', {}), 'warning');
      const now = latest();
      // the user acted on what they saw: when those slots hold something else by now, nothing is sent
      if (seen.some((s) => seenFp(resolveItem(now, s.ref)) !== s.fp)) {
        conflict();
        await refetch();
        return 'conflict';
      }
      const change = build(now);
      if (!change.ok) {
        if (change.reason === 'gone') {
          conflict();
          await refetch();
          return 'conflict';
        }
        refusedToast(change.reason);
        return 'refused';
      }
      if (change.ops.length === 0) return 'refused';
      try {
        const r = await api.inventory(server, uuid, playerName, change.ops, change.expect);
        if (options.closes) closeSlots(options.closes);
        if (options.onDone) options.onDone(r.channel);
        else addToast(appliedToast(r.channel), 'success');
        return 'done';
      } catch (e) {
        // 409: a slot no longer holds what this change was built from; the server changed nothing
        if (httpStatus(e) === 409) {
          conflict();
          return 'conflict';
        }
        addToast(httpErrorToHuman(e), 'error');
        return 'failed';
      } finally {
        // the view the next change is built from
        await refetch();
      }
    });

  /** Template slots written in order (a swap is two requests), in the same queue as everything else. */
  const setTemplates = (changes: [number, string | null][], toast = false) =>
    queue.run(async () => {
      try {
        for (const [idx, raw] of changes) await api.setItemTemplate(server, idx, raw);
        if (toast) addToast(t('inventory.templateSaved', {}), 'success');
        return true;
      } catch (e) {
        addToast(httpErrorToHuman(e), 'error');
        return false;
      } finally {
        await client.invalidateQueries({ queryKey: qk(server, 'item-templates') });
      }
    });

  const nameOf = (item: ItemView) =>
    (item.name ? plainText(item.name, lang).trim() : '') || itemName(lang, item.id);
  /** "Removed X" with the way back: the item returns to its slot if that is still empty. */
  const undoToast = (item: ItemView, restore: () => unknown) =>
    addToast(t('inventory.removed', { name: nameOf(item) }), 'success', [
      { name: t('inventory.undo', {}), icon: faRotateLeft, onClick: () => void restore() },
    ]);

  const move = (from: DragPayload, to: DragPayload) => {
    // into the templates: a copy (the player keeps the item); between templates: swapped
    if (to.group === TEMPLATES) {
      if (!canTemplates) return;
      if (from.group === TEMPLATES) {
        const a = templateAt(from.slot);
        const b = templateAt(to.slot);
        void setTemplates([
          [indexOf(to.slot), a?.raw ?? null],
          [indexOf(from.slot), b?.raw ?? null],
        ]);
      } else {
        const a = resolveItem(shown.current, from);
        if (a?.raw) void setTemplates([[indexOf(to.slot), a.raw]], true);
      }
      return;
    }
    if (!editable) return;
    // out of the templates: a copy (the template stays)
    if (from.group === TEMPLATES) {
      const item = templateAt(from.slot);
      if (!item) return;
      if (nests(to, item)) return refusedToast('nesting');
      void mutate(see(to), (v) => buildSet(v, to, rawSpec(item)), { closes: topLevel(to) });
      return;
    }
    // what can never work is said at once, not after waiting for its turn
    const check = buildMove(shown.current, from, to);
    if (!check.ok && check.reason !== 'gone') return refusedToast(check.reason);
    void mutate(see(from, to), (v) => buildMove(v, from, to), { closes: topLevel(from, to) });
  };

  const remove = (group: string) => (slot: string) => {
    const ref = { group, slot };
    const item = resolveItem(shown.current, ref);
    if (!item) return;
    void mutate(see(ref), (v) => buildSet(v, ref, null), {
      closes: topLevel(ref),
      // Delete and Backspace remove at once: one click brings the item back
      onDone: () =>
        undoToast(item, () => mutate([{ ref, fp: '' }], (v) => buildSet(v, ref, item.raw ? rawSpec(item) : specFromView(item)))),
    });
  };

  const removeTemplate = (slot: string) => {
    const item = templateAt(slot);
    if (!item) return;
    void setTemplates([[indexOf(slot), null]]).then((ok) => {
      if (ok && item.raw) undoToast(item, () => setTemplates([[indexOf(slot), item.raw]]));
    });
  };

  const paste = (group: string) => async (slot: string, raw: string) => {
    const ref = { group, slot };
    // what was there when Paste was chosen (parsing the item takes a moment)
    const seen = group === TEMPLATES ? [] : see(ref);
    try {
      const item = await api.parseItem(server, raw);
      if (group === TEMPLATES) {
        if (canTemplates) await setTemplates([[indexOf(slot), raw]]);
        return;
      }
      if (nests(ref, item)) return refusedToast('nesting');
      await mutate(seen, (v) => buildSet(v, ref, { id: item.id, count: item.count, raw }), { closes: topLevel(ref) });
    } catch (e) {
      addToast(httpErrorToHuman(e) || t('inventory.pasteInvalid', {}), 'error');
    }
  };

  /** Saves the builder's item; false keeps the builder open. */
  const save = async (spec: ItemSpec) => {
    if (!builder) return false;
    const { give } = builder;
    if (give) return (await mutate([], (v) => buildGive(v, give, spec))) === 'done';
    const ref = { group: builder.group, slot: builder.slot };
    const outcome = await mutate([{ ref, fp: builder.seen }], (v) => buildSet(v, ref, spec), {
      closes: topLevel(ref),
      conflict: t('inventory.changedBuilder', {}),
    });
    // the user has been told: saving again replaces what the slot holds now
    if (outcome === 'conflict') setBuilder((b) => b && { ...b, seen: seenFp(resolveItem(latest(), ref)) });
    return outcome === 'done';
  };

  const duplicate = (group: string) => (slot: string, item: ItemView) => {
    // the free slot is picked when it is this change's turn (two quick duplicates get two slots)
    void mutate(see({ group, slot }), (v) => buildGive(v, 'inv', item.raw ? rawSpec(item) : specFromView(item)));
  };

  const openContainer = (slot: string) => {
    const item = itemAt(view, slot);
    if (!item) return;
    setOpen((o) => (o.some((c) => c.slot === slot) ? o : [...o, { slot, id: item.id }]));
    setTab(slot);
  };

  const handlers = (group: string) => ({
    onMove: move,
    onEdit: (slot: string, item: ItemView | null) => setBuilder({ group, slot, item, seen: seenFp(item) }),
    onDelete: remove(group),
    onDuplicate: duplicate(group),
    onOpen: group === 'player' ? openContainer : undefined,
    onPaste: paste(group),
  });

  const containerTitle = (slot: string) => {
    const item = itemAt(view, slot);
    return item ? nameOf(item) : slot;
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
    const where = current ? { parent: current.slot } : tab === 'ender' ? ('ender' as const) : ('inv' as const);
    // full already: say so before the builder opens (the slot itself is picked when the item is saved)
    const full =
      typeof where === 'string' ? firstEmpty(view, where) === null : firstEmptyIn(current!.item) === null;
    if (full) {
      refusedToast('full');
      return;
    }
    setBuilder({ group: current ? containerGroup(current.slot) : 'player', slot: '', item: null, seen: '', give: where });
  };
  const clearOp = (target: Extract<InventoryOp, { op: 'clear' }>['target']) => ({
    label: t(`inventory.clearTargets.${target}`, {}),
    run: () =>
      mutate([], () => ({ ok: true, ops: [{ op: 'clear', target }] }), {
        closes:
          target === 'inventory'
            ? ['inv:']
            : target === 'armor'
              ? ['armor:', 'offhand']
              : target === 'ender'
                ? ['ender:']
                : ['inv:', 'armor:', 'offhand', 'ender:'],
      }),
  });
  const clearContainer = (slot: string) => ({
    label: t('inventory.clearContainer', {}),
    run: () =>
      mutate(see({ group: 'player', slot }), (v) => buildClearContainer(v, slot), { closes: [slot] }),
  });

  const templateColumn = (
    <div className='mcm-inv-templates'>
      <Text size='xs' fw={600} c='dimmed' className='mcm-inv-templates-title'>
        {t('inventory.templates', {})}
        <Tooltip
          label={canTemplates ? t('inventory.templatesHelp', {}) : t('inventory.templatesReadOnly', {})}
          multiline
          w={240}
        >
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
            editable={canTemplates}
            onMove={move}
            onDelete={removeTemplate}
            onPaste={paste(TEMPLATES)}
          />
        ))}
      </div>
    </div>
  );

  return (
    <div className='mcm-inv-layout' aria-busy={waiting > 0}>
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
                onClick={() => setConfirm(current ? clearContainer(current.slot) : clearOp('ender'))}
              >
                {t('inventory.clear', {})}
              </Button>
            )}
          </div>
        )}
        {can.inventory && (
          <InventorySnapshots
            uuid={view.uuid}
            name={detail.summary.name}
            editable={editable}
            offhand={view.data_version >= 169}
          />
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
                // closes with Delete (or a middle click) like a browser tab; the × is only for the mouse,
                // since a button inside the tab would be a control inside a control
                aria-keyshortcuts='Delete'
                onKeyDown={(e) => {
                  if (e.key !== 'Delete') return;
                  e.preventDefault();
                  closeTabWithFocus(e.currentTarget, () => closeSlots([slot]));
                }}
                onAuxClick={(e) => {
                  if (e.button === 1) closeSlots([slot]);
                }}
                leftSection={item ? <ItemIcon item={item} size={16} /> : <FontAwesomeIcon icon={faBoxOpen} />}
                rightSection={
                  <Tooltip label={t('inventory.closeContainer', {})}>
                    <span
                      aria-hidden='true'
                      className='mcm-tab-close'
                      onClick={(e) => {
                        e.stopPropagation();
                        closeSlots([slot]);
                      }}
                    >
                      <FontAwesomeIcon icon={faXmark} size='xs' />
                    </span>
                  </Tooltip>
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
          if (confirm) await confirm.run();
          setConfirm(null);
        }}
      >
        {confirm?.label ?? ''}
      </ConfirmationModal>
    </div>
  );
}
