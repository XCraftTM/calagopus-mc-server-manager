import {
  faArrowUpRightFromSquare,
  faCheck,
  faChevronRight,
  faDownload,
  faGear,
  faMagnifyingGlass,
} from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Button as LinkButton, Text } from '@mantine/core';
import { keepPreviousData, useInfiniteQuery, useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useMemo, useRef, useState } from 'react';
import { useSearchParams } from 'react-router';
import { httpErrorToHuman } from '@/api/axios.ts';
import Button from '@/elements/buttons/Button.tsx';
import Badge from '@/elements/data-display/Badge.tsx';
import Card from '@/elements/data-display/Card.tsx';
import Alert from '@/elements/feedback/Alert.tsx';
import Spinner from '@/elements/feedback/Spinner.tsx';
import Checkbox from '@/elements/input/Checkbox.tsx';
import MultiSelect from '@/elements/input/MultiSelect.tsx';
import Select from '@/elements/input/Select.tsx';
import TextInput from '@/elements/input/TextInput.tsx';
import Group from '@/elements/layout/Group.tsx';
import SegmentedControl from '@/elements/layout/SegmentedControl.tsx';
import Stack from '@/elements/layout/Stack.tsx';
import Tooltip from '@/elements/overlays/Tooltip.tsx';
import { contentApi, qk } from '../../lib/api.ts';
import { relativeTime, useServerUuid } from '../../lib/hooks.ts';
import type { ContentHit, ContentSearchParams, ContentSource, ContentStore, ContentTarget } from '../../lib/types.ts';
import { useExtTranslations } from '../../translations.ts';
import { ContentIcon, compact, StoreBadge, useKind } from './common.tsx';
import { InstalledButton, useInstaller } from './Installer.tsx';
import ProjectModal from './ProjectModal.tsx';

/** Modrinth mixes loaders into a project's categories; they aren't topics. */
const LOADERS = new Set([
  'bukkit',
  'spigot',
  'paper',
  'purpur',
  'folia',
  'velocity',
  'bungeecord',
  'waterfall',
  'sponge',
  'fabric',
  'forge',
  'neoforge',
  'quilt',
  'datapack',
  'geyser',
  'minecraft',
  'pumpkin',
]);

const SORTS = ['relevance', 'downloads', 'follows', 'newest', 'updated', 'rating'] as const;
const PAGE = 20;

function useDebounced<T>(value: T, ms: number) {
  const [v, setV] = useState(value);
  useEffect(() => {
    const id = window.setTimeout(() => setV(value), ms);
    return () => window.clearTimeout(id);
  }, [value, ms]);
  return v;
}

const label = (s: string) => s.replace(/[-_]/g, ' ').replace(/\b\w/g, (c) => c.toUpperCase());

/** Loads a project's page (description, versions) while the pointer rests on its card. */
function usePrefetchProject() {
  const server = useServerUuid();
  const { kind } = useKind();
  const client = useQueryClient();
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  return {
    start: (store: ContentStore, id: string) => {
      window.clearTimeout(timer.current);
      // a short rest, so sweeping over the list doesn't load every project
      timer.current = window.setTimeout(() => {
        void client.prefetchQuery({
          queryKey: qk(server, 'content', 'project', store, kind, id),
          queryFn: () => contentApi.project(server, store, kind, id),
          staleTime: 60_000,
        });
      }, 200);
    },
    stop: () => window.clearTimeout(timer.current),
  };
}

/** Whether the project is made for this server's Minecraft version, when the store says. */
function VersionBadge({ hit }: { hit: ContentHit }) {
  const { t } = useExtTranslations();
  const { minecraft: mc } = useKind();
  if (hit.supports_server === true && mc)
    return (
      <Badge size='xs' color='green' variant='light' leftSection={<FontAwesomeIcon icon={faCheck} />}>
        {mc}
      </Badge>
    );
  if (hit.supports_server === false)
    return (
      <Tooltip label={t('content.notForVersion', { version: mc ?? '?' })}>
        <Badge size='xs' color='red' variant='light'>
          {hit.newest_version ? t('content.upTo', { version: hit.newest_version }) : t('content.unsupported', {})}
        </Badge>
      </Tooltip>
    );
  if (!hit.compatible)
    return (
      <Badge size='xs' color='red' variant='light'>
        {t('content.unsupported', {})}
      </Badge>
    );
  return null;
}

