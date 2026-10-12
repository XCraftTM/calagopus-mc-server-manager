import { idPath } from './gameData.ts';
import type { Equipment, ItemView } from './types.ts';

/** Vanilla armor points (head, chest, legs, feet) per material. */
const MATERIALS: Record<string, [number, number, number, number]> = {
  leather: [1, 3, 2, 1],
  chainmail: [2, 5, 4, 1],
  copper: [2, 4, 3, 1],
  iron: [2, 6, 5, 2],
  golden: [2, 5, 3, 1],
  diamond: [3, 8, 6, 3],
  netherite: [3, 8, 6, 3],
};
const PIECES = ['helmet', 'chestplate', 'leggings', 'boots'] as const;
const SLOTS = ['head', 'chest', 'legs', 'feet'] as const;

function itemArmor(item: ItemView, slot: number): number {
  // explicit attribute modifiers replace the item's defaults, like the game does
  const mods = item.attribute_modifiers.filter(
    (m) =>
      ['armor', 'generic.armor'].includes(idPath(m.attribute)) &&
      ['add_value', 'addition', '0'].includes(String(m.operation)) &&
      (!m.slot || ['any', 'armor', SLOTS[slot]].includes(m.slot)),
  );
  if (item.attribute_modifiers.length > 0) return mods.reduce((a, m) => a + m.amount, 0);
  const name = idPath(item.id);
  if (name === 'turtle_helmet') return slot === 0 ? 2 : 0;
  const [material, piece] = name.split(/_(?=[^_]+$)/);
  if (PIECES[slot] !== piece) return 0;
  return MATERIALS[material]?.[slot] ?? 0;
}

/**
 * Armor points from what a player wears. Saved player files only hold the attribute's base (0);
 * the game adds the equipment at runtime, so offline players need it computed.
 */
export function armorPoints(equipment: Equipment): number {
  return SLOTS.reduce((sum, slot, i) => {
    const item = equipment[slot];
    return item ? sum + itemArmor(item, i) : sum;
  }, 0);
}
