import {
  faArrowsUpDownLeftRight,
  faBoxOpen,
  faClipboard,
  faCopy,
  faPaste,
  faPen,
  faPlus,
  faRightToBracket,
  faTrash,
} from '@fortawesome/free-solid-svg-icons';
import classNames from 'classnames';
import { memo, useState } from 'react';
import ContextMenu, { type ContextMenuItem } from '@/elements/overlays/ContextMenu.tsx';
import { useServerStore } from '@/stores/server.ts';
import { assetUrl } from '../lib/api.ts';
import { defaultMaxDamage, itemLabel, useGameStrings } from '../lib/gameData.ts';
import type { SlotRef } from '../lib/inventoryOps.ts';
import { copyItem, readItem } from '../lib/itemClipboard.ts';
import { pickSlot, usePickedSlot } from '../lib/slotMove.ts';
import type { ItemView } from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';
import ErrorBoundary from './ErrorBoundary.tsx';
import ItemIcon from './ItemIcon.tsx';
import ItemTooltip from './ItemTooltip.tsx';
import McText from './McText.tsx';

export const DRAG_MIME = 'application/x-mcmanager-slot';

/** What a drag carries: the storage group (e.g. `player` or `container:inv:5`) and the slot. */
export type DragPayload = SlotRef;

/** A drag payload from the drop event, or null when it isn't one of ours. */
function readPayload(raw: string): DragPayload | null {
  try {
    const p = JSON.parse(raw) as Partial<DragPayload> | null;
    return p && typeof p.group === 'string' && typeof p.slot === 'string' ? { group: p.group, slot: p.slot } : null;
  } catch {
    return null;
  }
}

export interface SlotProps {
  group: string;
  slot: string;
  item: ItemView | null;
  editable: boolean;
  selected?: boolean;
  /** placeholder sprite (asset path) shown when the slot is empty, e.g. armor silhouettes */
  placeholder?: string | null;
  onMove?: (from: DragPayload, to: DragPayload) => void;
  onEdit?: (slot: string, item: ItemView | null) => void;
  onDelete?: (slot: string) => void;
  onDuplicate?: (slot: string, item: ItemView) => void;
  onOpen?: (slot: string, item: ItemView) => void;
  /** puts the item (SNBT) from the clipboard into the slot */
  onPaste?: (slot: string, raw: string) => void;
}

function durabilityColor(fraction: number) {
  // vanilla: hue from red (0) to green (1/3)
  return `hsl(${Math.max(0, Math.min(1, fraction)) * 120}, 100%, 50%)`;
}