/** One search result: what it is, and Install / Installed right under it. */
function HitCard({
  hit,
  onOpen,
  showStore,
  sources,
  onOpenSource,
}: {
  hit: ContentHit;
  onOpen: () => void;
  showStore?: boolean;
  /** a project found in several stores: every one of them (the installing one first) */
  sources?: ContentSource[];
  onOpenSource?: (s: ContentSource) => void;
}) {
  const { t } = useExtTranslations();
  const { minecraft: mc } = useKind();
  const installer = useInstaller();
  const prefetch = usePrefetchProject();
  const projectId = hit.store === 'hangar' ? hit.slug : hit.id;
  const tags = hit.categories.filter((c) => !LOADERS.has(c.toLowerCase())).slice(0, 3);
  const hasVersion = (hit.supports_server === true && !!mc) || hit.supports_server === false || !hit.compatible;
  return (
    <Card
      withBorder
      padding='sm'
      className='mcm-hit'
      onMouseEnter={() => prefetch.start(hit.store, projectId)}
      onMouseLeave={prefetch.stop}
    >
      <Group wrap='nowrap' align='stretch' gap='sm' className='mcm-hit-body'>
        <button type='button' className='mcm-hit-icon' onClick={onOpen} aria-label={hit.title}>
          <ContentIcon url={hit.icon_url} size={52} />
        </button>
        <Stack gap={4} className='min-w-0 flex-1 mcm-hit-main'>
          <Group gap={6} wrap='wrap'>
            <button type='button' className='mcm-hit-title' onClick={onOpen}>
              {hit.title}
            </button>
            {hit.author && (
              <Text size='xs' c='dimmed'>
                {t('content.by', { author: hit.author })}
              </Text>
            )}
            {showStore && <StoreBadge store={hit.store} />}
          </Group>
          {sources && (
            <Group gap={4} wrap='wrap'>
              {sources.map((s, i) => (
                <Tooltip
                  key={s.store}
                  label={
                    i === 0 ? t('content.installsFrom', {}) : t('content.alsoIn', { downloads: compact(s.downloads) })
                  }
                >
                  <button
                    type='button'
                    className={`mcm-source ${i === 0 ? 'mcm-source-main' : ''}`}
                    onClick={() => onOpenSource?.(s)}
                  >
                    <StoreBadge store={s.store} />
                  </button>
                </Tooltip>
              ))}
            </Group>
          )}
          <Text size='sm' c='dimmed' lineClamp={2} className='mcm-hit-desc'>
            {hit.description}
          </Text>
          <Group gap={6} wrap='wrap'>
            <Text size='xs' c='dimmed'>
              <FontAwesomeIcon icon={faDownload} /> {compact(hit.downloads)}
            </Text>
            {hit.updated && (
              <Text size='xs' c='dimmed'>
                {t('content.updatedAgo', { time: relativeTime(Date.parse(hit.updated)) })}
              </Text>
            )}
            {hit.price && (
              <Badge size='xs' color='yellow' variant='light'>
                {hit.price}
              </Badge>
            )}
          </Group>
          {(tags.length > 0 || hasVersion) && (
            <Group gap={4} wrap='wrap'>
              {tags.map((c) => (
                <Badge key={c} size='xs' variant='default'>
                  {label(c)}
                </Badge>
              ))}
              <VersionBadge hit={hit} />
            </Group>
          )}
          <Group gap='xs' className='mcm-hit-actions'>
            {hit.installed ? (
              <InstalledButton installed={hit.installed} title={hit.title} />
            ) : hit.downloadable ? (
              <Button
                size='xs'
                leftSection={<FontAwesomeIcon icon={faDownload} />}
                loading={installer.busy.has(projectId)}
                disabled={!hit.compatible}
                onClick={() => void installer.install({ store: hit.store, project_id: projectId, title: hit.title })}
              >
                {t('content.install', {})}
              </Button>
            ) : (
              <LinkButton
                size='xs'
                variant='default'
                component='a'
                href={hit.url}
                target='_blank'
                rel='noreferrer'
                leftSection={<FontAwesomeIcon icon={faArrowUpRightFromSquare} />}
              >
                {t('content.notDownloadable', {})}
              </LinkButton>
            )}
            {hit.installed && !hit.installed.enabled && (
              <Badge color='gray' variant='light'>
                {t('content.disabledBadge', {})}
              </Badge>
            )}
            <Button size='xs' variant='subtle' onClick={onOpen}>
              {t('content.versions', {})}
            </Button>
          </Group>
        </Stack>
      </Group>
    </Card>
  );
}

