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
import { lazy, type ReactElement } from 'react';
import { Navigate, useParams } from 'react-router';
import { Extension, type ExtensionContext } from 'shared';
import Sidebar from '@/elements/navigation/Sidebar.tsx';
import ModuleGate from './components/ModuleGate.tsx';
import PackGate from './components/PackGate.tsx';
import SidebarCategory, { AccountCategory, isOurAccountLink, isOurLink } from './components/SidebarCategory.tsx';
import { PERMS } from './lib/hooks.ts';
import ConfigurationPage from './pages/ConfigurationPage.tsx';
import { getExtTranslations } from './translations.ts';

// pages are split into their own chunks; the panel renders routes inside <Suspense>
const LazyPlayers = lazy(() => import('./pages/PlayersPage.tsx'));
const LazyMap = lazy(() => import('./pages/MapPage.tsx'));
const LazyWorlds = lazy(() => import('./pages/WorldsPage.tsx'));
const LazySettings = lazy(() => import('./pages/QuickSettingsPage.tsx'));
const LazyContent = lazy(() => import('./pages/ContentPage.tsx'));
const LazyConfigs = lazy(() => import('./pages/ConfigsPage.tsx'));
const LazyVersions = lazy(() => import('./pages/VersionsPage.tsx'));
const LazyPacks = lazy(() => import('./pages/TexturePacksPage.tsx'));
// every server page waits for the viewer's texture pack version (it is part of all asset URLs)
const PlayersPage = () => (
  <ModuleGate module='players'>
    <PackGate>
      <LazyPlayers />
    </PackGate>
  </ModuleGate>
);
const MapPage = () => (
  <ModuleGate module='map'>
    <PackGate>
      <LazyMap />
    </PackGate>
  </ModuleGate>
);
const WorldsPage = () => (
  <ModuleGate module='worlds'>
    <PackGate>
      <LazyWorlds />
    </PackGate>
  </ModuleGate>
);
const QuickSettingsPage = () => (
  <ModuleGate module='quick_settings'>
    <PackGate>
      <LazySettings />
    </PackGate>
  </ModuleGate>
);
const VersionsPage = () => (
  <ModuleGate module='versions'>
    <LazyVersions />
  </ModuleGate>
);
const ConfigsPage = () => (
  <ModuleGate module='configs'>
    <LazyConfigs />
  </ModuleGate>
);
const ContentPage = () => (
  <ModuleGate module='content'>
    <LazyContent />
  </ModuleGate>
);
const TexturePacksPage = () => <LazyPacks />;
/** Old links (overview) land on the players page. */
const ToPlayers = () => {
  const { id } = useParams<{ id: string }>();
  return <Navigate to={`/server/${id}/minecraft/players`} replace />;
};

class DevXcrafttmMcmanagerExtension extends Extension {
  public cardConfigurationPage: React.FC | null = ConfigurationPage;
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
          permission: PERMS.settings,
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
          permission: PERMS.settings,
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
