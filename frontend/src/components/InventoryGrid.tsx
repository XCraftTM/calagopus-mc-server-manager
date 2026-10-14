import type { ReactNode } from 'react';
import type { Equipment, ItemView } from '../lib/types.ts';
import ItemSlot, { type SlotProps } from './ItemSlot.tsx';

type Handlers = Pick<SlotProps, 'onMove' | 'onEdit' | 'onDelete' | 'onDuplicate' | 'onOpen' | 'onPaste'>;

function bySlot(items: ItemView[]) {
  const map = new Map<number, ItemView>();
  for (const i of items) if (i.slot !== null) map.set(i.slot, i);
  return map;
}

/** Armor silhouettes: 1.20.2+ GUI sprites, with the pre-1.20.2 item textures as fallback naming. */
export const ARMOR_PLACEHOLDERS: Record<string, string> = {
  head: 'assets/minecraft/textures/gui/sprites/container/slot/helmet.png',
  chest: 'assets/minecraft/textures/gui/sprites/container/slot/chestplate.png',
  legs: 'assets/minecraft/textures/gui/sprites/container/slot/leggings.png',
  feet: 'assets/minecraft/textures/gui/sprites/container/slot/boots.png',
  offhand: 'assets/minecraft/textures/gui/sprites/container/slot/shield.png',
};

export function SlotRow({ children }: { children: ReactNode }) {
  return <div className='mcm-slot-row'>{children}</div>;
}

/** A 9-wide grid (ender chest, shulker box, chest rows). */
export function ContainerGrid({
  group,
  items,
  rows = 3,
  prefix,
  editable,
  ...handlers
}: { group: string; items: ItemView[]; rows?: number; prefix: string; editable: boolean } & Handlers) {
  const map = bySlot(items);
  return (
    <div className='mcm-grid'>
      {Array.from({ length: rows }, (_, r) => (
        <SlotRow key={r}>
          {Array.from({ length: 9 }, (_, c) => {
            const i = r * 9 + c;
            return (
              <ItemSlot
                key={i}
                group={group}
                slot={`${prefix}${i}`}
                item={map.get(i) ?? null}
                editable={editable}
                {...handlers}
              />
            );
          })}
        </SlotRow>
      ))}
    </div>
  );
}

/** The player's inventory laid out like the game's survival inventory screen. */
export function PlayerInventory({
  inventory,
  equipment,
  selected,
  editable,
  center,
  offhand = true,
  ...handlers
}: {
  inventory: ItemView[];
  equipment: Equipment;
  /** false before 1.9 */
  offhand?: boolean;
  selected: number;
  editable: boolean;
  center?: ReactNode;
} & Handlers) {
  const map = bySlot(inventory);
  const slot = (i: number) => (
    <ItemSlot
      key={i}
      group='player'
      slot={`inv:${i}`}
      item={map.get(i) ?? null}
      editable={editable}
      selected={i === selected}
      {...handlers}
    />
  );
  const armor = (key: 'head' | 'chest' | 'legs' | 'feet') => (
    <ItemSlot
      key={key}
      group='player'
      slot={`armor:${key}`}
      item={equipment[key]}
      editable={editable}
      placeholder={ARMOR_PLACEHOLDERS[key]}
      {...handlers}
    />
  );
  return (
    <div className='mcm-inventory'>
      <div className='mcm-inventory-top'>
        <div className='mcm-armor-column'>
          {armor('head')}
          {armor('chest')}
          {armor('legs')}
          {armor('feet')}
        </div>
        <div className='mcm-inventory-center'>{center}</div>
        <div className='mcm-offhand'>
          {offhand && (
            <ItemSlot
              group='player'
              slot='offhand'
              item={equipment.offhand}
              editable={editable}
              placeholder={ARMOR_PLACEHOLDERS.offhand}
              {...handlers}
            />
          )}
        </div>
      </div>
      <div className='mcm-grid mcm-main'>
        {[0, 1, 2].map((r) => (
          <SlotRow key={r}>{Array.from({ length: 9 }, (_, c) => slot(9 + r * 9 + c))}</SlotRow>
        ))}
      </div>
      <div className='mcm-grid mcm-hotbar'>
        <SlotRow>{Array.from({ length: 9 }, (_, c) => slot(c))}</SlotRow>
      </div>
    </div>
  );
}
