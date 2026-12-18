import {
  faCodeBranch,
  faCube,
  faEarthEurope,
  faFileCode,
  faMapLocationDot,
  faPalette,
  faPeopleGroup,
  faPuzzlePiece,
  faSliders,
} from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { useQueryClient } from '@tanstack/react-query';
import { lazy, type ReactElement, useState } from 'react';
import { Navigate, useParams } from 'react-router';
import { Extension, type ExtensionContext } from 'shared';
import Sidebar from '@/elements/navigation/Sidebar.tsx';
import ErrorBoundary from './components/ErrorBoundary.tsx';
import ModuleGate from './components/ModuleGate.tsx';
import PackGate from './components/PackGate.tsx';
import SidebarCategory, { AccountCategory, isOurAccountLink, isOurLink } from './components/SidebarCategory.tsx';
import { packsApi, qk } from './lib/api.ts';
import { PERMS } from './lib/hooks.ts';
import type { ModuleName } from './lib/types.ts';
import ConfigurationPage from './pages/ConfigurationPage.tsx';
import { getExtTranslations } from './translations.ts';

// pages are split into their own chunks; the panel renders routes inside <Suspense>
type PageModule = Promise<{ default: React.ComponentType }>;

/**
 * A server page: the module check, the viewer's texture packs (part of every asset URL) and the
 * page's own code are fetched at the same time, not one after another.
 */
function serverPage(module: ModuleName, load: () => PageModule, packs: boolean) {
  const Lazy = lazy(load);
  return function Page() {
    const client = useQueryClient();
    useState(() => {
      void load();
      if (packs) void client.prefetchQuery({ queryKey: qk('texture-packs'), queryFn: () => packsApi.list(), retry: 0 });
      return null;
    });
    return (
      <ErrorBoundary>
        <ModuleGate module={module}>
          {packs ? (
            <PackGate>
              <Lazy />
            </PackGate>
          ) : (
            <Lazy />
          )}
        </ModuleGate>
      </ErrorBoundary>
    );
  };
}

const PlayersPage = serverPage('players', () => import('./pages/PlayersPage.tsx'), true);
const MapPage = serverPage('map', () => import('./pages/MapPage.tsx'), true);
const WorldsPage = serverPage('worlds', () => import('./pages/WorldsPage.tsx'), true);
const QuickSettingsPage = serverPage('quick_settings', () => import('./pages/QuickSettingsPage.tsx'), true);
const VersionsPage = serverPage('versions', () => import('./pages/VersionsPage.tsx'), false);
const ConfigsPage = serverPage('configs', () => import('./pages/ConfigsPage.tsx'), false);
const ContentPage = serverPage('content', () => import('./pages/ContentPage.tsx'), false);
const LazyPacks = lazy(() => import('./pages/TexturePacksPage.tsx'));
const TexturePacksPage = () => (
  <ErrorBoundary>
    <LazyPacks />
  </ErrorBoundary>
);
const SafeConfigurationPage: React.FC = () => (
  <ErrorBoundary>
    <ConfigurationPage />
  </ErrorBoundary>
);
/** Old links (overview) land on the players page. */
const ToPlayers = () => {
  const { id } = useParams<{ id: string }>();
  return <Navigate to={`/server/${id}/minecraft/players`} replace />;
};

class DevXcrafttmMcmanagerExtension extends Extension {
  public cardConfigurationPage: React.FC | null = SafeConfigurationPage;
  public cardComponent: React.FC | null = null;
  public cardIcon: React.ReactNode = <FontAwesomeIcon icon={faCube} />;

  public initialize(ctx: ExtensionContext): void {
    const tr = () => getExtTranslations();

    ctx.extensionRegistry.enterRoutes((routes) =>
      routes
        .addServerRoute({
          name: () => tr().t('sidebar.players', {}),
          icon: faPeopleGroup,
          path: '/minecraft/players',
          exact: true,
          element: PlayersPage,
          permission: [PERMS.read, PERMS.chat],
          activeMatches: ['/server/:id/minecraft/players/*'],
        })
        // detail page: no name, so it isn't listed in the sidebar
        .addServerRoute({
          name: undefined,
          path: '/minecraft/players/:player',
          element: PlayersPage,
          permission: PERMS.read,
        })
        .addServerRoute({
          name: () => tr().t('sidebar.map', {}),
          icon: faMapLocationDot,
          path: '/minecraft/map',
          exact: true,
          element: MapPage,
          permission: PERMS.map,
        })
        .addServerRoute({
          name: () => tr().t('sidebar.worlds', {}),
          icon: faEarthEurope,
          path: '/minecraft/worlds',
          exact: true,
          element: WorldsPage,
          permission: PERMS.worlds,
        })
        .addServerRoute({
          name: () => tr().t('sidebar.content', {}),
          icon: faPuzzlePiece,
          path: '/minecraft/content',
          exact: true,
          element: ContentPage,
          permission: PERMS.content,
        })
        .addServerRoute({
          name: () => tr().t('sidebar.versions', {}),
          icon: faCodeBranch,
          path: '/minecraft/server-version',
          exact: true,
          element: VersionsPage,
          permission: PERMS.versions,
        })
        .addServerRoute({
          name: () => tr().t('sidebar.configs', {}),
          icon: faFileCode,
          path: '/minecraft/configs',
          exact: true,
          element: ConfigsPage,
          permission: PERMS.configs,
        })
        .addServerRoute({
          name: () => tr().t('sidebar.settings', {}),
          icon: faSliders,
          path: '/minecraft/settings',
          exact: true,
          element: QuickSettingsPage,
          permission: [PERMS.settings, PERMS.read, PERMS.map, PERMS.plugin],
        })
        .addServerRoute({ name: undefined, path: '/minecraft', exact: true, element: () => <ToPlayers /> })
        .addServerRoute({
          name: undefined,
          path: '/minecraft/texture-packs',
          exact: true,
          element: () => <Navigate to='/account/minecraft/texture-packs' replace />,
        })
        // per user, in the account settings (with its own "Minecraft" header in the sidebar)
        .addAccountRoute({
          name: () => tr().t('sidebar.texturePacks', {}),
          icon: faPalette,
          path: '/minecraft/texture-packs',
          exact: true,
          element: TexturePacksPage,
        }),
    );

    ctx.extensionRegistry.permissionIcons.addServerPermissionIcon('mc-manager', <FontAwesomeIcon icon={faCube} />);
    ctx.extensionRegistry.permissionIcons.addUserPermissionIcon('mc-manager', <FontAwesomeIcon icon={faPalette} />);

    // a "Minecraft" section in the server sidebar (the panel has no categories for server routes)
    Sidebar.Link.addRenderInterceptor((element, props) =>
      isOurLink(props.to)
        ? ((<SidebarCategory to={props.to}>{element}</SidebarCategory>) as unknown as ReactElement<typeof props>)
        : isOurAccountLink(props.to)
          ? ((<AccountCategory>{element}</AccountCategory>) as unknown as ReactElement<typeof props>)
          : element,
    );
  }
}

export default new DevXcrafttmMcmanagerExtension();
