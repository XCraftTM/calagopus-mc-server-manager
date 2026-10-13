import { faMapLocationDot } from '@fortawesome/free-solid-svg-icons';
import ServerContentContainer from '@/elements/containers/ServerContentContainer.tsx';
import EmptyState from '@/elements/feedback/EmptyState.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import MapView from '../components/MapView.tsx';
import PluginBanner from '../components/PluginBanner.tsx';
import { useOverview } from '../lib/hooks.ts';
import { useExtTranslations } from '../translations.ts';

/** The world map, its own entry in the server sidebar. */
export default function MapPage() {
  const { t } = useExtTranslations();
  const { data: overview } = useOverview();
  return (
    <ServerContentContainer title={t('map.pageTitle', {})}>
      <Stack>
        <PluginBanner compact />
        {overview?.info.is_proxy ? (
          <EmptyState icon={faMapLocationDot} title={t('map.proxyTitle', {})} description={t('map.proxyText', {})} />
        ) : (
          <MapView />
        )}
      </Stack>
    </ServerContentContainer>
  );
}
