import { faBoxOpen, faClipboard, faCopy, faPaste, faPen, faPlus, faTrash } from '@fortawesome/free-solid-svg-icons';
import classNames from 'classnames';
import { memo, useState } from 'react';
import ContextMenu, { type ContextMenuItem } from '@/elements/overlays/ContextMenu.tsx';
import { useServerStore } from '@/stores/server.ts';
import { assetUrl } from '../lib/api.ts';
import { defaultMaxDamage } from '../lib/gameData.ts';
import { copyItem, readItem } from '../lib/itemClipboard.ts';
import type { ItemView } from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';
import ItemIcon from './ItemIcon.tsx';
import ItemTooltip from './ItemTooltip.tsx';
import McText from './McText.tsx';

export const DRAG_MIME = 'application/x-mcmanager-slot';

export interface DragPayload {
  /** storage group, e.g. `player` or `container:inv:5` */
  group: string;
  slot: string;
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
  const [hover, setHover] = useState<{ x: number; y: number } | null>(null);
  const [dragOver, setDragOver] = useState(false);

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
            editable && 'mcm-slot-editable',
          )}
          role='button'
          tabIndex={0}
          aria-label={item ? `${item.id} ×${item.count}` : t('inventory.emptySlot', {})}
          draggable={editable && !!item}
          onDragStart={(e) => {
            setHover(null);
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
            const from = JSON.parse(raw) as DragPayload;
            if (from.group === group && from.slot === slot) return;
            onMove(from, { group, slot });
          }}
          onMouseMove={(e) => item && setHover({ x: e.clientX, y: e.clientY })}
          onMouseLeave={() => setHover(null)}
          onDoubleClick={() => {
            if (item && isContainer && onOpen) onOpen(slot, item);
            else if (editable && onEdit) onEdit(slot, item);
          }}
          onClick={() => {
            if (!item && editable && onEdit) onEdit(slot, null);
          }}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && editable && onEdit) onEdit(slot, item);
            if ((e.key === 'Delete' || e.key === 'Backspace') && editable && item && onDelete) onDelete(slot);
            if ((e.ctrlKey || e.metaKey) && e.key === 'c' && item) copy();
            if ((e.ctrlKey || e.metaKey) && e.key === 'v' && editable && onPaste) void paste();
          }}
          onContextMenu={(e) => {
            if (items.length === 0) return;
            e.preventDefault();
            setHover(null);
            openMenu(e.clientX, e.clientY);
          }}
        >
          {item ? (
            <ItemIcon item={item} size={32} />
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
          {hover && item && <ItemTooltip item={item} x={hover.x} y={hover.y} />}
        </div>
      )}
    </ContextMenu>
  );
}

export default memo(ItemSlot);
