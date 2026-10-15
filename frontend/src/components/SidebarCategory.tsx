import { faChevronDown, faChevronRight, faCube } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { useQuery } from '@tanstack/react-query';
import type { ReactNode } from 'react';
import { z } from 'zod';
import Divider from '@/elements/layout/Divider.tsx';
import { useUserSetting } from '@/lib/userSettings.ts';
import { useServerCan } from '@/plugins/usePermissions.ts';
import { useServerStore } from '@/stores/server.ts';
import { PACKAGE, packsApi } from '../lib/api.ts';
import { isMinecraftServer, PERMS, useFeatures, useModules } from '../lib/hooks.ts';
import type { ModuleName } from '../lib/types.ts';
import { useExtTranslations } from '../translations.ts';

/** Our sidebar routes, in display order, with the permissions that make them visible. */
export const SIDEBAR_ROUTES = [
  { path: '/minecraft/players', permission: [PERMS.read, PERMS.chat], module: 'players' },
  { path: '/minecraft/map', permission: [PERMS.map], module: 'map' },
  { path: '/minecraft/worlds', permission: [PERMS.settings], module: 'worlds' },
  { path: '/minecraft/content', permission: [PERMS.content], module: 'content' },
  { path: '/minecraft/server-version', permission: [PERMS.settings], module: 'versions' },
  { path: '/minecraft/configs', permission: [PERMS.configs], module: 'configs' },
  {
    path: '/minecraft/settings',
    permission: [PERMS.settings, PERMS.read, PERMS.map, PERMS.plugin],
    module: 'quick_settings',
  },
] as const satisfies readonly { path: string; permission: readonly string[]; module: ModuleName }[];

const COLLAPSED = z.boolean();

export const isOurLink = (to: string | undefined) =>
  !!to && !to.startsWith('/account') && SIDEBAR_ROUTES.some((r) => to.endsWith(r.path));

const ACCOUNT_PATH = '/account/minecraft/texture-packs';
export const isOurAccountLink = (to: string | undefined) => to === ACCOUNT_PATH;

/**
 * The account sidebar has no categories either: our entry gets its own "Minecraft" header. Both
 * disappear when there is nothing to manage (user packs switched off and no panel defaults).
 */
export function AccountCategory({ children }: { children: ReactNode }) {
  const { t } = useExtTranslations();
  const { data } = useQuery({
    queryKey: ['extensions', PACKAGE, 'texture-packs', 'sidebar'],
    queryFn: packsApi.list,
    staleTime: 60_000,
  });
  if (!data || (!data.limits.uploads_allowed && data.defaults.length === 0)) return null;
  return (
    <>
      <Divider
        className='my-2 mcm-sidebar-category'
        label={
          <span className='mcm-sidebar-toggle'>
            <FontAwesomeIcon icon={faCube} />
            <span>{t('sidebar.category', {})}</span>
          </span>
        }
      />
      {children}
    </>
  );
}

/**
 * Wraps each of our sidebar links. The panel has no categories for server routes, so the first
 * visible link also draws a collapsible "Minecraft" section header, and every link hides itself on
 * servers that don't run Minecraft.
 */
export default function SidebarCategory({ to, children }: { to: string; children: ReactNode }) {
  const { t } = useExtTranslations();
  const server = useServerStore((s) => s.server);
  const [collapsed, setCollapsed] = useUserSetting('dev.xcrafttm.mcmanager::sidebar_collapsed', COLLAPSED, false);
  const { data: features } = useFeatures(server?.uuid);
  const mod = useModules();
  const allowed = [
    useServerCan([...SIDEBAR_ROUTES[0].permission], true),
    useServerCan([...SIDEBAR_ROUTES[1].permission], true),
    useServerCan([...SIDEBAR_ROUTES[2].permission], true),
    useServerCan([...SIDEBAR_ROUTES[3].permission], true),
    useServerCan([...SIDEBAR_ROUTES[4].permission], true),
    useServerCan([...SIDEBAR_ROUTES[5].permission], true),
    useServerCan([...SIDEBAR_ROUTES[6].permission], true),
  ];
  const visible = allowed.map((can, i) => can && mod[SIDEBAR_ROUTES[i].module]);

  // the egg-based guess until the panel's answer (with the admin's egg list) arrives
  if (!(features?.served ?? isMinecraftServer(server))) return null;
  const mine = SIDEBAR_ROUTES.findIndex((r) => to.endsWith(r.path));
  if (mine >= 0 && !visible[mine]) return null;
  const first = visible.findIndex(Boolean);
  const header =
    mine === first ? (
      <Divider
        className='my-2 mcm-sidebar-category'
        label={
          <button
            type='button'
            className='mcm-sidebar-toggle'
            onClick={() => setCollapsed(!collapsed)}
            aria-expanded={!collapsed}
          >
            <FontAwesomeIcon icon={faCube} />
            <span>{t('sidebar.category', {})}</span>
            <FontAwesomeIcon icon={collapsed ? faChevronRight : faChevronDown} size='xs' />
          </button>
        }
      />
    ) : null;

  return (
    <>
      {header}
      {!collapsed && children}
    </>
  );
}
