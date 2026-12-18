import type { InventoryOp, ItemSpec, ItemView, PlayerView } from './types.ts';

/**
 * Inventory changes as the API takes them, built from a player view. Pure (no React, no requests),
 * so the Inventory tab can build every change from the newest view right before it is sent.
 */

/** A slot on screen: its storage group (`player`, `container:<parent slot>`, `templates`) and slot. */
export interface SlotRef {
  group: string;
  slot: string;
}

export const TEMPLATES = 'templates';
export const containerGroup = (parent: string) => `container:${parent}`;
/** The top-level slot of the container a group shows, or null for the player's own storages. */
export const parentOf = (group: string) => (group.startsWith('container:') ? group.slice('container:'.length) : null);
export const indexOf = (slot: string) => Number(slot.split(':')[1]);

/** Item currently in a player storage slot (`inv:N`, `ender:N`, `armor:head`, `offhand`). */
export function itemAt(view: PlayerView, slot: string): ItemView | null {
  const [kind, idx] = slot.split(':');
  if (kind === 'inv') return view.inventory.find((i) => i.slot === Number(idx)) ?? null;
  if (kind === 'ender') return view.ender_chest.find((i) => i.slot === Number(idx)) ?? null;
  if (kind === 'armor') return view.equipment[idx as 'head' | 'chest' | 'legs' | 'feet'] ?? null;
  if (kind === 'offhand') return view.equipment.offhand;
  return null;
}

/** The item a slot on screen shows: in a player storage, or inside an open container. */
export function resolveItem(view: PlayerView, ref: SlotRef): ItemView | null {
  const parent = parentOf(ref.group);
  if (!parent) return itemAt(view, ref.slot);
  return itemAt(view, parent)?.container?.find((c) => c.slot === indexOf(ref.slot)) ?? null;
}

export function specFromView(v: ItemView): ItemSpec {
  return {
    id: v.id,
    count: v.count,
    name: v.name,
    lore: v.lore,
    enchantments: v.enchantments,
    stored_enchantments: v.stored_enchantments,
    damage: v.damage,
    unbreakable: v.unbreakable,
    glint: v.glint,
    dyed_color: v.dyed_color,
    potion: v.potion,
    trim: v.trim,
    hidden_components: v.hidden_components,
    extra: v.extra,
    container: v.container?.map((c) => ({ slot: c.slot ?? 0, item: c.raw ? rawSpec(c) : specFromView(c) })) ?? null,
  };
}

/** An item exactly as it is (its SNBT), for copies from the clipboard and the templates. */
export const rawSpec = (item: ItemView): ItemSpec => ({ id: item.id, count: item.count, raw: item.raw });

type Entries = { slot: number; item: ItemSpec }[];

export function withContainer(parent: ItemView, entries: Entries): ItemSpec {
  const sorted = [...entries].sort((a, b) => a.slot - b.slot);
  // send the parent's exact raw SNBT alongside the updated container entries so the backend keeps
  // every unmanaged component/tag on the container item untouched
  if (parent.raw) return { id: parent.id, count: parent.count, raw: parent.raw, container: sorted };
  return { ...specFromView(parent), container: sorted };
}

export function containerEntries(parent: ItemView): Entries {
  return (parent.container ?? []).map((c) => ({ slot: c.slot ?? 0, item: c.raw ? rawSpec(c) : specFromView(c) }));
}

/**
 * What identifies the content of a slot when two views are compared: the server's fingerprint of the
 * complete item, the item's SNBT from servers without one, and '' for an empty slot.
 */
export function seenFp(item: ItemView | null | undefined): string {
  if (!item) return '';
  if (typeof item.fp === 'string') return item.fp;
  return item.raw || `${item.id}*${item.count}`;
}

/**
 * The precondition sent with a change: for every top-level slot the ops touch, the fingerprint of
 * what the view holds there ('' = empty). The server changes nothing and answers 409 when a slot
 * differs. An edit inside a shulker box or bundle touches the slot of that container. Undefined when
 * the server sent no fingerprints (an older backend): the change then goes out as before.
 */
export function expectFor(view: PlayerView, ops: InventoryOp[]): Record<string, string> | undefined {
  const slots = new Set<string>();
  for (const op of ops) {
    if (op.op === 'set') slots.add(op.slot);
    else if (op.op === 'move') {
      slots.add(op.from);
      slots.add(op.to);
    }
  }
  if (slots.size === 0) return undefined;
  const expect: Record<string, string> = {};
  for (const slot of slots) {
    const item = itemAt(view, slot);
    if (item && typeof item.fp !== 'string') return undefined;
    expect[slot] = item?.fp ?? '';
  }
  return expect;
}

export type Built =
  | { ok: true; ops: InventoryOp[]; expect?: Record<string, string> }
  /**
   * `gone`: the container is no longer there; `nesting`: a shulker box into a container; `self`: a
   * container into itself; `full`: no free slot
   */
  | { ok: false; reason: 'gone' | 'nesting' | 'self' | 'full' };

const built = (view: PlayerView, ops: InventoryOp[]): Built => ({ ok: true, ops, expect: expectFor(view, ops) });

/** Shulker boxes don't go into containers (the game refuses them too). */
export const nests = (target: SlotRef, item: ItemView | null) =>
  !!parentOf(target.group) && item?.container_kind === 'shulker';