interface Filters {
  categories: string[];
  loaders: string[] | null;
  version: string | null;
  environments: string[];
  openSource: boolean;
  hideInstalled: boolean;
  showUnsupported: boolean;
  /** SpigotMC */
  inDescription: boolean;
  tested: boolean;
  premium: boolean;
  /** Pumpkin Market */
  freeOnly: boolean;
}

const NO_FILTERS: Filters = {
  categories: [],
  loaders: null,
  version: null,
  environments: [],
  openSource: false,
  hideInstalled: false,
  showUnsupported: false,
  inDescription: false,
  tested: false,
  premium: false,
  freeOnly: false,
};

/** Filter panel; what it offers depends on the store (Modrinth has the most). */
function FilterPanel({
  store,
  target,
  filters,
  onChange,
}: {
  store: ContentStore;
  target: ContentTarget;
  filters: Filters;
  onChange: (f: Filters) => void;
}) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const { kind, target: kt } = useKind();
  const { data } = useQuery({
    queryKey: qk(server, 'content', 'filters', store, kind),
    queryFn: () => contentApi.filters(server, store, kind),
    staleTime: 3600_000,
    enabled: true,
  });
  const set = (patch: Partial<Filters>) => onChange({ ...filters, ...patch });
  const toggle = (list: string[], v: string) => (list.includes(v) ? list.filter((x) => x !== v) : [...list, v]);
  const loaders = filters.loaders ?? kt.loaders;
  const categories = (data?.categories ?? []).filter((c) => store !== 'modrinth' || c.header === 'categories');

  return (
    <Stack gap='md' className='mcm-filters'>
      <Group justify='space-between'>
        <Text fw={600}>{t('content.filters.title', {})}</Text>
        <Button size='compact-xs' variant='subtle' onClick={() => onChange(NO_FILTERS)}>
          {t('content.filters.clear', {})}
        </Button>
      </Group>
      <Stack gap={6}>
        <Checkbox
          label={t('content.filters.hideInstalled', {})}
          checked={filters.hideInstalled}
          onChange={(e) => set({ hideInstalled: e.currentTarget.checked })}
        />
        {store !== 'spigot' && store !== 'pumpkin' && (
          <Checkbox
            label={t('content.filters.showUnsupported', {})}
            checked={filters.showUnsupported}
            onChange={(e) => set({ showUnsupported: e.currentTarget.checked })}
          />
        )}
        {store === 'pumpkin' && (
          <Checkbox
            label={t('content.filters.freeOnly', {})}
            checked={filters.freeOnly}
            onChange={(e) => set({ freeOnly: e.currentTarget.checked })}
          />
        )}
        {store === 'spigot' && target.minecraft_version && (
          <Checkbox
            label={t('content.filters.tested', {
              version: target.minecraft_version.split('.').slice(0, 2).join('.'),
            })}
            checked={filters.tested}
            onChange={(e) => set({ tested: e.currentTarget.checked })}
          />
        )}
        {store === 'spigot' && (
          <Checkbox
            label={t('content.filters.premium', {})}
            checked={filters.premium}
            onChange={(e) => set({ premium: e.currentTarget.checked })}
          />
        )}
        {store === 'modrinth' && (
          <Checkbox
            label={t('content.filters.openSource', {})}
            checked={filters.openSource}
            onChange={(e) => set({ openSource: e.currentTarget.checked })}
          />
        )}
      </Stack>

      {/* client/server side only means something for mods: plugins and datapacks always run on the server */}
      {store === 'modrinth' && (kind === 'mod' || kind === 'modpack') && (
        <Stack gap={6}>
          <Text size='sm' fw={600}>
            {t('content.filters.environment', {})}
          </Text>
          {(['client', 'server'] as const).map((env) => (
            <Checkbox
              key={env}
              label={t(`content.filters.${env}`, {})}
              checked={filters.environments.includes(env)}
              onChange={() => set({ environments: toggle(filters.environments, env) })}
            />
          ))}
        </Stack>
      )}

      {/* the same dropdowns for every store; Modrinth can combine several categories and loaders */}
      {store === 'modrinth' && categories.length > 0 && (
        <MultiSelect
          label={t('content.filters.categories', {})}
          placeholder={filters.categories.length ? undefined : t('content.filters.anyCategory', {})}
          searchable
          clearable
          value={filters.categories}
          onChange={(v) => set({ categories: v })}
          data={categories.map((c) => ({ value: c.name, label: label(c.name) }))}
        />
      )}

      {(store === 'hangar' || store === 'curseforge' || store === 'pumpkin') && categories.length > 0 && (
        <Select
          label={t('content.filters.category', {})}
          clearable
          placeholder={t('content.filters.anyCategory', {})}
          value={filters.categories[0] ?? null}
          onChange={(v) => set({ categories: v ? [v] : [] })}
          data={categories.map((c) => ({ value: c.id !== undefined ? String(c.id) : c.name, label: label(c.name) }))}
        />
      )}

      {store === 'spigot' && categories.length > 0 && (
        <Select
          label={t('content.filters.category', {})}
          clearable
          searchable
          placeholder={t('content.filters.anyCategory', {})}
          value={filters.categories[0] ?? null}
          onChange={(v) => set({ categories: v ? [v] : [] })}
          data={[...new Set(categories.map((c) => c.header ?? ''))].map((group) => ({
            group,
            items: categories
              .filter((c) => (c.header ?? '') === group)
              .map((c) => ({
                value: String(c.id),
                label: c.name === group ? t('content.filters.general', {}) : c.name,
              })),
          }))}
        />
      )}

      {store === 'modrinth' && !filters.showUnsupported && (
        <>
          <Select
            label={t('content.filters.gameVersion', {})}
            searchable
            value={filters.version ?? target.minecraft_version ?? null}
            onChange={(v) => set({ version: v })}
            data={(data?.game_versions ?? []).slice(0, 300)}
          />
          {kind !== 'datapack' && (
            <MultiSelect
              label={t('content.filters.loaders', {})}
              placeholder={undefined}
              searchable
              value={loaders}
              onChange={(v) => set({ loaders: v.length ? v : null })}
              data={(data?.loaders ?? kt.loaders).map((l) => ({ value: l, label: label(l) }))}
            />
          )}
        </>
      )}

      {store === 'spigot' && (
        <>
          <Stack gap={6}>
            <Text size='sm' fw={600}>
              {t('content.filters.searchIn', {})}
            </Text>
            <SegmentedControl
              size='xs'
              value={filters.inDescription ? 'tag' : 'name'}
              onChange={(v) => set({ inDescription: v === 'tag' })}
              data={[
                { value: 'name', label: t('content.filters.name', {}) },
                { value: 'tag', label: t('content.filters.description', {}) },
              ]}
            />
          </Stack>
          <Text size='xs' c='dimmed'>
            {t('content.filters.spigotHint', {})}
          </Text>
        </>
      )}
    </Stack>
  );
}

