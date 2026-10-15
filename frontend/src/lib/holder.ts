import { createContext, useContext } from 'react';

/**
 * Who holds the items shown below (a player's inventory): compasses point from their position and
 * facing, clocks show their world's time, models may depend on their dimension or selected slot.
 */
export interface HolderBase {
  dimension: string;
  pos: [number, number, number];
  yaw: number;
  /** hotbar slot in hand (null for storages that aren't the inventory, like the ender chest) */
  selectedSlot: number | null;
  dayTime: number | null;
  day: number | null;
  spawn: [number, number, number] | null;
  lastDeath: [string, [number, number, number]] | null;
}

/** What the model request sends (see the backend's `Holder`). */
export interface Holder {
  dimension: string;
  pos: [number, number, number];
  yaw: number;
  selected: boolean;
  day_time: number | null;
  day: number | null;
  spawn: [number, number, number] | null;
  last_death: [string, [number, number, number]] | null;
}

export const ItemHolderContext = createContext<HolderBase | null>(null);

/** The holder for one item, rounded so small moves don't ask for new models. */
export function useItemHolder(slot: number | null | undefined): Holder | null {
  const base = useContext(ItemHolderContext);
  if (!base) return null;
  const r = (v: number, step: number) => Math.round(v / step) * step;
  return {
    dimension: base.dimension,
    pos: [r(base.pos[0], 0.5), r(base.pos[1], 1), r(base.pos[2], 0.5)],
    yaw: r(base.yaw, 2),
    selected: base.selectedSlot !== null && slot === base.selectedSlot,
    day_time: base.dayTime === null ? null : r(base.dayTime, 100),
    day: base.day,
    spawn: base.spawn,
    last_death: base.lastDeath,
  };
}
