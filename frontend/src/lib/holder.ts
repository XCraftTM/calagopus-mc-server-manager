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

/**
 * The holder for one item, quantized to match Minecraft's compass (32 steps ≈ 11.25°) and clock
 * (64 steps = 375 ticks) resolution so small moves or ticks don't fire new model requests.
 */
export function useItemHolder(
  slot: number | null | undefined,
  itemId?: string,
  hasCustomModel = false,
): Holder | null {
  const base = useContext(ItemHolderContext);
  if (!base) return null;
  const r = (v: number, step: number) => Math.round(v / step) * step;
  const selected = base.selectedSlot !== null && slot === base.selectedSlot;
  const isClock = !hasCustomModel && itemId === 'minecraft:clock';
  const isCompass = !hasCustomModel && (itemId === 'minecraft:compass' || itemId === 'minecraft:recovery_compass');
  return {
    dimension: base.dimension,
    // clocks don't depend on position or facing
    pos: isClock ? [0, 0, 0] : [r(base.pos[0], 2), r(base.pos[1], 4), r(base.pos[2], 2)],
    yaw: isClock ? 0 : r(base.yaw, 12),
    selected,
    // compasses don't depend on time of day
    day_time: isCompass || base.dayTime === null ? null : r(base.dayTime, 375),
    day: isCompass ? null : base.day,
    spawn: isClock ? null : base.spawn,
    last_death: isClock ? null : base.lastDeath,
  };
}
