import { faPlug } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { CloseButton } from '@mantine/core';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { type ReactNode, useEffect, useRef, useState } from 'react';
import { httpErrorToHuman } from '@/api/axios.ts';
import Button from '@/elements/buttons/Button.tsx';
import Tooltip from '@/elements/overlays/Tooltip.tsx';
import { useToast } from '@/providers/ToastProvider.tsx';
import { api, qk } from '../lib/api.ts';
import { useCan, useOverview, useServerUuid } from '../lib/hooks.ts';
import type { Overview } from '../lib/types.ts';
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

/** Fabric, Quilt, Forge and NeoForge get the helper as a mod. */
const isModPlatform = (platform: Overview['info']['plugin_platform']) =>
  platform === 'fabric' || platform === 'forge' || platform === 'neoforge';

/** A different plugin version, or the same version number from a different build. */
function isOutdated(data: Overview) {
  const p = data.info.plugin;
  return (
    !!p &&
    (p.plugin_version !== data.plugin_bundled_version ||
      (!!p.jar_sha256 && !!data.plugin_bundled_sha256 && p.jar_sha256 !== data.plugin_bundled_sha256))
  );
}

/**
 * While the plugin is missing, not running or outdated, asks every few seconds whether it answers
 * now (installed and restarted, updated, server back up) and reloads the page's data when it does.
 */