function ItemSlot({
  group,
  slot,
  item,
  editable,
  selected,
  placeholder,
  onMove,
  onEdit,
  onDelete,
  onDuplicate,
  onOpen,
  onPaste,
}: SlotProps) {
  const { t } = useExtTranslations();
  const server = useServerStore((s) => s.server.uuid);
  const lang = useGameStrings();
  const [hover, setHover] = useState<{ x: number; y: number } | null>(null);
  const [dragOver, setDragOver] = useState(false);
  // a slot picked up for a move without dragging (keyboard, touch, the menu)
  const picked = usePickedSlot();
  const isPicked = picked?.group === group && picked.slot === slot;
  const canPlace = !!picked && !isPicked && editable && !!onMove;
  const place = () => {
    if (!picked || !onMove) return;
    const from = picked;
    pickSlot(null);
    onMove(from, { group, slot });
  };

  const max = item ? (item.max_damage ?? defaultMaxDamage(item.id)) : null;
  const damage = item?.damage ?? 0;
  const showBar = !!item && !!max && damage > 0 && !item.unbreakable;
  const isContainer = !!item?.container && item.container_kind !== null;

  const items: ContextMenuItem[] = [];
  if (item && isContainer && onOpen) {
    items.push({
      type: 'action',
      icon: faBoxOpen,
      label: t('inventory.open', {}),
      onClick: () => onOpen(slot, item),
      color: 'gray',
    });
  }
  if (editable && onEdit) {
    items.push({
      type: 'action',
      icon: item ? faPen : faPlus,
      label: item ? t('inventory.edit', {}) : t('inventory.add', {}),
      onClick: () => onEdit(slot, item),
      color: 'gray',
    });
  }
  if (canPlace) {
    items.push({
      type: 'action',
      icon: faRightToBracket,
      label: t('inventory.moveHere', {}),
      onClick: place,
      color: 'gray',
    });
  }
  if (editable && item && onMove && !isPicked) {
    items.push({
      type: 'action',
      icon: faArrowsUpDownLeftRight,
      label: t('inventory.move', {}),
      onClick: () => pickSlot({ group, slot }),
      color: 'gray',
    });
  }
  if (editable && item && onDuplicate) {
    items.push({
      type: 'action',
      icon: faCopy,
      label: t('inventory.duplicate', {}),
      onClick: () => onDuplicate(slot, item),
      color: 'gray',
    });
  }
  const copy = () => {
    if (item?.raw) void copyItem(item.raw);
  };
  const paste = async () => {
    const raw = await readItem();
    if (raw && onPaste) onPaste(slot, raw);
  };
  if (item?.raw) {
    items.push({
      type: 'action',
      icon: faClipboard,
      label: t('inventory.copy', {}),
      onClick: copy,
      color: 'gray',
    });
  }
  if (editable && onPaste) {
    items.push({
      type: 'action',
      icon: faPaste,
      label: t('inventory.paste', {}),
      onClick: () => void paste(),
      color: 'gray',
    });
  }
  if (editable && item && onDelete) {
    items.push({
      type: 'action',
      icon: faTrash,
      label: t('inventory.delete', {}),
      onClick: () => onDelete(slot),
      color: 'red',
    });
  }

  return (
    <ContextMenu items={items}>
      {({ openMenu }) => (
        <div
          className={classNames(
            'mcm-slot',
            selected && 'mcm-slot-selected',
            dragOver && 'mcm-slot-over',
            isPicked && 'mcm-slot-picked',
            canPlace && 'mcm-slot-target',
            editable && 'mcm-slot-editable',
          )}
          role='button'
          tabIndex={0}
          aria-label={item ? itemLabel(lang, item) : t('inventory.emptySlot', {})}
          aria-pressed={isPicked || undefined}
          aria-keyshortcuts={editable && item && onMove ? 'M' : undefined}
          draggable={editable && !!item}
          onDragStart={(e) => {
            setHover(null);
            pickSlot(null);
            e.dataTransfer.setData(DRAG_MIME, JSON.stringify({ group, slot } satisfies DragPayload));
            e.dataTransfer.effectAllowed = 'move';
          }}
          onDragOver={(e) => {
            if (!editable || !e.dataTransfer.types.includes(DRAG_MIME)) return;
            e.preventDefault();
            e.dataTransfer.dropEffect = 'move';
            setDragOver(true);
          }}
          onDragLeave={() => setDragOver(false)}
          onDrop={(e) => {
            setDragOver(false);
            const raw = e.dataTransfer.getData(DRAG_MIME);
            if (!raw || !onMove) return;
            e.preventDefault();
            const from = readPayload(raw);
            if (!from || (from.group === group && from.slot === slot)) return;
            onMove(from, { group, slot });
          }}
          onMouseMove={(e) => item && setHover({ x: e.clientX, y: e.clientY })}
          onMouseLeave={() => setHover(null)}
          onDoubleClick={() => {
            if (picked) return;
            if (item && isContainer && onOpen) onOpen(slot, item);
            else if (editable && onEdit) onEdit(slot, item);
          }}
          onClick={() => {
            // a picked-up item goes where the next click lands (the way to move on touch screens)
            if (canPlace) place();
            else if (isPicked) pickSlot(null);
            else if (!item && editable && onEdit) onEdit(slot, null);
          }}
          onKeyDown={(e) => {
            // keys of this slot only, not of the menu or tooltip inside it
            if (e.target !== e.currentTarget) return;
            const mod = e.ctrlKey || e.metaKey;
            if (e.key === 'Escape' && picked) {
              e.preventDefault();
              pickSlot(null);
            } else if (e.key === 'Enter' || e.key === ' ') {
              // Enter and Space both activate a button; Space must not scroll the page
              e.preventDefault();
              if (canPlace) place();
              else if (isPicked) pickSlot(null);
              else if (item && isContainer && onOpen && !(editable && onEdit)) onOpen(slot, item);
              else if (editable && onEdit) onEdit(slot, item);
            } else if (!mod && !e.altKey && (e.key === 'm' || e.key === 'M') && editable && onMove) {
              e.preventDefault();
              if (canPlace) place();
              else if (isPicked) pickSlot(null);
              else if (item) pickSlot({ group, slot });
            } else if ((e.key === 'Delete' || e.key === 'Backspace') && editable && item && onDelete) {
              e.preventDefault();
              onDelete(slot);
            } else if (mod && e.key === 'c' && item) copy();
            else if (mod && e.key === 'v' && editable && onPaste) void paste();
          }}
          onContextMenu={(e) => {
            if (items.length === 0) return;
            e.preventDefault();
            setHover(null);
            openMenu(e.clientX, e.clientY);
          }}
        >
          {item ? (
            // one item the renderer can't handle shows as a broken tile, the rest of the grid stays
            <ErrorBoundary resetKey={item.raw} fallback={<span className='mcm-item-missing' title={item.id} />}>
              <ItemIcon item={item} size={32} />
            </ErrorBoundary>
          ) : placeholder ? (
            <img className='mcm-slot-placeholder' src={assetUrl(server, placeholder)} alt='' draggable={false} />
          ) : null}
          {showBar && (
            <span className='mcm-durability'>
              <span
                style={{ width: `${(1 - damage / max!) * 100}%`, background: durabilityColor(1 - damage / max!) }}
              />
            </span>
          )}
          {item && item.count > 1 && (
            <span className='mcm-count'>
              <McText component={String(item.count)} scale={2} tight />
            </span>
          )}
          {hover && item && (
            <ErrorBoundary resetKey={item.raw} fallback={null}>
              <ItemTooltip item={item} x={hover.x} y={hover.y} />
            </ErrorBoundary>
          )}
        </div>
      )}
    </ContextMenu>
  );
}

const Slot = memo(ItemSlot);

/**
 * A slot that survives its own item: whatever in a tile fails to render (label, menu, count) leaves a
 * broken tile behind, not a broken page.
 */
export default function SafeItemSlot(props: SlotProps) {
  return (
    <ErrorBoundary
      resetKey={props.item?.raw ?? null}
      fallback={
        <div className='mcm-slot' title={props.item?.id}>
          <span className='mcm-item-missing' />
        </div>
      }
    >
      <Slot {...props} />
    </ErrorBoundary>
  );
}
