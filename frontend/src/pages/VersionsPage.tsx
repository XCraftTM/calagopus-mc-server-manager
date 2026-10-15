import ServerContentContainer from '@/elements/containers/ServerContentContainer.tsx';
import ServerVersion from '../components/ServerVersion.tsx';
import { useExtTranslations } from '../translations.ts';

/** The server software and Minecraft version, and installing another one. */
export default function VersionsPage() {
  const { t } = useExtTranslations();
  return (
    <ServerContentContainer title={t('versions.title', {})} subtitle={t('versions.subtitle', {})}>
      <ServerVersion />
    </ServerContentContainer>
  );
}