/** Stages `spec` for a slot: a direct `set`, or the changed entry list of its container in `pending`. */
function stage(
  view: PlayerView,
  target: SlotRef,
  spec: ItemSpec | null,
  pending: Map<string, Entries>,
  ops: InventoryOp[],
): boolean {
  const parent = parentOf(target.group);
  if (!parent) {
    ops.push({ op: 'set', slot: target.slot, item: spec });
    return true;
  }
  const parentItem = itemAt(view, parent);
  if (!parentItem || parentItem.container_kind === null) return false;
  const idx = indexOf(target.slot);
  const next = (pending.get(parent) ?? containerEntries(parentItem)).filter((e) => e.slot !== idx);
  if (spec) next.push({ slot: idx, item: spec });
  pending.set(parent, next);
  return true;
}

/** The staged containers as `set` ops on their slots, before the direct ops. */
function flush(view: PlayerView, pending: Map<string, Entries>, ops: InventoryOp[]): InventoryOp[] {
  const containers: InventoryOp[] = [];
  for (const [parent, entries] of pending) {
    const item = itemAt(view, parent);
    if (item) containers.push({ op: 'set', slot: parent, item: withContainer(item, entries) });
  }
  return [...containers, ...ops];
}

/** One slot set to `spec` (null empties it); inside a container the container item is rewritten. */
export function buildSet(view: PlayerView, target: SlotRef, spec: ItemSpec | null): Built {
  const pending = new Map<string, Entries>();
  const ops: InventoryOp[] = [];
  if (!stage(view, target, spec, pending, ops)) return { ok: false, reason: 'gone' };
  return built(view, flush(view, pending, ops));
}

/**
 * An item moved from one slot to another (what is in the target goes back to the source). Between
 * two player storage slots that is the server's own `move` (the items stay exactly as they are);
 * with a container involved, the container items are rewritten.
 */
export function buildMove(view: PlayerView, from: SlotRef, to: SlotRef): Built {
  const fromParent = parentOf(from.group);
  const toParent = parentOf(to.group);
  if (!fromParent && !toParent) return built(view, [{ op: 'move', from: from.slot, to: to.slot }]);
  const a = resolveItem(view, from);
  const b = resolveItem(view, to);
  if ((toParent && a?.container_kind === 'shulker') || (fromParent && b?.container_kind === 'shulker'))
    return { ok: false, reason: 'nesting' };
  if ((toParent && toParent === from.slot) || (fromParent && fromParent === to.slot))
    return { ok: false, reason: 'self' };
  const pending = new Map<string, Entries>();
  const ops: InventoryOp[] = [];
  const staged =
    stage(view, to, a ? (a.raw ? rawSpec(a) : specFromView(a)) : null, pending, ops) &&
    stage(view, from, b ? (b.raw ? rawSpec(b) : specFromView(b)) : null, pending, ops);
  if (!staged) return { ok: false, reason: 'gone' };
  return built(view, flush(view, pending, ops));
}

/** An open container emptied. */
export function buildClearContainer(view: PlayerView, parent: string): Built {
  const item = itemAt(view, parent);
  if (!item || item.container_kind === null) return { ok: false, reason: 'gone' };
  return built(view, [{ op: 'set', slot: parent, item: withContainer(item, []) }]);
}

/** The first free slot of the inventory (36) or the ender chest (27), or null when it is full. */
export function firstEmpty(view: PlayerView, prefix: 'inv' | 'ender'): string | null {
  const list = prefix === 'inv' ? view.inventory : view.ender_chest;
  const used = new Set(list.map((i) => i.slot));
  for (let i = 0; i < (prefix === 'inv' ? 36 : 27); i++) if (!used.has(i)) return `${prefix}:${i}`;
  return null;
}

const SHULKER_SLOTS = 27;

/** The first free index inside a container item (a bundle grows by one), or null when it is full. */
export function firstEmptyIn(parent: ItemView): number | null {
  const used = new Set((parent.container ?? []).map((i) => i.slot ?? 0));
  const limit = parent.container_kind === 'bundle' ? used.size + 1 : SHULKER_SLOTS;
  for (let i = 0; i < limit; i++) if (!used.has(i)) return i;
  return null;
}

/** A new item in the first free slot of a storage (`inv`, `ender`) or of the container in `parent`. */
export function buildGive(view: PlayerView, where: 'inv' | 'ender' | { parent: string }, spec: ItemSpec): Built {
  if (typeof where === 'string') {
    const free = firstEmpty(view, where);
    return free ? built(view, [{ op: 'set', slot: free, item: spec }]) : { ok: false, reason: 'full' };
  }
  const parent = itemAt(view, where.parent);
  if (!parent || parent.container_kind === null) return { ok: false, reason: 'gone' };
  const free = firstEmptyIn(parent);
  if (free === null) return { ok: false, reason: 'full' };
  return buildSet(view, { group: containerGroup(where.parent), slot: `c:${free}` }, spec);
}

/**
 * Runs jobs strictly one after another: each starts when the one before has finished (failed or not),
 * so a job can read the state its predecessor left behind.
 */
export function createQueue() {
  let tail: Promise<unknown> = Promise.resolve();
  let size = 0;
  const listeners = new Set<(size: number) => void>();
  const emit = () => {
    for (const l of listeners) l(size);
  };
  return {
    run<T>(job: () => Promise<T>): Promise<T> {
      size++;
      emit();
      const result = tail.then(job, job);
      tail = result.then(
        () => undefined,
        () => undefined,
      );
      const done = () => {
        size--;
        emit();
      };
      result.then(done, done);
      return result;
    },
    get size() {
      return size;
    },
    subscribe(listener: (size: number) => void) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
  };
}
