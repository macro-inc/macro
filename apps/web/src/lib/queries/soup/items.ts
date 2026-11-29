import type { EntityData } from '@entity';
import type { GroupByField, GroupMeta } from '@queries/soup/grouped/types';
import type { SoupApiItem } from '@service-storage/generated/schemas';
import type { ApiEntityFilterAst } from '@service-storage/generated/schemas/apiEntityFilterAst';
import type { EntityFilters } from '@service-storage/generated/schemas/entityFilters';
import type { Params } from '@service-storage/generated/schemas/params';
import type { PostSoupAstRequestAllOf } from '@service-storage/generated/schemas/postSoupAstRequestAllOf';
import type { PostSoupRequest } from '@service-storage/generated/schemas/postSoupRequest';
import type { StaleTime } from '@tanstack/solid-query';
import { type Accessor, createMemo, onCleanup } from 'solid-js';
import type { QueryRevalidation } from '../../graphql-cache/exchange/optimistic';
import { registerActiveGraphqlSoupQuery } from './graphql/active-queries';
import type { PredicateQueryStatus } from './graphql/create-predicate-query';
import type { SoupProjection } from './graphql/create-soup-live-query';
import type { SoupEntityRef } from './graphql/entity-input';
import { createGraphqlGroupedSoupAstItemsQuery } from './graphql/grouped-items';
import { createGraphqlSoupAstItemsQuery } from './graphql/items';
import {
  reportUntranslatableSoupList,
  untranslatableSoupList,
} from './graphql/untranslatable';
export type SoupParams = Params;

export type SoupBody = Omit<PostSoupRequest, keyof SoupParams>;

export type SoupItemsQueryFilters = EntityFilters;

export type SoupAstParams = Params;

export type SoupAstBody = ApiEntityFilterAst & PostSoupAstRequestAllOf;

export type SoupAstItemsQueryArgs = {
  params: SoupAstParams;
  body: SoupAstBody;
  groupBy?: GroupByField;
};

export type SoupApiItemFilter = (item: SoupApiItem) => boolean;

/** A Soup view's membership test for a mapped row, on GraphQL views. */
export type SoupEntityFilter = (entity: EntityData) => boolean;

export interface SoupItemsQueryOptions {
  networkPaused?: boolean;
  keepPreviousData?: boolean;
  enabled?: boolean;
  staleTime?: StaleTime;
  /** Channel navigation reads bounded unread evidence, not notification history. */
  graphqlProjection?: SoupProjection;
  /** Known entity identities for cache-first lookups. */
  graphqlCacheFirstEntities?: readonly SoupEntityRef[];
  /** Seed mixed lists from indexed non-email members; keep the full server query. */
  graphqlLocalReconciliation?: 'without-email';
  meta?: {
    groupBy?: GroupByField;
    groupKey?: string;
    itemFilter?: (item: SoupApiItem) => boolean;
    /** Gates optimistic cache inserts only — fetched rows never run through it. */
    insertFilter?: (item: SoupApiItem) => boolean;
  };
  showSupportedForeignEntities?: boolean;
  /** Resets view-owned GraphQL state before a mutation-driven network refresh. */
  onBeforeGraphqlRefresh?: () => void;
  /**
   * The reader neither shows nor filters or sorts by notification or read
   * state, so it reads the lighter preview projection.
   */
  ignoresNotifications?: boolean;
}

/** Quick Access and menu feeds list entities by name; they show no unread state. */
export const QUICK_ACCESS_FEED_OPTIONS: SoupItemsQueryOptions = {
  ignoresNotifications: true,
};

/**
 * Cached page for `useSoupAstItemsQuery`. Discriminated by `kind`:
 * - `grouped`: items pool keyed by id, `groups[].itemIds` describes order.
 *   Parent never paginates when grouped — per-group queries handle load-more.
 * - `flat`: items array; standard infinite-query pagination.
 */
export type SoupAstItemsPage = SoupAstItemsGroupedPage | SoupAstItemsFlatPage;

export type SoupAstItemsGroupedPage = {
  kind: 'grouped';
  items: Record<string, SoupApiItem>;
  groups: GroupMeta[];
  nextCursor: null;
};

export type SoupAstItemsFlatPage = {
  kind: 'flat';
  items: SoupApiItem[];
  nextCursor: string | null;
  oldestFetchedTimestamp?: number;
};

