import { useSyncExternalStore } from 'react';
import type { SlotRef } from './inventoryOps.ts';

/**
 * The item slot picked up for a move without dragging: "Move" in a slot's menu or the M key picks it
 * up, Enter, Space or a click on another slot puts it there, Escape puts it back. One per page; the
 * Inventory tab clears it when it closes.
 */
let picked: SlotRef | null = null;
const listeners = new Set<() => void>();

export function pickSlot(ref: SlotRef | null) {
  if (picked?.group === ref?.group && picked?.slot === ref?.slot) return;
  picked = ref;
  for (const l of listeners) l();
}

export const pickedSlot = () => picked;

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function usePickedSlot() {
  return useSyncExternalStore(subscribe, pickedSlot, () => null);
}