function searchParams(
  store: ContentStore,
  kind: ContentSearchParams['kind'],
  query: string,
  sort: string,
  f: Filters,
  offset: number,
  limit: number,
): ContentSearchParams {
  return {
    store,
    kind,
    query,
    sort,
    offset,
    limit,
    categories: f.categories.join(','),
    loaders: f.loaders?.join(',') ?? '',
    version: f.version ?? '',
    environments: kind === 'mod' || kind === 'modpack' ? f.environments.join(',') : '',
    open_source: f.openSource,
    show_unsupported: f.showUnsupported,
    hide_installed: f.hideInstalled,
    in_description: f.inDescription,
    tested: f.tested,
    premium: f.premium,
    free_only: f.freeOnly,
  };
}

/** How many columns a CSS grid currently lays out (its template follows the width). */
function useGridColumns() {
  const ref = useRef<HTMLDivElement>(null);
  const [columns, setColumns] = useState(1);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const update = () => setColumns(Math.max(1, getComputedStyle(el).gridTemplateColumns.split(' ').length));
    update();
    const observer = new ResizeObserver(update);
    observer.observe(el);
    return () => observer.disconnect();
  });
  return [ref, columns] as const;
}

/** A project to open in the project window: Hangar knows projects by slug. */
interface OpenRef {
  store: ContentStore;
  id: string;
}
const refOf = (h: { store: ContentStore; id: string; slug: string }): OpenRef => ({
  store: h.store,
  id: h.store === 'hangar' ? h.slug : h.id,
});

