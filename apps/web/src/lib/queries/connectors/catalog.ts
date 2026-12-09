import { debouncedDependent } from '@core/util/debounce';
import { throwOnErr } from '@core/util/result';
import { queryReadyGate } from '@queries/gate';
import { cognitionApiServiceClient } from '@service-cognition/client';
import type {
  CatalogApp,
  CatalogPage,
} from '@service-cognition/generated/schemas';
import {
  type InfiniteData,
  infiniteQueryOptions,
  queryOptions,
  useInfiniteQuery,
  useQuery,
} from '@tanstack/solid-query';
import { type Accessor, createSignal } from 'solid-js';
import { connectorKeys } from './keys';

/** How long typing settles before the catalog is re-queried. */
const SEARCH_DEBOUNCE_MS = 250;

// Serve the previous search's results (or nothing) instead of suspending:
// first load must not block a page on the directory, and keystrokes must not
// blank the list while refetching.
function catalogPlaceholder(
  previous: InfiniteData<CatalogPage, string | undefined> | undefined
) {
  return previous ?? { pages: [], pageParams: [] };
}

async function fetchCatalogPage(search: string, cursor: string | undefined) {
  return await throwOnErr(
    async () =>
      await cognitionApiServiceClient.browseConnectorCatalog({
        search: search || undefined,
        cursor,
      })
  );
}

function nextCatalogCursor(page: CatalogPage) {
  return page.nextCursor ?? undefined;
}

// Cached callbacks only close over the trimmed search string.
function connectorCatalogQueryOptions(search: string) {
  return infiniteQueryOptions({
    queryKey: connectorKeys.catalog(search).queryKey,
    queryFn: async ({ pageParam }: { pageParam: string | undefined }) =>
      await fetchCatalogPage(search, pageParam),
    initialPageParam: undefined as string | undefined,
    getNextPageParam: nextCatalogCursor,
    staleTime: 5 * 60 * 1000,
    placeholderData: catalogPlaceholder,
  });
}

/** Browse or search the apps the user can connect, most popular first. */
function useConnectorCatalogQuery(search: () => string) {
  return useInfiniteQuery(() => connectorCatalogQueryOptions(search().trim()));
}

/** Catalog pages read for app metadata, at most: a bound on a runaway cursor. */
const CATALOG_PAGES_MAX = 40;

/**
 * Every catalog app by slug, page by page: connected apps carry only a slug,
 * so their logo and categories come from here.
 */
async function fetchCatalogApps() {
  const apps = new Map<string, CatalogApp>();
  let cursor: string | undefined;
  for (let page = 0; page < CATALOG_PAGES_MAX; page++) {
    const result = await throwOnErr(
      async () =>
        await cognitionApiServiceClient.browseConnectorCatalog({
          limit: 50,
          cursor,
        })
    );
    for (const app of result.apps) apps.set(app.slug, app);
    cursor = nextCatalogCursor(result);
    if (!cursor) break;
  }
  return apps;
}

function connectorCatalogAppsQueryOptions() {
  return queryOptions({
    queryKey: connectorKeys.catalogApps.queryKey,
    queryFn: fetchCatalogApps,
    staleTime: 5 * 60 * 1000,
  });
}

/**
 * Every catalog app by slug, from every catalog page: connectors carry only
 * a slug, so a connected app's logo and categories come from here. An app
 * the catalog doesn't list keeps its fallback icon and categories.
 */
export function useConnectorCatalogAppsQuery() {
  return useQuery(connectorCatalogAppsQueryOptions);
}

/**
 * Debounced search over the connector catalog, shared by every surface that
 * offers apps to connect. Holds the query and the input/committed search
 * split; the caller owns presentation. `exclude` drops apps the surface has
 * already accounted for, by slug.
 */
export function createConnectorCatalogSearch(
  exclude: Accessor<ReadonlySet<string>>
) {
  const [searchInput, setSearchInput] = createSignal('');
  const onSearchInput = (value: string) => setSearchInput(value);
  const search = debouncedDependent(searchInput, SEARCH_DEBOUNCE_MS);

  const query = useConnectorCatalogQuery(search);

  const entries = (): CatalogApp[] => {
    if (!queryReadyGate(query)) return [];
    return (query.data?.pages ?? [])
      .flatMap((page) => page.apps)
      .filter((app) => !exclude().has(app.slug));
  };

  /**
   * Whether the server left some apps out because part of the catalog can't
   * be read just now (the connector service is unreachable); the apps it did
   * list still stand.
   */
  const incomplete = (): boolean =>
    queryReadyGate(query) &&
    (query.data?.pages ?? []).some((page) => page.incomplete);

  return { searchInput, onSearchInput, search, query, entries, incomplete };
}

export type ConnectorCatalogSearch = ReturnType<
  typeof createConnectorCatalogSearch
>;
