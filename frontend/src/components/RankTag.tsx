import { useMemo } from 'react';
import { parseFormatted } from '../lib/format.ts';
import { colorHex, flatten } from '../lib/text.ts';
import type { PlayerSummary } from '../lib/types.ts';

/**
 * A player's LuckPerms rank as a tag: the prefix with its colours (`&`/`§` codes, hex, MiniMessage)
 * in the panel's font, or the group's name when it has no prefix (nothing for `default`).
 */
export default function RankTag({ rank, size = 'sm' }: { rank: PlayerSummary['rank']; size?: 'xs' | 'sm' }) {
  const segments = useMemo(() => {
    const prefix = rank?.prefix?.replace(/§/g, '&').trim();
    if (!prefix) return null;
    return flatten(parseFormatted(prefix, { miniMessage: prefix.includes('<') }), null).filter(
      (s) => s.text.trim() || s.text,
    );
  }, [rank?.prefix]);
  if (!rank) return null;
  if (!segments?.length) {
    if (!rank.group || rank.group === 'default') return null;
    return <span className={`mcm-rank mcm-rank-plain mcm-rank-${size}`}>{rank.display ?? rank.group}</span>;
  }
  return (
    <span className={`mcm-rank mcm-rank-${size}`} title={rank.display ?? rank.group}>
      {segments.map((s, i) => (
        <span
          key={i}
          style={{
            color: s.color ? colorHex(s.color) : undefined,
            fontWeight: s.bold ? 700 : undefined,
            fontStyle: s.italic ? 'italic' : undefined,
            textDecoration:
              [s.underlined && 'underline', s.strikethrough && 'line-through'].filter(Boolean).join(' ') || undefined,
          }}
        >
          {s.text}
        </span>
      ))}
    </span>
  );
}