/** Rows of results before "Show all" in the search across every store. */
const ALL_ROWS = 3;

/** One search across every store: a card per project, with the stores that have it as chips. */
function AllStores({
  query,
  sort,
  hasKey,
  onShowAll,
  onOpen,
  onSettings,
}: {
  query: string;
  sort: string;
  hasKey: boolean;
  onShowAll: (store: ContentStore) => void;
  onOpen: (ref: OpenRef) => void;
  onSettings: () => void;
}) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const { kind, target: kt } = useKind();
  const [all, setAll] = useState(false);
  useEffect(() => setAll(false), [query, sort, kind]);
  const params = { kind, query, sort };
  const { data, isLoading, error, isFetching } = useQuery({
    queryKey: qk(server, 'content', 'search-all', params),
    queryFn: ({ signal }) => contentApi.searchAll(server, params, signal),
    placeholderData: keepPreviousData,
    staleTime: 60_000,
  });
  const [grid, columns] = useGridColumns();
  // full rows only: a single card alone on the last row looked unfinished
  const shown = all ? Infinity : Math.max(ALL_ROWS, Math.ceil(9 / columns)) * columns;
  const needsKey = kt.stores.includes('curseforge') && !hasKey;
  const failed = data?.stores.filter((s) => s.error && !(s.store === 'curseforge' && needsKey)) ?? [];

  if (isLoading) return <Spinner.Centered />;
  if (error) return <Alert color='red'>{t('content.loadFailed', { error: httpErrorToHuman(error) })}</Alert>;
  return (
    <Stack gap='sm'>
      <Group gap='xs' wrap='wrap'>
        {data?.stores
          .filter((s) => !s.error)
          .map((s) => (
            <Button
              key={s.store}
              size='compact-sm'
              variant='default'
              rightSection={<FontAwesomeIcon icon={faChevronRight} />}
              onClick={() => onShowAll(s.store)}
            >
              <Group gap={6} wrap='nowrap'>
                <StoreBadge store={s.store} />
                <Text size='sm' c='dimmed'>
                  {t('content.results', { count: compact(s.total) })}
                </Text>
              </Group>
            </Button>
          ))}
      </Group>
      {needsKey && (
        <Alert color='gray'>
          <Group gap='sm'>
            <Text size='sm'>{t('content.needsKey', {})}</Text>
            <Button size='xs' variant='default' leftSection={<FontAwesomeIcon icon={faGear} />} onClick={onSettings}>
              {t('content.openSettings', {})}
            </Button>
          </Group>
        </Alert>
      )}
      {failed.map((s) => (
        <Text key={s.store} size='xs' c='red'>
          {`${t(`content.stores.${s.store}`, {})}: ${s.error}`}
        </Text>
      ))}
      {data?.hits.length ? (
        <>
          <div className={`mcm-hits ${isFetching ? 'mcm-fetching' : ''}`} ref={grid}>
            {data.hits.slice(0, shown).map((h) => (
              <HitCard
                key={`${h.store}-${h.id}`}
                hit={h}
                sources={h.sources}
                onOpen={() => onOpen(refOf(h))}
                onOpenSource={(s) => onOpen(refOf(s))}
              />
            ))}
          </div>
          {data.hits.length > shown && (
            <Button className='w-fit!' variant='default' onClick={() => setAll(true)}>
              {t('content.showMore', { count: String(data.hits.length) })}
            </Button>
          )}
        </>
      ) : (
        <Text size='sm' c='dimmed'>
          {t('content.noResults', {})}
        </Text>
      )}
    </Stack>
  );
}

