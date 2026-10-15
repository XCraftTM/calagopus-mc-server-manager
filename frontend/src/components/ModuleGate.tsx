import type { ReactNode } from 'react';
import Alert from '@/elements/feedback/Alert.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import { useFeatures } from '../lib/hooks.ts';
import type { ModuleName } from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';

/** A page of a module: a notice instead when the admin switched it off or the server isn't served. */
export default function ModuleGate({ module, children }: { module: ModuleName; children: ReactNode }) {
  const { t } = useExtTranslations();
  const { data, isLoading } = useFeatures();
  if (isLoading) return <Spinner.Centered />;
  if (data && !data.served) {
    return (
      <Alert color='yellow' title={t('disabled.title', {})}>
        {t('disabled.server', {})}
      </Alert>
    );
  }
  if (data && !data.modules[module]) {
    return (
      <Alert color='yellow' title={t('disabled.title', {})}>
        {t('disabled.module', {})}
      </Alert>
    );
  }
  // the extension's own type scale (see .mcm-root)
  return <div className='mcm-root'>{children}</div>;
}
