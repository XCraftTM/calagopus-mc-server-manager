import { faCube, faMapLocationDot, faPalette, faPeopleGroup } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { lazy, type ReactElement } from 'react';
import { Extension, type ExtensionContext } from 'shared';
import Sidebar from '@/elements/navigation/Sidebar.tsx';
import PackGate from './components/PackGate.tsx';
import SidebarCategory, { isOurLink } from './components/SidebarCategory.tsx';
import { PERMS } from './lib/hooks.ts';
import ConfigurationPage from './pages/ConfigurationPage.tsx';
import { getExtTranslations } from './translations.ts';

// pages are split into their own chunks; the panel renders routes inside <Suspense>
const LazyOverview = lazy(() => import('./pages/OverviewPage.tsx'));
const LazyPlayers = lazy(() => import('./pages/PlayersPage.tsx'));
const LazyPlayer = lazy(() => import('./pages/player/PlayerPage.tsx'));
const LazyMap = lazy(() => import('./pages/MapPage.tsx'));
const LazyPacks = lazy(() => import('./pages/TexturePacksPage.tsx'));
// every page waits for the viewer's texture pack version (it is part of all asset URLs)
const OverviewPage = () => (
  <PackGate>
    <LazyOverview />
  </PackGate>
);
const PlayersPage = () => (
  <PackGate>
    <LazyPlayers />
  </PackGate>
);
const PlayerPage = () => (
  <PackGate>
    <LazyPlayer />
  </PackGate>
);
const MapPage = () => (
  <PackGate>
    <LazyMap />
  </PackGate>
);
const TexturePacksPage = () => (
  <PackGate>
    <LazyPacks />
  </PackGate>
);

class DevXcrafttmMcmanagerExtension extends Extension {
  public cardConfigurationPage: React.FC | null = ConfigurationPage;
  public cardComponent: React.FC | null = null;
  public cardIcon: React.ReactNode = <FontAwesomeIcon icon={faCube} />;

  public initialize(ctx: ExtensionContext): void {
    const tr = () => getExtTranslations();

    ctx.extensionRegistry.enterRoutes((routes) =>
      routes
        .addServerRoute({
          name: () => tr().t('sidebar.overview', {}),
          icon: faCube,
          path: '/minecraft',
          exact: true,
          element: OverviewPage,
          permission: [PERMS.read, PERMS.map, PERMS.plugin],
        })
        .addServerRoute({
          name: () => tr().t('sidebar.players', {}),
          icon: faPeopleGroup,
          path: '/minecraft/players',
          exact: true,
          element: PlayersPage,
          permission: PERMS.read,
          activeMatches: ['/server/:id/minecraft/players/*'],
        })
        // detail page: no name, so it isn't listed in the sidebar
        .addServerRoute({
          name: undefined,
          path: '/minecraft/players/:player',
          element: PlayerPage,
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
          name: () => tr().t('sidebar.texturePacks', {}),
          icon: faPalette,
          path: '/minecraft/texture-packs',
          exact: true,
          element: TexturePacksPage,
          permission: [PERMS.read, PERMS.map, PERMS.plugin],
        }),
    );

    ctx.extensionRegistry.permissionIcons.addServerPermissionIcon('mc-manager', <FontAwesomeIcon icon={faCube} />);
    ctx.extensionRegistry.permissionIcons.addUserPermissionIcon('mc-manager', <FontAwesomeIcon icon={faPalette} />);

    // a "Minecraft" section in the server sidebar (the panel has no categories for server routes)
    Sidebar.Link.addRenderInterceptor((element, props) =>
      isOurLink(props.to)
        ? ((<SidebarCategory to={props.to}>{element}</SidebarCategory>) as unknown as ReactElement<typeof props>)
        : element,
    );
  }
}

export default new DevXcrafttmMcmanagerExtension();