/** Search across the stores (grouped by store) or within one store with its filters. */
export default function Browse({ target, onSettings }: { target: ContentTarget; onSettings: () => void }) {
  const { t } = useExtTranslations();
  const server = useServerUuid();
  const { kind, target: kt } = useKind();
  const [params, setParams] = useSearchParams();
  const storeParam = params.get('store');
  const store: ContentStore | 'all' =
    kt.stores.length === 1
      ? kt.stores[0]
      : kt.stores.includes(storeParam as ContentStore)
        ? (storeParam as ContentStore)
        : 'all';
  const [text, setText] = useState(params.get('q') ?? '');
  const query = useDebounced(text.trim(), 350);
  const [sort, setSort] = useState<string>('relevance');
  const [filters, setFilters] = useState<Filters>(NO_FILTERS);
  const [open, setOpen] = useState<OpenRef | null>(null);

  const setStore = (s: string) =>
    setParams(
      (p) => {
        if (s === 'all') p.delete('store');
        else p.set('store', s);
        return p;
      },
      { replace: true },
    );
  useEffect(() => {
    setParams(
      (p) => {
        if (query) p.set('q', query);
        else p.delete('q');
        return p;
      },
      { replace: true },
    );
  }, [query]);
  useEffect(() => {
    setFilters(NO_FILTERS);
  }, [store, kind]);
  // rating is a SpigotMC sort; Pumpkin Market has no follower count
  useEffect(() => {
    if ((store !== 'spigot' && sort === 'rating') || (store === 'pumpkin' && sort === 'follows')) setSort('relevance');
  }, [store, sort]);

  const single = store !== 'all' && (store !== 'curseforge' || target.curseforge);
  const search = useMemo(
    () => (single ? searchParams(store as ContentStore, kind, query, sort, filters, 0, PAGE) : null),
    [single, store, kind, query, sort, filters],
  );
  // pages load as the end of the list scrolls into view
  const results = useInfiniteQuery({
    queryKey: qk(server, 'content', 'search', search),
    queryFn: ({ pageParam, signal }) => contentApi.search(server, { ...search!, offset: pageParam }, signal),
    initialPageParam: 0,
    // by pages asked for, not hits shown: hiding installed projects leaves pages shorter
    getNextPageParam: (last, all) => (all.length * PAGE < last.total ? all.length * PAGE : undefined),
    enabled: !!search,
    placeholderData: keepPreviousData,
    staleTime: 60_000,
  });
  const hits = useMemo(() => {
    const seen = new Set<string>();
    // a store's ranking can shift between pages: each project once
    return (results.data?.pages ?? []).flatMap((p) => p.hits).filter((h) => !seen.has(h.id) && !!seen.add(h.id));
  }, [results.data]);
  const total = results.data?.pages[0]?.total ?? 0;
  const sentinel = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const el = sentinel.current;
    // after a failed page the list waits for "try again": the end of the list staying in view would
    // otherwise ask the store again and again
    if (!el || !results.hasNextPage || results.isFetchNextPageError) return;
    const observer = new IntersectionObserver(
      ([e]) => {
        if (e.isIntersecting && !results.isFetchingNextPage) void results.fetchNextPage();
      },
      { rootMargin: '400px' },
    );
    observer.observe(el);
    return () => observer.disconnect();
  }, [
    results.hasNextPage,
    results.isFetchingNextPage,
    results.isFetchNextPageError,
    results.fetchNextPage,
    hits.length,
  ]);

  return (
    <Stack>
      <Group gap='sm' wrap='wrap' align='flex-end'>
        <TextInput
          className='flex-1 min-w-[220px]'
          leftSection={<FontAwesomeIcon icon={faMagnifyingGlass} />}
          placeholder={
            store === 'all'
              ? t('content.searchAll', {})
              : t('content.searchPlaceholder', { kind: t(`content.kinds.${kind}`, {}).toLowerCase() })
          }
          value={text}
          onChange={(e) => setText(e.currentTarget.value)}
        />
        <Select
          className='w-[180px]'
          value={sort}
          onChange={(v) => v && setSort(v)}
          data={SORTS.filter(
            (s) => (s !== 'rating' || store === 'spigot') && (s !== 'follows' || store !== 'pumpkin'),
          ).map((s) => ({
            value: s,
            label: t(`content.sorts.${s}`, {}),
          }))}
        />
      </Group>
      {kt.stores.length > 1 && (
        <SegmentedControl
          className='mcm-store-switch'
          value={store}
          onChange={setStore}
          data={[
            { value: 'all', label: t('content.stores.all', {}) },
            ...kt.stores.map((s) => ({ value: s, label: t(`content.stores.${s}`, {}) })),
          ]}
        />
      )}

      {store === 'all' ? (
        <AllStores
          query={query}
          sort={sort}
          hasKey={target.curseforge}
          onShowAll={setStore}
          onOpen={setOpen}
          onSettings={onSettings}
        />
      ) : !single ? (
        <Alert color='gray'>
          <Group gap='sm'>
            <Text size='sm'>{t('content.needsKey', {})}</Text>
            <Button size='xs' variant='default' leftSection={<FontAwesomeIcon icon={faGear} />} onClick={onSettings}>
              {t('content.openSettings', {})}
            </Button>
          </Group>
        </Alert>
      ) : (
        <div className='mcm-browse'>
          <Card withBorder padding='md' className='mcm-browse-filters'>
            <FilterPanel store={store as ContentStore} target={target} filters={filters} onChange={setFilters} />
          </Card>
          <Stack gap='sm' className='min-w-0'>
            {results.isLoading ? (
              <Spinner.Centered />
            ) : results.error && !hits.length ? (
              <Alert color='red'>{t('content.loadFailed', { error: httpErrorToHuman(results.error) })}</Alert>
            ) : hits.length ? (
              <>
                <Text size='sm' c='dimmed'>
                  {t('content.results', { count: compact(total) })}
                </Text>
                <div className={`mcm-hits ${results.isFetching && !results.isFetchingNextPage ? 'mcm-fetching' : ''}`}>
                  {hits.map((h) => (
                    <HitCard key={h.id} hit={h} onOpen={() => setOpen(refOf(h))} />
                  ))}
                </div>
                <div ref={sentinel} />
                {results.isFetchingNextPage && <Spinner.Centered />}
                {results.isFetchNextPageError && !results.isFetchingNextPage && (
                  <Alert color='red'>
                    <Group gap='sm' justify='space-between'>
                      <Text size='sm'>{t('content.loadFailed', { error: httpErrorToHuman(results.error) })}</Text>
                      <Button size='xs' variant='default' onClick={() => void results.fetchNextPage()}>
                        {t('content.loadMoreFailed', {})}
                      </Button>
                    </Group>
                  </Alert>
                )}
              </>
            ) : (
              <Text size='sm' c='dimmed'>
                {t('content.noResults', {})}
              </Text>
            )}
          </Stack>
        </div>
      )}
      {open && <ProjectModal store={open.store} id={open.id} onClose={() => setOpen(null)} />}
    </Stack>
  );
}
