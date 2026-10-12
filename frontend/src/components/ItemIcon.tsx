import { useEffect, useState } from 'react';
import { useServerStore } from '@/stores/server.ts';
import { assetUrl } from '../lib/api.ts';
import type { ItemView } from '../lib/types.ts';
import { type IconInput, itemIcon } from '../render/item.ts';

export function hasGlint(item: Pick<ItemView, 'glint' | 'enchantments' | 'stored_enchantments' | 'id'>) {
  if (item.glint !== null && item.glint !== undefined) return item.glint;
  return (
    item.enchantments.length > 0 ||
    item.stored_enchantments.length > 0 ||
    /:(enchanted_golden_apple|experience_bottle|nether_star|end_crystal|written_book|debug_stick|enchanted_book)$/.test(
      item.id,
    )
  );
}

interface Props {
  item: IconInput & Partial<Pick<ItemView, 'glint' | 'enchantments' | 'stored_enchantments'>>;
  size?: number;
  className?: string;
}

/** An item rendered like in the game's inventory, including the enchantment glint. */
export default function ItemIcon({ item, size = 32, className }: Props) {
  const server = useServerStore((s) => s.server.uuid);
  const [src, setSrc] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    let alive = true;
    setFailed(false);
    itemIcon(server, item, 64).then((url) => {
      if (!alive) return;
      setSrc(url);
      setFailed(!url);
    });
    return () => {
      alive = false;
    };
  }, [server, item.id, item.dyed_color, item.potion, item.trim?.material, item.profile_texture, item.profile_name]);

  const glint =
    !!src &&
    hasGlint({
      id: item.id,
      glint: item.glint ?? null,
      enchantments: item.enchantments ?? [],
      stored_enchantments: item.stored_enchantments ?? [],
    });

  return (
    <span className={`mcm-item-icon ${className ?? ''}`} style={{ width: size, height: size }}>
      {src ? (
        <img className='mcm-item-img' src={src} alt='' draggable={false} />
      ) : failed ? (
        <span className='mcm-item-missing' title={item.id} />
      ) : null}
      {glint && (
        <span
          className='mcm-glint mcm-item-img'
          style={{
            maskImage: `url(${src})`,
            WebkitMaskImage: `url(${src})`,
            backgroundImage: `url(${assetUrl(server, 'assets/minecraft/textures/misc/enchanted_glint_item.png')})`,
          }}
        />
      )}
    </span>
  );
}