function usePluginWatch(server: string, data: Overview | undefined) {
  const client = useQueryClient();
  const info = data?.info;
  const outdated = !!data && isOutdated(data);
  const waiting = !!info && info.plugin_platform !== 'none' && data.plugin_available && (!info.plugin || outdated);
  const { data: status } = useQuery({
    queryKey: qk(server, 'plugin-status'),
    queryFn: () => api.pluginStatus(server),
    enabled: waiting,
    refetchInterval: outdated ? 10_000 : 5_000,
    refetchIntervalInBackground: false,
    staleTime: 0,
  });
  const refreshing = useRef(false);
  useEffect(() => {
    if (!status || !info || refreshing.current) return;
    const changed =
      !!status.plugin !== !!info.plugin ||
      status.plugin_installed !== info.plugin_installed ||
      status.plugin?.plugin_version !== info.plugin?.plugin_version ||
      status.plugin?.jar_sha256 !== info.plugin?.jar_sha256;
    if (!changed) return;
    refreshing.current = true;
    api
      .overview(server, true)
      .then((o) => {
        client.setQueryData(qk(server, 'overview'), o);
        // everything that has live data now
        client.invalidateQueries({ queryKey: qk(server, 'players') });
        client.invalidateQueries({ queryKey: qk(server, 'player') });
        client.invalidateQueries({ queryKey: qk(server, 'world') });
      })
      .catch(() => undefined)
      .finally(() => {
        refreshing.current = false;
      });
  }, [status]);
}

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
  usePluginWatch(server, data);

  if (!data) return null;
  const info = data.info;
  const mod = isModPlatform(info.plugin_platform);
  if (info.plugin) {
    const outdated = isOutdated(data);
    const variant = `update-${data.plugin_bundled_version}-${(data.plugin_bundled_sha256 ?? '').slice(0, 12)}`;
    // the new jar is in place; the server still runs the old one until it restarts
    const installed = !!data.plugin_bundled_sha256 && data.plugin_file_sha256 === data.plugin_bundled_sha256;
    if (outdated && installed && info.plugin_platform !== 'none' && !closed(`${variant}-restart`)) {
      return (
        <PluginBar
          color='yellow'
          title={mod ? t('plugin.mod.updateInstalledTitle', {}) : t('plugin.updateInstalledTitle', {})}
          text={t('plugin.updateInstalledShort', { bundled: data.plugin_bundled_version })}
          details={t('plugin.updateInstalledText', {
            installed: info.plugin.plugin_version,
            bundled: data.plugin_bundled_version,
          })}
          action={null}
          onClose={() => dismiss(`${variant}-restart`)}
        />
      );
    }
    if (outdated && can.plugin && data.plugin_available && info.plugin_platform !== 'none' && !closed(variant)) {
      return (
        <PluginBar
          color='blue'
          title={mod ? t('plugin.mod.updateTitle', {}) : t('plugin.updateTitle', {})}
          text={t('plugin.updateShort', {
            installed: info.plugin.plugin_version,
            bundled: data.plugin_bundled_version,
          })}
          details={
            mod
              ? t('plugin.mod.updateText', {
                  installed: info.plugin.plugin_version,
                  bundled: data.plugin_bundled_version,
                })
              : t('plugin.updateText', {
                  installed: info.plugin.plugin_version,
                  bundled: data.plugin_bundled_version,
                })
          }
          action={
            <Button size='compact-sm' loading={installing} onClick={() => install()}>
              {mod ? t('plugin.mod.update', {}) : t('plugin.update', {})}
            </Button>
          }
          onClose={() => dismiss(variant)}
        />
      );
    }
    return null;
  }

  async function install() {
    setInstalling(true);
    try {
      await api.installPlugin(server);
      addToast(mod ? t('plugin.mod.installed', {}) : t('plugin.installed', {}), 'success');
      client.invalidateQueries({ queryKey: qk(server, 'overview') });
    } catch (e) {
      addToast(httpErrorToHuman(e), 'error');
    } finally {
      setInstalling(false);
    }
  }

  const supported = info.plugin_platform !== 'none';
  if (compact && !supported) return null;
  // a modded server on a Minecraft version the helper mod is not built for
  if (supported && !data.plugin_available) {
    if (compact || closed('no-build')) return null;
    const args = { software: info.software ?? '?', version: info.minecraft_version ?? '?' };
    return (
      <PluginBar
        color='gray'
        title={t('plugin.mod.noBuildTitle', {})}
        text={t('plugin.mod.noBuildShort', args)}
        details={t('plugin.mod.noBuildText', args)}
        action={null}
        onClose={() => dismiss('no-build')}
      />
    );
  }
  const variant = !supported ? 'unsupported' : info.plugin_installed ? 'not-running' : 'install';
  if (closed(variant)) return null;
  const notRunningShort = mod ? t('plugin.mod.installedNotRunningShort', {}) : t('plugin.installedNotRunningShort', {});
  const notRunning = mod ? t('plugin.mod.installedNotRunning', {}) : t('plugin.installedNotRunning', {});
  return (
    <PluginBar
      color={supported ? 'yellow' : 'gray'}
      title={
        supported
          ? mod
            ? t('plugin.mod.bannerTitle', {})
            : t('plugin.bannerTitle', {})
          : t('plugin.unsupportedTitle', {})
      }
      text={
        supported
          ? info.plugin_installed
            ? notRunningShort
            : mod
              ? t('plugin.mod.bannerShort', {})
              : t('plugin.bannerShort', {})
          : t('plugin.unsupportedShort', { software: info.software ?? '?' })
      }
      details={
        supported
          ? info.plugin_installed
            ? notRunning
            : mod
              ? t('plugin.mod.bannerText', {})
              : t('plugin.bannerText', {})
          : t('plugin.unsupportedText', { software: info.software ?? '?' })
      }
      action={
        supported && !info.plugin_installed && can.plugin ? (
          <Button
            size='compact-sm'
            leftSection={<FontAwesomeIcon icon={faPlug} />}
            loading={installing}
            onClick={() => install()}
          >
            {mod ? t('plugin.mod.install', {}) : t('plugin.install', {})}
          </Button>
        ) : null
      }
      onClose={() => dismiss(variant)}
    />
  );
}

/** One slim line on wide screens (title, short text, button, close); wraps on phones. */
function PluginBar({
  color,
  title,
  text,
  details,
  action,
  onClose,
}: {
  color: 'blue' | 'yellow' | 'gray';
  title: string;
  text: string;
  /** the full explanation, as a tooltip */
  details: string;
  action: ReactNode;
  onClose: () => void;
}) {
  const { t } = useExtTranslations();
  return (
    <div className={`mcm-plugin-bar mcm-plugin-bar-${color}`} role='status'>
      <FontAwesomeIcon icon={faPlug} className='mcm-plugin-bar-icon' />
      <Tooltip label={details} multiline w={420} openDelay={300}>
        <div className='mcm-plugin-bar-text'>
          <b>{title}</b> <span>{text}</span>
        </div>
      </Tooltip>
      {action && <div className='mcm-plugin-bar-action'>{action}</div>}
      <CloseButton size='sm' className='mcm-plugin-bar-close' onClick={onClose} aria-label={t('common.close', {})} />
    </div>
  );
}
