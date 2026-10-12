import { useQuery } from '@tanstack/react-query';
import { Fragment, type ReactNode } from 'react';
import Spinner from '@/elements/feedback/Spinner.tsx';
import { useServerStore } from '@/stores/server.ts';
import { packsApi, qk, setAssetVersion } from '../lib/api.ts';
import { clearModelCache } from '../lib/gameData.ts';
import { clearIconCache } from '../render/item.ts';

/**
 * Learns which texture packs the viewer uses before any asset is requested, so every asset URL
 * carries the right version. When the packs change, the page is mounted afresh with new URLs.
 */
export default function PackGate({ children }: { children: ReactNode }) {
  const server = useServerStore((s) => s.server.uuid);
  const { data, isLoading } = useQuery({
    queryKey: qk(server, 'texture-packs'),
    queryFn: () => packsApi.list(server),
    staleTime: 10_000,
    retry: 0,
  });
  if (isLoading) return <Spinner.Centered />;
  // without access (or on errors) the vanilla/server assets are used
  const version = data?.version ?? '';
  if (setAssetVersion(version)) {
    clearIconCache();
    clearModelCache();
  }
  return <Fragment key={version}>{children}</Fragment>;
}