export type SoupAstItemsData = {
  /** Local Mail results cover synchronized metadata, not the entire mailbox. */
  cachedMail?: boolean;
  entities: EntityData[];
  /** Descending page coverage, independent of optimistic/local row membership. */
  oldestFetchedTimestamp?: number;
  groups: GroupMeta[] | undefined;
  /** Raw REST item pool. Only present when a REST query is grouped. */
  itemsById?: SoupAstItemsGroupedPage['items'];
  /**
   * Every displayable GraphQL row's entity by row id (listed or not), for
   * grouped views and cached Mail: the GraphQL counterpart of `itemsById`.
   */
  entitiesById?: Record<string, EntityData>;
};

/** The list's own predicates, applied to rows inserted into GraphQL feeds. */
function feedInsertFilter(
  itemFilter: SoupApiItemFilter | undefined,
  insertFilter: SoupApiItemFilter | undefined
): SoupApiItemFilter | undefined {
  if (!itemFilter && !insertFilter) return undefined;
  return (item) =>
    (!itemFilter || itemFilter(item)) && (!insertFilter || insertFilter(item));
}

/** Stable query surface over the flat and grouped urql-solid Soup lists. */
export type SoupAstItemsQuery = {
  readonly groupedPaging?: import('./graphql/create-grouped-soup-live-query').GroupedSoupPaging;
  readonly data: SoupAstItemsData | undefined;
  readonly error: Error | null;
  readonly fetchError?: Error | null;
  /** Includes paused initial requests, whose data resource is not readable yet. */
  readonly isPending: boolean;
  readonly isLoading: boolean;
  readonly isFetching: boolean;
  readonly isPlaceholderData: boolean;
  readonly isFetchingNextPage: boolean;
  /**
   * The current error came from loading a continuation page; the loaded pages
   * are still current. Any other error means the query itself failed.
   */
  readonly isFetchNextPageError: boolean;
  readonly isEnabled: boolean;
  readonly hasNextPage: boolean;
  /** A cached or fetched page answered; a local predicate alone is not a page. */
  readonly hasPageData: boolean;
  readonly cacheStatus?: PredicateQueryStatus;
  /** GraphQL reads used by revalidation subscribers. */
  readonly revalidationQueries?: readonly QueryRevalidation[];
  fetchNextPage(): Promise<void>;
  refetch(): Promise<void>;
  /** Discards continuation pages while retaining the initial page. */
  resetToInitialPage(): void;
  /** Forces the list to refetch from the network. */
  refresh(): Promise<void>;
};

/** Lists that show no unread state read their rows without notifications. */
function graphqlProjection(
  options: SoupItemsQueryOptions | undefined
): SoupProjection | undefined {
  if (options?.graphqlProjection) return options.graphqlProjection;
  if (options?.ignoresNotifications) return 'preview';
  return undefined;
}

/** The GraphQL list takes a fixed window; a per-query function always fetches. */
function graphqlStaleTime(staleTime: StaleTime | undefined) {
  if (staleTime === 'static') return Number.POSITIVE_INFINITY;
  return typeof staleTime === 'number' ? staleTime : undefined;
}

/**
 * Queries Soup through urql-solid. A request with no GraphQL translation
 * reads nothing and shows its error state.
 */
