import type { EntityData } from '@entity';
import type { GroupByField, GroupMeta } from '@queries/soup/grouped/types';
import type { EntityFilters } from '@service-storage/generated/schemas/entityFilters';
import type { Params } from '@service-storage/generated/schemas/params';
import type { PostSoupRequest } from '@service-storage/generated/schemas/postSoupRequest';
import type {
  GroupedSoupInitialInput,
  SoupInitialInput,
} from '@service-storage/graphql/generated/graphql';
import type { StaleTime } from '@tanstack/solid-query';
import { type Accessor, createMemo, onCleanup } from 'solid-js';
import type { QueryRevalidation } from '../../graphql-cache/exchange/optimistic';
import type { EntityFilterPropertySort } from '../../graphql-cache/protocol';
import { registerActiveGraphqlSoupQuery } from './graphql/active-queries';
import type { PredicateQueryStatus } from './graphql/create-predicate-query';
import type { SoupProjection } from './graphql/create-soup-live-query';
import type { SoupEntityRef } from './graphql/entity-input';
import { UnsupportedGraphqlSoupError } from './graphql/filter-ast';
import { createGraphqlGroupedSoupItemsQuery } from './graphql/grouped-items';
import {
  createGraphqlSoupItemsQuery,
  type SoupShownSource,
} from './graphql/items';
import {
  reportUntranslatableSoupList,
  type UntranslatableSoupListError,
  untranslatableSoupInput,
} from './graphql/untranslatable';
export type SoupBody = Omit<PostSoupRequest, keyof Params>;

export type SoupItemsQueryFilters = EntityFilters;

