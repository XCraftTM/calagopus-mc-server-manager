import { faPuzzlePiece } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { useQueryClient } from '@tanstack/react-query';
import { createContext, useContext, useState } from 'react';
import Badge from '@/elements/data-display/Badge.tsx';
import { qk } from '../../lib/api.ts';
import { panelLocale } from '../../lib/locale.ts';
import type { ContentKind, ContentStore, KindTarget } from '../../lib/types.ts';
import { useExtTranslations } from '../../translations.ts';

export const STORE_COLOR: Record<ContentStore, string> = {
  modrinth: 'green',
  hangar: 'blue',
  curseforge: 'orange',
  spigot: 'yellow',
  pumpkin: 'orange',
};

export function StoreBadge({ store }: { store: ContentStore }) {
  const { t } = useExtTranslations();
  return (
    <Badge size='sm' variant='light' color={STORE_COLOR[store]}>
      {t(`content.stores.${store}`, {})}
    </Badge>
  );
}

/** Project icon (or a puzzle piece when there is none / it fails to load). */
export function ContentIcon({ url, size = 48 }: { url: string | null | undefined; size?: number }) {
  const [failed, setFailed] = useState(false);
  return (
    <span className='mcm-content-icon' style={{ width: size, height: size }}>
      {url && !failed ? (
        <img src={url} alt='' width={size} height={size} loading='lazy' onError={() => setFailed(true)} />
      ) : (
        <FontAwesomeIcon icon={faPuzzlePiece} style={{ fontSize: size * 0.45 }} />
      )}
    </span>
  );
}

export const compact = (n: number) => {
  if (!Number.isFinite(n)) return '0';
  try {
    return new Intl.NumberFormat(panelLocale(), { notation: 'compact', maximumFractionDigits: 1 }).format(n);
  } catch {
    return new Intl.NumberFormat('en', { notation: 'compact', maximumFractionDigits: 1 }).format(n);
  }
};

export const fileSize = (n: number | null | undefined) => {
  if (!n) return '';
  if (n < 1024 * 1024) return `${Math.max(1, Math.round(n / 1024))} KB`;
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
};

/** The kind being managed and its folder/loaders, for every part of the page. */
/** The content kind being shown, where it goes on this server, and the server's Minecraft version. */
export const KindContext = createContext<{ kind: ContentKind; target: KindTarget; minecraft: string | null } | null>(
  null,
);
export function useKind() {
  const k = useContext(KindContext);
  if (!k) throw new Error('KindContext missing');
  return k;
}

/** Refreshes installed lists and search results (installed marks) after a change. */
export function useContentRefresh(server: string) {
  const client = useQueryClient();
  return () => {
    client.invalidateQueries({ queryKey: qk(server, 'content', 'installed') });
    client.invalidateQueries({ queryKey: qk(server, 'content', 'search') });
    client.invalidateQueries({ queryKey: qk(server, 'content', 'project') });
  };
}