export function useSoupAstItemsQuery(
  args: Accessor<SoupAstItemsQueryArgs>,
  options?: Accessor<SoupItemsQueryOptions>
): SoupAstItemsQuery {
  const queryEnabled = () => options?.().enabled !== false;
  // One combined predicate while the list's own predicates stay the same, so
  // reading its options again does not filter its inserted rows again.
  const itemFilter = createMemo(() => options?.().meta?.itemFilter);
  const metaInsertFilter = createMemo(() => options?.().meta?.insertFilter);
  const insertFilter = createMemo(() =>
    feedInsertFilter(itemFilter(), metaInsertFilter())
  );

  const graphqlFlatQuery = createGraphqlSoupAstItemsQuery(
    () => ({ params: args().params, body: args().body }),
    () => ({
      enabled: queryEnabled() && args().groupBy === undefined,
      networkPaused: options?.().networkPaused,
      keepPreviousData: options?.().keepPreviousData,
      projection: graphqlProjection(options?.()),
      cacheFirstEntities: options?.().graphqlCacheFirstEntities,
      localReconciliation: options?.().graphqlLocalReconciliation,
      showSupportedForeignEntities: options?.().showSupportedForeignEntities,
      staleTime: graphqlStaleTime(options?.().staleTime),
      insertFilter: insertFilter(),
      // As the registry refresh below does: a read of the flat list replaces
      // pages the caller loaded beside it.
      beforeNetworkRevalidation: options?.().onBeforeGraphqlRefresh,
    })
  );
  const graphqlGroupedQuery = createGraphqlGroupedSoupAstItemsQuery(
    () => ({
      params: args().params,
      body: args().body,
      groupBy: args().groupBy,
    }),
    () => ({
      enabled: queryEnabled() && args().groupBy !== undefined,
      networkPaused: options?.().networkPaused,
      keepPreviousData: options?.().keepPreviousData,
      showSupportedForeignEntities: options?.().showSupportedForeignEntities,
    })
  );

  const query = () =>
    args().groupBy === undefined ? graphqlFlatQuery : graphqlGroupedQuery;
  // Translated again only for a request the list could not translate, to name
  // why in its error state; no other transport reads it.
  const untranslatable = createMemo(() => {
    if (query().isSupported()) return undefined;
    const error = untranslatableSoupList(args());
    if (error) reportUntranslatableSoupList(error);
    return error;
  });

  onCleanup(
    registerActiveGraphqlSoupQuery({
      isEnabled: () =>
        query().isSupported() &&
        query().isEnabled() &&
        !options?.().networkPaused,
      // The refresh refetches every loaded page in cursor order and keeps the
      // old pages on screen until their replacements arrive, so a mutation
      // never collapses a scrolled list to its first page.
      refresh: async (trace) => {
        if (args().groupBy === undefined)
          options?.().onBeforeGraphqlRefresh?.();
        await query().refresh(trace);
      },
      body: () => ({
        ...args().body,
        params: args().params,
        groupBy: args().groupBy,
      }),
      // Grouped lists don't report it yet, so writes still read them again.
      cacheMaintained: () => query().cacheMaintained?.() ?? false,
      // Feed inserts go to flat lists only: a grouped list never takes one
      // (`feed-inserts.ts`), so an own-touch write reads it again.
      holds: (key) =>
        args().groupBy === undefined && graphqlFlatQuery.holds?.(key) === true,
      insertTarget: () =>
        args().groupBy === undefined
          ? graphqlFlatQuery.insertTarget?.()
          : undefined,
      takesInserts: async (key) =>
        args().groupBy === undefined &&
        ((await graphqlFlatQuery.takesInserts?.(key)) ?? false),
    })
  );

  return {
    get groupedPaging() {
      return query().groupedPaging;
    },
    get data() {
      return query().data();
    },
    get error() {
      return untranslatable() ?? query().error() ?? null;
    },
    get fetchError() {
      const current = query();
      return (
        untranslatable() ?? current.fetchError?.() ?? current.error() ?? null
      );
    },
    get hasPageData() {
      return query().hasPageData();
    },
    get isPending() {
      if (untranslatable()) return false;
      const current = query();
      return (
        current.isLoading() ||
        (current.isEnabled() &&
          current.data() === undefined &&
          !current.error())
      );
    },
    get isLoading() {
      return query().isLoading();
    },
    get isFetching() {
      return query().isFetching();
    },
    get isPlaceholderData() {
      return query().isPlaceholderData();
    },
    get isFetchingNextPage() {
      return query().isFetchingNextPage();
    },
    get isFetchNextPageError() {
      return query().isFetchNextPageError();
    },
    get isEnabled() {
      return query().isEnabled();
    },
    get hasNextPage() {
      return query().hasNextPage();
    },
    get cacheStatus() {
      return query().cacheStatus?.() ?? 'unsupported';
    },
    get revalidationQueries() {
      return query().revalidationQueries?.() ?? [];
    },
    async fetchNextPage() {
      if (untranslatable()) return;
      await query().fetchNextPage();
    },
    async refetch() {
      if (untranslatable()) return;
      await query().refresh();
    },
    resetToInitialPage() {
      // Reset both urql bindings: a grouping switch can reactivate a flat page
      // chain (or vice versa) that was loaded before the current view.
      graphqlFlatQuery.resetToInitialPage();
      graphqlGroupedQuery.resetToInitialPage();
    },
    async refresh() {
      const error = untranslatable();
      if (error) throw error;
      await query().refresh();
    },
  };
}
