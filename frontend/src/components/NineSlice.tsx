import { type CSSProperties, type ReactNode, useEffect, useRef, useState } from 'react';
import { loadImage } from '../lib/textures.ts';

/**
 * A box drawn like the game's nine-slice GUI sprites: corners kept, edges and centre stretched.
 * Drawn on one canvas at exact device pixels, so there are no seams between the pieces (CSS
 * border-image leaves visible cut lines when it scales).
 */
export default function NineSliceBox({
  src,
  spriteWidth,
  border,
  scale,
  className,
  style,
  children,
}: {
  src: string;
  /** vanilla sprite width (texture packs may be larger; borders scale with it) */
  spriteWidth: number;
  /** border width in vanilla sprite pixels */
  border: number;
  /** CSS pixels per sprite pixel */
  scale: number;
  className?: string;
  style?: CSSProperties;
  children?: ReactNode;
}) {
  const box = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const [size, setSize] = useState<{ w: number; h: number } | null>(null);
  const [img, setImg] = useState<HTMLImageElement | null>(null);

  useEffect(() => {
    let alive = true;
    loadImage(src).then((i) => alive && setImg(i));
    return () => {
      alive = false;
    };
  }, [src]);

  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setSize({ w: el.offsetWidth, h: el.offsetHeight }));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  useEffect(() => {
    const c = canvas.current;
    if (!c || !img || !size || !size.w || !size.h) return;
    const dpr = window.devicePixelRatio || 1;
    const W = Math.round(size.w * dpr),
      H = Math.round(size.h * dpr);
    c.width = W;
    c.height = H;
    const ctx = c.getContext('2d')!;
    ctx.imageSmoothingEnabled = false;
    ctx.clearRect(0, 0, W, H);
    const iw = img.naturalWidth,
      ih = img.naturalHeight;
    const sb = border * (iw / spriteWidth); // border in texture pixels
    const db = Math.min(Math.round(border * scale * dpr), Math.floor(W / 2), Math.floor(H / 2)); // on screen
    const sx = [0, sb, iw - sb, iw],
      sy = [0, sb, ih - sb, ih];
    const dx = [0, db, W - db, W],
      dy = [0, db, H - db, H];
    for (let r = 0; r < 3; r++) {
      for (let col = 0; col < 3; col++) {
        const w = dx[col + 1] - dx[col],
          h = dy[r + 1] - dy[r];
        if (w <= 0 || h <= 0) continue;
        ctx.drawImage(img, sx[col], sy[r], sx[col + 1] - sx[col], sy[r + 1] - sy[r], dx[col], dy[r], w, h);
      }
    }
  }, [img, size, border, scale, spriteWidth]);

  return (
    <div ref={box} className={`mcm-nine ${className ?? ''}`} style={style}>
      <canvas ref={canvas} className='mcm-nine-bg' aria-hidden='true' />
      {children}
    </div>
  );
}