/** A Soup view's membership test for a mapped row. */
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
  /** The property a `PROPERTY` first page sorts by, for the local cache. */
  graphqlLocalPropertySort?: EntityFilterPropertySort;
  /**
   * Read a later page again when the page before it no longer ends where its
   * cursor starts, so rows pushed across a page boundary stay listed.
   */
  graphqlRepairContinuations?: boolean;
  meta?: {
    groupBy?: GroupByField;
    groupKey?: string;
    /** The list's own membership, applied to rows inserted into its feed. */
    itemFilter?: SoupEntityFilter;
    /** Gates optimistic cache inserts only — fetched rows never run through it. */
    insertFilter?: SoupEntityFilter;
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

export type SoupItemsData = {
  /** Local Mail results cover synchronized metadata, not the entire mailbox. */
  cachedMail?: boolean;
  entities: EntityData[];
  /** Descending page coverage, independent of optimistic/local row membership. */
  oldestFetchedTimestamp?: number;
  groups: GroupMeta[] | undefined;
  /**
   * Every displayable GraphQL row's entity by row id (listed or not), for
   * grouped views and cached Mail.
   */
  entitiesById?: Record<string, EntityData>;
};

/** The list's own predicates, applied to rows inserted into GraphQL feeds. */
function feedInsertFilter(
  itemFilter: SoupEntityFilter | undefined,
  insertFilter: SoupEntityFilter | undefined
): SoupEntityFilter | undefined {
  if (!itemFilter && !insertFilter) return undefined;
  return (entity) =>
    (!itemFilter || itemFilter(entity)) &&
    (!insertFilter || insertFilter(entity));
}

export type { SoupShownSource };

/** Stable query surface over the flat and grouped urql-solid Soup lists. */
export type SoupItemsQuery = {
  readonly groupedPaging?: import('./graphql/create-grouped-soup-live-query').GroupedSoupPaging;
  readonly data: SoupItemsData | undefined;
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
  /** What the rows shown for the current input came from; none while waiting. */
  readonly shownSource?: SoupShownSource;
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
 * A Soup list's first-page input: flat, or grouped when it names a grouping.
 * The list adds `expand` where the input leaves it out, and keys its
 * freshness and persisted pages on the input's JSON.
 */
export type SoupItemsInput = SoupInitialInput | GroupedSoupInitialInput;

function isGroupedSoupItemsInput(
  input: SoupItemsInput | undefined
): input is GroupedSoupInitialInput {
  return input !== undefined && 'groupBy' in input;
}

/** The input a list reads, or the error it shows when the input cannot be
 * built. */
type BuiltSoupInput = {
  input?: SoupItemsInput;
  error?: UntranslatableSoupListError;
};

function buildSoupInput(
  input: Accessor<SoupItemsInput | undefined>
): BuiltSoupInput {
  try {
    return { input: input() };
  } catch (error) {
    if (!(error instanceof UnsupportedGraphqlSoupError)) throw error;
    const listError = untranslatableSoupInput(error);
    reportUntranslatableSoupList(listError);
    return { error: listError };
  }
}

/**
 * Queries Soup through urql-solid. An undefined input means the list is
 * disabled. An input whose filters GraphQL Soup cannot read reads nothing and
 * shows its error state.
 */
export function useSoupItemsQuery(
  input: Accessor<SoupItemsInput | undefined>,
  options?: Accessor<SoupItemsQueryOptions>
): SoupItemsQuery {
  const built = createMemo(() => buildSoupInput(input));
  const flatInput = createMemo(() => {
    const current = built().input;
    return isGroupedSoupItemsInput(current) ? undefined : current;
  });
  const groupedInput = createMemo(() => {
    const current = built().input;
    return isGroupedSoupItemsInput(current) ? current : undefined;
  });
  const isGrouped = () => groupedInput() !== undefined;
  const queryEnabled = () => options?.().enabled !== false;
  // One combined predicate while the list's own predicates stay the same, so
  // reading its options again does not filter its inserted rows again.
  const itemFilter = createMemo(() => options?.().meta?.itemFilter);
  const metaInsertFilter = createMemo(() => options?.().meta?.insertFilter);
  const insertFilter = createMemo(() =>
    feedInsertFilter(itemFilter(), metaInsertFilter())
  );

  const graphqlFlatQuery = createGraphqlSoupItemsQuery(flatInput, () => ({
    enabled: queryEnabled() && flatInput() !== undefined,
    networkPaused: options?.().networkPaused,
    keepPreviousData: options?.().keepPreviousData,
    projection: graphqlProjection(options?.()),
    cacheFirstEntities: options?.().graphqlCacheFirstEntities,
    localReconciliation: options?.().graphqlLocalReconciliation,
    localPropertySort: options?.().graphqlLocalPropertySort,
    showSupportedForeignEntities: options?.().showSupportedForeignEntities,
    staleTime: graphqlStaleTime(options?.().staleTime),
    repairContinuations: options?.().graphqlRepairContinuations,
    insertFilter: insertFilter(),
    // As the registry refresh below does: a read of the flat list replaces
    // pages the caller loaded beside it.
    beforeNetworkRevalidation: options?.().onBeforeGraphqlRefresh,
  }));
  const graphqlGroupedQuery = createGraphqlGroupedSoupItemsQuery(
    groupedInput,
    () => ({
      enabled: queryEnabled() && groupedInput() !== undefined,
      networkPaused: options?.().networkPaused,
      keepPreviousData: options?.().keepPreviousData,
      showSupportedForeignEntities: options?.().showSupportedForeignEntities,
    })
  );

  const query = () => (isGrouped() ? graphqlGroupedQuery : graphqlFlatQuery);
  const inputError = () => built().error;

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
        if (!isGrouped()) options?.().onBeforeGraphqlRefresh?.();
        return query().refresh(trace);
      },
      input: () => {
        const current = built().input;
        return current ? { initial: current } : undefined;
      },
      refreshFirstPage: async (trace, signal) =>
        !isGrouped() &&
        ((await graphqlFlatQuery.refreshFirstPage?.(trace, signal)) ?? false),
      // Grouped lists don't report it yet, so writes still read them again.
      cacheMaintained: () => query().cacheMaintained?.() ?? false,
      // Feed inserts go to flat lists only: a grouped list never takes one
      // (`feed-inserts.ts`), so an own-touch write reads it again.
      holds: (key) => !isGrouped() && graphqlFlatQuery.holds?.(key) === true,
      shownRecord: (key) =>
        isGrouped() ? undefined : graphqlFlatQuery.shownRecord?.(key),
      insertTarget: () =>
        isGrouped() ? undefined : graphqlFlatQuery.insertTarget?.(),
      takesInserts: async (key) =>
        !isGrouped() && ((await graphqlFlatQuery.takesInserts?.(key)) ?? false),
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
      return inputError() ?? query().error() ?? null;
    },
    get fetchError() {
      const current = query();
      return inputError() ?? current.fetchError?.() ?? current.error() ?? null;
    },
    get hasPageData() {
      return query().hasPageData();
    },
    get shownSource() {
      const current = query();
      return (
        current.shownSource?.() ??
        (current.hasPageData() ? ('page' as const) : undefined)
      );
    },
    get isPending() {
      if (inputError()) return false;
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
      if (inputError()) return;
      await query().fetchNextPage();
    },
    async refetch() {
      if (inputError()) return;
      await query().refresh();
    },
    resetToInitialPage() {
      // Reset both urql bindings: a grouping switch can reactivate a flat page
      // chain (or vice versa) that was loaded before the current view.
      graphqlFlatQuery.resetToInitialPage();
      graphqlGroupedQuery.resetToInitialPage();
    },
    async refresh() {
      const error = inputError();
      if (error) throw error;
      await query().refresh();
    },
  };
}
