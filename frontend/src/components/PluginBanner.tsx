import { faPlug } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Text } from '@mantine/core';
import { useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import Button from '@/elements/buttons/Button.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import { api, qk } from '../lib/api.ts';
import { useCan, useOverview, useServerUuid } from '../lib/hooks.ts';
import { useExtTranslations } from '../translations.ts';

/** Closed in this page load (also when cookies are blocked). */
const hidden = new Set<string>();
const COOKIE = 'mcm_plugin_banner';

/** Closed banners, in a cookie without expiry: it lasts until the browser closes, in every tab. */
function dismissed(): string[] {
  const raw = document.cookie
    .split('; ')
    .find((c) => c.startsWith(`${COOKIE}=`))
    ?.slice(COOKIE.length + 1);
  try {
    return raw ? decodeURIComponent(raw).split(',') : [];
  } catch {
    return [];
  }
}

const dismissKey = (server: string, variant: string) => `${server.slice(0, 8)}:${variant}`;

/** Explains what live data adds and offers to install the helper plugin; can be closed until the browser closes. */
export default function PluginBanner({ compact = false }: { compact?: boolean }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const can = useCan();
  const { data } = useOverview();
  const client = useQueryClient();
  const { addToast } = useToast();
  const [installing, setInstalling] = useState(false);
  const [, rerender] = useState(0);
  // closed banners stay closed until the browser closes (per server; a newer plugin version shows again)
  const dismiss = (variant: string) => {
    const key = dismissKey(server, variant);
    hidden.add(key);
    const keys = [...new Set([...dismissed(), key])].slice(-50);
    document.cookie = `${COOKIE}=${encodeURIComponent(keys.join(','))}; path=/; SameSite=Lax`;
    rerender((n) => n + 1);
  };
  const closed = (variant: string) => {
    const key = dismissKey(server, variant);
    return hidden.has(key) || dismissed().includes(key);
  };

  if (!data) return null;
  const info = data.info;
  if (info.plugin) {
    // a different version, or the same version number from a different build
    const outdated =
      info.plugin.plugin_version !== data.plugin_bundled_version ||
      (!!info.plugin.jar_sha256 &&
        !!data.plugin_bundled_sha256 &&
        info.plugin.jar_sha256 !== data.plugin_bundled_sha256);
    const variant = `update-${data.plugin_bundled_version}-${(data.plugin_bundled_sha256 ?? '').slice(0, 12)}`;
    if (outdated && can.plugin && info.plugin_platform !== 'none' && !closed(variant)) {
      return (
        <Alert
          color='blue'
          icon={<FontAwesomeIcon icon={faPlug} />}
          title={t('plugin.updateTitle', {})}
          withCloseButton
          onClose={() => dismiss(variant)}
        >
          <Stack gap='xs' align='flex-start'>
            <Text size='sm'>
              {t('plugin.updateText', { installed: info.plugin.plugin_version, bundled: data.plugin_bundled_version })}
            </Text>
            <Button size='xs' loading={installing} onClick={() => install()}>
              {t('plugin.update', {})}
            </Button>
          </Stack>
        </Alert>
      );
    }
    return null;
  }

  async function install() {
    setInstalling(true);
    try {
      await api.installPlugin(server);
      addToast(t('plugin.installed', {}), 'success');
      client.invalidateQueries({ queryKey: qk(server, 'overview') });
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
    } finally {
      setInstalling(false);
    }
  }

  const supported = info.plugin_platform !== 'none';
  if (compact && !supported) return null;
  const variant = !supported ? 'unsupported' : info.plugin_installed ? 'not-running' : 'install';
  if (closed(variant)) return null;
  return (
    <Alert
      color={supported ? 'yellow' : 'gray'}
      icon={<FontAwesomeIcon icon={faPlug} />}
      title={supported ? t('plugin.bannerTitle', {}) : t('plugin.unsupportedTitle', {})}
      withCloseButton
      onClose={() => dismiss(variant)}
    >
      <Stack gap='xs' align='flex-start'>
        <Text size='sm'>
          {supported
            ? info.plugin_installed
              ? t('plugin.installedNotRunning', {})
              : t('plugin.bannerText', {})
            : t('plugin.unsupportedText', { software: info.software ?? '?' })}
        </Text>
        {supported && !info.plugin_installed && can.plugin && (
          <Button
            size='xs'
            leftSection={<FontAwesomeIcon icon={faPlug} />}
            loading={installing}
            onClick={() => install()}
          >
            {t('plugin.install', {})}
          </Button>
        )}
      </Stack>
    </Alert>
  );
}
