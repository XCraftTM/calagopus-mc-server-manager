import { useEffect, useRef, useState } from 'react';
import Switch from '@/elements/input/Switch.tsx';
import { useServerStore } from '@/stores/server.ts';
import { api, assetUrl } from '../lib/api.ts';
import { useServerUuid } from '../lib/hooks.ts';
import type { TextComponent } from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';
import McText from './McText.tsx';
import { useServerIcon } from './ServerIcon.tsx';

/** The server list's row: 305 wide, the icon 32, text from x 35, the MOTD wrapped at 271. */
const ROW = 305;

/**
 * The server as the multiplayer list shows it: icon, name, player count, ping and two MOTD lines,
 * in the game's font at the game's sizes (2× on wide screens).
 */
export default function MotdPreview({
  motd,
  online,
  max,
  iconVersion,
  usesPacks,
}: {
  motd: TextComponent;
  online: number;
  max: number;
  iconVersion: number;
  /** a resource or texture pack may change the font: offer the vanilla one */
  usesPacks: boolean;
}) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const name = useServerStore((s) => s.server.name);
  const hasIcon = useServerIcon();
  const [vanilla, setVanilla] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  // drawn at 2× (the game's usual GUI scale) and zoomed down where the row doesn't fit
  const scale = 2;
  const [zoom, setZoom] = useState(1);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const observer = new ResizeObserver(([e]) => setZoom(Math.min(1, e.contentRect.width / ((ROW + 4) * scale))));
    observer.observe(el);
    return () => observer.disconnect();
  }, []);
  const asset = (path: string) => `${assetUrl(server, path)}${vanilla ? '&vanilla=true' : ''}`;
  const px = (n: number) => `${n * scale}px`;
  return (
    <div className='mcm-serverlist-wrap'>
      <div
        ref={ref}
        className='mcm-serverlist'
        style={{
          backgroundImage: `linear-gradient(rgb(0 0 0 / 0.6), rgb(0 0 0 / 0.6)), url("${asset('assets/minecraft/textures/gui/options_background.png')}"), url("${asset('assets/minecraft/textures/gui/menu_background.png')}")`,
          backgroundSize: `auto, ${px(32)}, ${px(32)}`,
        }}
      >
        <div className='mcm-serverlist-entry' style={{ width: px(ROW + 4), height: px(36), borderWidth: scale, zoom }}>
          <img
            className='mcm-serverlist-icon'
            src={
              hasIcon ? api.iconUrl(server, iconVersion) : asset('assets/minecraft/textures/misc/unknown_server.png')
            }
            alt=''
            style={{ width: px(32), height: px(32), left: px(1), top: px(1) }}
          />
          <div className='absolute' style={{ left: px(36), top: px(2) }}>
            <McText segments={[{ text: name, color: 'white' }]} scale={scale} shadow={false} tight vanilla={vanilla} />
          </div>
          <div className='absolute flex items-start' style={{ right: px(2), top: px(2), gap: px(5) }}>
            <McText
              segments={[
                { text: String(online), color: 'gray' },
                { text: '/', color: 'dark_gray' },
                { text: String(max), color: 'gray' },
              ]}
              scale={scale}
              shadow={false}
              tight
              vanilla={vanilla}
            />
            <span className='mcm-serverlist-ping' style={{ width: px(10), height: px(8), gap: px(1) }}>
              {[2, 3, 4, 5, 6].map((h) => (
                <i key={h} style={{ height: px(h), width: px(1) }} />
              ))}
            </span>
          </div>
          <div className='absolute' style={{ left: px(36), top: px(13) }}>
            <McText
              component={motd}
              base={{ color: '#808080' }}
              wrap={ROW - 34}
              maxLines={2}
              scale={scale}
              shadow={false}
              tight
              vanilla={vanilla}
            />
          </div>
        </div>
      </div>
      {usesPacks && (
        <Switch
          size='xs'
          mt={6}
          label={t('quick.motdVanillaFont', {})}
          checked={vanilla}
          onChange={(e) => setVanilla(e.currentTarget.checked)}
        />
      )}
    </div>
  );
}
