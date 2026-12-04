import {
  entityMatchesTagFilter,
  isListViewID,
  type ListView,
} from '@app/constants/list-views';
import { SearchState } from '@app/features/command/mobile/mobileSearchState';
import { advanceEmptyPages } from '@app/features/email-view/queries/advance-empty-pages';
import type { SearchIndexId } from '@app/features/next-soup/core/search-filters';
import {
  NO_SEARCH_OPERATOR_NAMES,
  type SearchOperatorLookup,
  searchNameMatchIndexes,
  searchOperatorFilters,
  searchOperatorKnownNames,
  searchOperatorQuery,
  searchResultIndexes,
  searchServiceText,
  searchTagOperator,
  withSearchOperatorQuery,
} from '@app/features/next-soup/core/search-operator-filters';
import {
  type SearchOperatorBinding,
  searchBindingsIn,
  searchQueryParts,
  searchTypeToken,
} from '@app/features/next-soup/core/search-operators';
import { SEARCH_INDEX_SEEDS } from '@app/features/next-soup/core/search-query';
import {
  createSoupState,
  type GroupMeta,
  type SortConfig,
  type SoupEntity,
  type SoupRow,
  type SoupState,
} from '@app/features/next-soup/create-soup-state';
import type { FilterContext } from '@app/features/next-soup/filters/configs/';
import {
  NIL_UUID,
  type QueryState,
  queryStateFrom,
} from '@app/features/next-soup/filters/filter-store';
import type { SetPredicatesInput } from '@app/features/next-soup/filters/filter-store/predicates-store';
import {
  createQueryStore,
  type Query,
  type QueryStore,
} from '@app/features/next-soup/filters/filter-store/query-store';
import {
  featuredRowReads,
  useFeaturedRows,
} from '@app/features/next-soup/queries/featured-rows';
import {
  getViewPreset,
  type SoupViewSortMethod,
  VIEW_TAB_PRESETS,
} from '@app/features/next-soup/sidebar/soup-filter-presets';
import { createSearchState } from '@app/features/next-soup/soup-view/create-search-state';
import {
  featureSearchResults,
  rankBestMatches,
  withFeaturedRowData,
} from '@app/features/next-soup/soup-view/featured-search-results';
import {
  createTagFilter,
  type TagFilter,
} from '@app/features/next-soup/soup-view/filters-bar/tag-filter-state';
import { dateBucket } from '@app/features/next-soup/soup-view/group-by-date';
import { INBOX_FILTER_ENTRY_KEY } from '@app/features/next-soup/soup-view/inbox-filter-controllers';
import { SORT_CONFIGS } from '@app/features/next-soup/soup-view/sort-options';
import {
  createSoupViewEntityFilter,
  emailImportanceInsertFilter,
  entityMatchesReadFilter,
  type ReadFilter,
  type SoupViewFilterSnapshot,
  type SoupViewMembership,
} from '@app/features/next-soup/soup-view/soup-view-item-filter';
import { useSoupFilterPersistence } from '@app/features/next-soup/use-soup-filter-persistence';
import { deduplicateEntities } from '@app/features/next-soup/utils';
import { withEntityNotifications } from '@app/features/soup/entity-notifications';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { makeFlaggedPersisted } from '@app/preferences/make-flagged-persisted';
import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import { useEntryState } from '@components/app/split-layout/entry-state';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import {
  ENABLE_FEATURED_SEARCH_RESULTS,
  enableInboxNotifiedSort,
  enableSearchOperators,
  enableSupportedSoupForeignEntities,
} from '@core/constant/featureFlags';
import { useUserId } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import {
  NATIVE_OFFLINE_ERROR_MESSAGE,
  nativeNetworkStatus,
} from '@core/mobile/native-network-status';
import { arrayEquals } from '@core/util/compareUtils';
import {
  type EntityData,
  getPropertyOptionLabel,
  isWithNotification,
  unreadFilterFn,
} from '@entity';
import { useSystemTaskStatusCategories } from '@property/hooks/useSystemTaskStatusCategories';
import { useQueryClient } from '@queries/client';
import {
  createLocalDraftSource,
  localDraftEntities,
  localDraftMatchesFilters,
} from '@queries/email/local-draft-source';
import { createGroupedSoupQueries } from '@queries/soup/grouped/create-grouped-soup-queries';
import type {
  GroupMeta as ApiGroupMeta,
  GroupByField,
} from '@queries/soup/grouped/types';
import { useSoupItemsQuery } from '@queries/soup/items';
import { soupKeys } from '@queries/soup/keys';
import { searchWantsAWord } from '@queries/soup/search-refusal';
import { useIsTeamAdmin } from '@queries/team/teams';
import { createLazyMemo } from '@solid-primitives/memo';
import { makePersisted } from '@solid-primitives/storage';
import {
  type Accessor,
  batch,
  createContext,
  createEffect,
  createMemo,
  createRenderEffect,
  createSignal,
  type FlowComponent,
  on,
  onCleanup,
  type Setter,
  Suspense,
  untrack,
  useContext,
} from 'solid-js';
import { unwrap } from 'solid-js/store';
import { taskStatusMatchesQuery } from '../filters/filter-store/task-status-query';
import { applyDocumentTabScope } from './document-tab-scope';
import { resolveInitialViewFilters } from './initial-view-filters';
import { searchAwaitsInput } from './search-awaits-input';
import { soupViewSoupInput } from './soup-view-input';

type DataSource<T> = {
  data: Accessor<T[]>;
  /** Results are limited to synchronized email metadata. */
  cachedMail?: Accessor<boolean>;
  /** Only the active GraphQL source opts rows into deferred interaction setup. */
  deferRowInteractions?: Accessor<boolean>;
  error: Accessor<Error | null>;
  /** True when the active request has local or network data, including an
   * intentionally empty result. */
  hasData: Accessor<boolean>;
  isLoading: Accessor<boolean>;
  isFetching: Accessor<boolean>;
  /**
   * True while the query is showing placeholder data from a previous query
   * key (e.g. the prior tab's rows) and fetching the real results. Used to
   * surface a loading indicator when switching between soup tabs.
   */
  isPlaceholderData: Accessor<boolean>;
  isFetchingNextPage: Accessor<boolean>;
  hasNextPage: Accessor<boolean>;
  /** A load read its pages without finding a row, or failed on the way, and
   * more pages remain. */
  stoppedShort?: Accessor<boolean>;
  /** Reading on through pages that held no row. */
  readingOn?: Accessor<boolean>;
  /** The request the read-on reads for: its text sent, bound tokens and
   * filters. */
  readScope?: Accessor<string>;
  fetchNextPage: () => Promise<void>;
  /**
   * Full refresh (e.g. mobile pull-to-refresh): starts invalidation of every
   * soup query plus notification state, then resolves once the refetch of the
   * list currently on screen settles — rejecting when that refetch fails. The
   * invalidations are not awaited, so another panel's queries can neither
   * delay this refresh nor report it as failed.
   */
  refresh: () => Promise<void>;
};

type SoupViewInitializeOptions = {
  /** Composed views can keep their own state without overwriting legacy tab preferences. */
  persistFilters?: boolean;
  /** A composed view may own its ordering independently of legacy tabs. */
  sortMethod?: Accessor<SoupViewSortMethod | undefined>;
  initialQuery?: Query;
  initialClientFilters?: SetPredicatesInput<string>;
  initialSearchText?: string;
  /** What the opener's tokens in `initialSearchText` stand for, by id. */
  initialSearchBindings?: SearchOperatorBinding[];
  /** Explicit navigation state (for example a shared view) wins over storage. */
  preferInitialFilters?: boolean;
  disableLocalSearch?: boolean;
  additionalEntities?: Accessor<EntityData[]>;
  /**
   * Extra gate applied to optimistic/websocket cache inserts on top of the
   * active filters. The soup view's filters reflect the active filters
   * (tab/search/tag), not the base query's scope, so a scoped view (e.g. a
   * folder's contents) passes this to reject inserts that fall outside its
   * scope — otherwise an entity created or opened elsewhere flashes into the
   * list until the server refetch corrects it.
   */
  membership?: SoupViewMembership;
};

export type { ReadFilter };

/** List/board display mode — currently only the Customers view offers a board. */
export type SoupViewMode = 'list' | 'board';

export interface SoupViewContextValues {
  extensions?: CollectionExtensions;
  soup: SoupState;
  initialize: (options?: SoupViewInitializeOptions) => void;
  /** A row the last search left on screen while Search's next one loads. */
  isKeptSearchRow: (id: string) => boolean;
  source: DataSource<EntityData>;
  searchText: Accessor<string>;
  /** The Search view's field reads search operators (`type:`, `from:`). */
  typedSearch: Accessor<boolean>;
  /** Search has nothing to search for yet, such as an operator half typed. */
  searchAwaitingInput: Accessor<boolean>;
  setSearchText: (value: string) => void;
  /** What openers' tokens in the Search query stand for, by id. */
  searchBindings: Accessor<SearchOperatorBinding[]>;
  setSearchBindings: (bindings: SearchOperatorBinding[]) => void;
  searchPaused: Accessor<boolean>;
  setSearchPaused: Setter<boolean>;
  featuredIds: Accessor<string[]>;
  /** Search's other matching chats, waiting behind one row under its best matches. */
  moreChatCount: Accessor<number>;
  /** Those chats once that row lists them in place, until they fold again. */
  shownChatIds: Accessor<string[]>;
  /**
   * Gives the view what typed operator names reach; the Search field, the
   * only place they are typed, provides it while it is mounted.
   */
  provideOperatorLookup: (
    lookup: Accessor<SearchOperatorLookup> | undefined
  ) => void;
  /** What typed operator names reach, while the Search field gives it. */
  searchOperatorLookup: Accessor<SearchOperatorLookup | undefined>;
  /** Puts the cursor at the end of the Search field, when it is mounted. */
  focusSearchField: () => void;
  /** Gives the view the Search field's focus, while the field is mounted. */
  provideSearchFieldFocus: (focus: (() => void) | undefined) => void;
  showMoreChats: () => void;
  hideMoreChats: () => void;
  items: Accessor<SoupEntity[]>;
  rows: Accessor<SoupRow[]>;
  isSearchServiceLoading: Accessor<boolean>;
  isLocalSearchSettling: Accessor<boolean>;
  queryFilters: QueryStore;
  restorePersistedQueryFilters: (tabId: string) => boolean;
  restorePersistedPredicates: (tabId: string) => boolean;
  tagFilter: TagFilter;
  filterByTag: (optionId: string) => void;
  assigneeFilter: Accessor<string[]>;
  setAssigneeFilter: Setter<string[]>;
  inboxFilter: Accessor<string[] | undefined>;
  setInboxFilter: Setter<string[] | undefined>;
  activeTab: Accessor<string | undefined>;
  setActiveTab: Setter<string | undefined>;
  /** The sort the rows are rendered in: the active tab's forced sort when
   * it has one the client can reproduce, else the sort state. */
  clientSort: Accessor<SortConfig<SoupEntity>[]>;
  getPersistedActiveTab: (view: ListView) => string | undefined;
  readFilter: Accessor<ReadFilter>;
  setReadFilter: Setter<ReadFilter>;
  groupByField: Accessor<GroupByField | undefined>;
  fetchNextGroupPage: (groupKey: string) => Promise<void>;
  isFetchingGroupPage: (groupKey: string) => boolean;
  hasNextGroupPage: (groupKey: string) => boolean;
  groupPageError: (groupKey: string) => unknown;
}

const SoupViewContext = createContext<SoupViewContextValues>();

export const useSoupView = () => {
  const context = useContext(SoupViewContext);

  if (!context) {
    throw new Error(
      'useSoupView can only be used under a SoupViewContext.Provider'
    );
  }

  return context;
};

export const useMaybeSoupView = () => useContext(SoupViewContext);

/** Optional policies supplied by the owning collection surface. */
export type CollectionExtensions = {
  propertyGrouping?: {
    value(entity: EntityData, definitionId: string): string | undefined;
    label(value: string, definitionId: string): string | undefined;
    order(definitionId: string): readonly string[];
  };
  filterContext?: () => Partial<FilterContext>;
  selectFilters?: import('./collection-select-filter').CollectionSelectFilter[];
  groupOptions?: {
    visible: Accessor<boolean>;
    options: import('./group-options').GroupOption[];
  };
};

export interface SoupViewContextProviderProps
  extends SoupViewInitializeOptions {
  extensions?: CollectionExtensions;
  soup?: SoupState;
  initialEnabled?: boolean;
  filterPersistence?: Accessor<boolean>;
}

type PersistedQueryFilters = Partial<
  Record<ListView, Partial<Record<string, QueryState>>>
>;

const SOUP_VIEW_PERSISTENCE_VERSION = 2;
const soupViewPersistenceKey = (name: string) =>
  `${name}-v${SOUP_VIEW_PERSISTENCE_VERSION}`;

// Shared by every split so one provider cannot overwrite another provider's
// saved views with a stale local copy of the persisted map.
const [persistedQueryFilters, setPersistedQueryFilters] = makePersisted(
  createSignal<PersistedQueryFilters>({}),
  { name: soupViewPersistenceKey('soup-view-query-filters') }
);

const [persistedPredicates, setPersistedPredicates] = makePersisted(
  createSignal<
    Partial<
      Record<ListView, Partial<Record<string, SetPredicatesInput<string>>>>
    >
  >({}),
  { name: soupViewPersistenceKey('soup-view-predicates') }
);

const [persistedActiveTabs, setPersistedActiveTabs] = makePersisted(
  createSignal<Partial<Record<ListView, string>>>({}),
  { name: soupViewPersistenceKey('soup-view-active-tabs') }
);

const persistedQueryFor = (
  view: ListView,
  tabId: string
): QueryState | undefined => persistedQueryFilters()[view]?.[tabId];

/** Resolve a remembered tab id against the view's current tabs.
 *
 * Persisted ids outlive the tabs themselves: renaming a tab would otherwise
 * restore the view onto an id no preset resolves, leaving it on a tab that no
 * longer exists with no filters applied. Anything unrecognised falls back to
 * the view's default.
 */
const resolveTabId = (
  view: ListView,
  remembered: string | undefined
): string => {
  const config = VIEW_TAB_PRESETS[view];
  if (!remembered || !(remembered in config.tabs)) return config.default;
  return remembered;
};

const persistedPredicatesFor = (
  view: ListView,
  tabId: string
): SetPredicatesInput<string> | undefined =>
  persistedPredicates()[view]?.[tabId];

/** Sort state ids the server orders by; client-only sorts send created_at. */
const VALID_API_SORT_METHODS: SoupViewSortMethod[] = [
  'viewed_at',
  'created_at',
  'updated_at',
  'viewed_updated',
];

const NATIVE_OFFLINE_LOAD_ERROR = new Error(NATIVE_OFFLINE_ERROR_MESSAGE);

/** Retryable load error for a data-less view once iOS reports no network path. */
function nativeOfflineLoadError(hasData: () => boolean): Error | null {
  return nativeNetworkStatus() === 'offline' && !hasData()
    ? NATIVE_OFFLINE_LOAD_ERROR
    : null;
}

export const createSoupViewState = (props: SoupViewContextProviderProps) => {
  const soup = props.soup ?? createSoupState();
  const [enabled, setEnabled] = createSignal(props.initialEnabled ?? false);
  const [config, setConfig] = createSignal<SoupViewInitializeOptions>({
    initialQuery: props.initialQuery,
    initialClientFilters: props.initialClientFilters,
    initialSearchText: props.initialSearchText,
    preferInitialFilters: props.preferInitialFilters,
    disableLocalSearch: props.disableLocalSearch,
    additionalEntities: props.additionalEntities,
    membership: props.membership,
    sortMethod: props.sortMethod,
    persistFilters: props.persistFilters,
  });

  const queryClient = useQueryClient();
  const [persistFilterPreference] = props.filterPersistence
    ? [props.filterPersistence]
    : useSoupFilterPersistence();
  const filterPersistenceEnabled = () =>
    config().persistFilters !== false && persistFilterPreference();

  const panel = useSplitPanelOrThrow();

  const activeListView = createMemo<ListView | undefined>(() => {
    const content = panel.handle.content();
    if (content.type !== 'component') return;
    return isListViewID(content.id) ? content.id : undefined;
  });

  const initialEntryState = panel.handle.currentEntryState();
  const initialEntryQuery = initialEntryState?.['search.filters'] as
    | Query
    | undefined;
  const initialEntryPredicates = initialEntryState?.['search.predicates'] as
    | SetPredicatesInput<string>
    | undefined;
  const initialView = activeListView();
  const initialTab = initialView
    ? resolveTabId(
        initialView,
        (initialEntryState?.['soup.tab'] as string | undefined) ??
          (filterPersistenceEnabled()
            ? persistedActiveTabs()[initialView]
            : undefined)
      )
    : undefined;
  const initialPersistedQuery =
    filterPersistenceEnabled() && initialView && initialTab
      ? persistedQueryFor(initialView, initialTab)
      : undefined;
  const initialPersistedPredicates =
    filterPersistenceEnabled() && initialView && initialTab
      ? persistedPredicatesFor(initialView, initialTab)
      : undefined;

  const initialFilters = resolveInitialViewFilters({
    entry: { query: initialEntryQuery, predicates: initialEntryPredicates },
    persisted: {
      query: initialPersistedQuery,
      predicates: initialPersistedPredicates,
    },
    initial: {
      query: props.initialQuery,
      predicates: props.initialClientFilters,
    },
    preferInitialFilters: props.preferInitialFilters,
  });
  const store = createQueryStore({ initial: initialFilters.query });
  if (initialFilters.predicates) soup.predicates.set(initialFilters.predicates);

  const filterCaptorTeardown = panel.handle.registerEntryStateCaptor(
    'search.filters',
    () => structuredClone(unwrap(store.state)) as Query
  );
  onCleanup(filterCaptorTeardown);

  // Client-side predicate state (drives the "Type: X" chips and other
  // toggleable filters) also needs to round-trip per entry, since the chip UI
  // reads predicates directly and would otherwise show empty after back-nav.
  const predicatesCaptorTeardown = panel.handle.registerEntryStateCaptor(
    'search.predicates',
    (): SetPredicatesInput<string> => ({
      and: [...soup.predicates.andIds()],
      or: [...soup.predicates.orIds()],
    })
  );
  onCleanup(predicatesCaptorTeardown);

  const resetToInitialPage = () => {
    itemsQuery.resetToInitialPage();
    groupQueries.resetToInitialPage();
  };

  // Keep filters per list view and tab so refreshing or returning to a tab
  // restores its refinements without leaking them into another view or tab.
  let initializing = false;
  let changedWhilePersistenceDisabled = false;
  const persistQueryFilters = () => {
    if (!filterPersistenceEnabled()) {
      if (enabled() && !initializing) {
        changedWhilePersistenceDisabled = true;
      }
      return;
    }

    const view = activeListView();
    if (!view) return;

    const tabId = activeTab() ?? VIEW_TAB_PRESETS[view].default;
    const snapshot = structuredClone(unwrap(store.state)) as QueryState;
    setPersistedQueryFilters((current) => ({
      ...current,
      [view]: {
        ...current[view],
        [tabId]: snapshot,
      },
    }));
  };

  const queryFilters: QueryStore = {
    ...store,
    set: (query) => {
      resetToInitialPage();
      store.set(query);
      persistQueryFilters();
    },
    replace: (query) => {
      resetToInitialPage();
      store.replace(query);
      persistQueryFilters();
    },
    add: (query) => {
      resetToInitialPage();
      store.add(query);
      persistQueryFilters();
    },
    remove: (query) => {
      resetToInitialPage();
      store.remove(query);
      persistQueryFilters();
    },
  };

  const getPersistedActiveTab = (view: ListView): string | undefined =>
    filterPersistenceEnabled() ? persistedActiveTabs()[view] : undefined;

  const restorePersistedQueryFilters = (tabId: string): boolean => {
    if (!filterPersistenceEnabled()) return false;

    const view = activeListView();
    if (!view) return false;

    const persistedQuery = persistedQueryFor(view, tabId);
    if (!persistedQuery) return false;

    queryFilters.replace(persistedQuery);
    return true;
  };

  const restorePersistedPredicates = (tabId: string): boolean => {
    if (!filterPersistenceEnabled()) return false;

    const view = activeListView();
    if (!view) return false;

    const predicates = persistedPredicatesFor(view, tabId);
    if (!predicates) return false;

    soup.predicates.set(predicates);
    return true;
  };

  const typedSearchFlag = useFeatureFlag(enableSearchOperators);
  const typedSearch = () => typedSearchFlag().enabled;
  const tagFilter = createTagFilter(queryFilters);
  const filterByTag = (optionId: string) => {
    if (activeListView() !== 'search' || !typedSearch()) {
      tagFilter.onChange([optionId]);
      return;
    }
    // The Search view's query holds its filters as typed operators. A tag
    // outside the person's tag sets can't be filtered by, as elsewhere.
    const label = tagFilter.optionsById().get(optionId)?.label;
    const propertyId = tagFilter.defByOption().get(optionId);
    if (!label || !propertyId) return;
    const { text, bindings } = searchTagOperator({
      label,
      propertyId,
      optionId,
    });
    batch(() => {
      setSearchBindings([...searchBindings(), ...bindings]);
      setSearchText([searchText().trim(), text].filter(Boolean).join(' '));
    });
  };

  const [searchPaused, setSearchPaused] = createSignal(false);
  const sourceSearchPaused = createMemo(
    () =>
      searchPaused() || !enabled() || (isTouchDevice() && SearchState.isOpen())
  );
  const [assigneeFilter, setAssigneeFilter] = makeFlaggedPersisted(
    useEntryState<string[]>('soup.assigneeFilter', { default: [] }),
    {
      enabled: filterPersistenceEnabled,
      name: soupViewPersistenceKey('soup-view-assignee-filter'),
    }
  );
  const [inboxFilter, setInboxFilter] = makeFlaggedPersisted(
    useEntryState<string[] | undefined>(INBOX_FILTER_ENTRY_KEY, {
      default: undefined,
    }),
    {
      enabled: filterPersistenceEnabled,
      name: soupViewPersistenceKey('soup-view-inbox-filter'),
    }
  );
  const [activeTab, setActiveTab] = useEntryState<string | undefined>(
    'soup.tab',
    { default: initialTab }
  );

  createEffect(
    on(
      () => [activeListView(), activeTab()] as const,
      ([view, tabId]) => {
        if (!view || !tabId) return;
        if (!filterPersistenceEnabled()) {
          if (enabled()) changedWhilePersistenceDisabled = true;
          return;
        }

        setPersistedActiveTabs((current) => ({
          ...current,
          [view]: tabId,
        }));
      },
      { defer: true }
    )
  );

  createEffect(
    on(
      () => [soup.predicates.andIds(), soup.predicates.orIds()] as const,
      ([and, or]) => {
        if (!enabled()) return;
        if (!filterPersistenceEnabled()) {
          changedWhilePersistenceDisabled = true;
          return;
        }

        const view = activeListView();
        if (!view) return;
        const tabId = activeTab() ?? VIEW_TAB_PRESETS[view].default;

        setPersistedPredicates((current) => ({
          ...current,
          [view]: {
            ...current[view],
            [tabId]: { and: [...and], or: [...or] },
          },
        }));
      },
      { defer: true }
    )
  );

  // The local preference can be enabled after this provider mounts. Hydrate
  // query-backed state once on the disabled -> enabled transition; entry state
  // remains the higher-priority source when navigating through split history.
  let filterPersistenceHydrated = filterPersistenceEnabled();
  createEffect(
    on(filterPersistenceEnabled, (persistenceEnabled) => {
      if (!persistenceEnabled || filterPersistenceHydrated) return;
      filterPersistenceHydrated = true;

      if (changedWhilePersistenceDisabled || config().preferInitialFilters) {
        return;
      }

      const view = activeListView();
      if (!view) return;

      const entryState = panel.handle.currentEntryState();
      const tabId = resolveTabId(
        view,
        (entryState?.['soup.tab'] as string | undefined) ??
          persistedActiveTabs()[view] ??
          activeTab()
      );
      // Typed search holds its filters as operators, as initialize keeps it.
      const restoresFilters = view !== 'search' || !typedSearch();
      const query =
        !restoresFilters || (entryState && 'search.filters' in entryState)
          ? undefined
          : persistedQueryFor(view, tabId);
      const predicates =
        !restoresFilters || (entryState && 'search.predicates' in entryState)
          ? undefined
          : persistedPredicatesFor(view, tabId);

      batch(() => {
        setActiveTab(tabId);
        if (query) queryFilters.replace(query);
        if (predicates) soup.predicates.set(predicates);
      });
    })
  );

  const [readFilter, setReadFilter] = makeFlaggedPersisted(
    useEntryState<ReadFilter>('soup.readFilter', { default: 'all' }),
    {
      enabled: filterPersistenceEnabled,
      name: soupViewPersistenceKey('soup-view-read-filter'),
    }
  );

  // Date grouping is done client-side (see the date branch in `rows()`): the
  // backend date grouping is unreliable, and we'd rather keep paginating the
  // single flat list and regenerate buckets from whatever's loaded.
  const isClientDateGroup = createMemo(
    () =>
      soup.grouping.activeGroupId() === 'date' &&
      // The inbox shouldn't have any date-grouping on mobile/tablet.
      !(activeListView() === 'home' && isTouchDevice())
  );

  const groupByField = createMemo((): GroupByField | undefined => {
    const id = soup.grouping.activeGroupId();
    if (!id) return undefined;
    if (id === 'date') return undefined;
    if (id === 'entity_type') return { type: 'entity_type' };
    if (id === 'project') return { type: 'project' };
    if (id.startsWith('property:')) {
      return {
        type: 'property',
        propertyDefinitionId: id.slice('property:'.length),
      };
    }
    return undefined;
  });

  // Clear sub-filters when task filter is deactivated
  createEffect(() => {
    if (!soup.predicates.isActive('task')) {
      setAssigneeFilter([]);
    }
  });

  const notificationSource = useGlobalNotificationSource();
  const userId = useUserId();
  const statusCategories = useSystemTaskStatusCategories(enabled);
  createRenderEffect(() => soup.bindTaskStatusCategories(statusCategories()));
  const isTeamAdmin = useIsTeamAdmin();
  const notifiedSortFF = useFeatureFlag(enableInboxNotifiedSort);

  // Sits below `activeTab`/`userId` because the page direction comes from the
  // active tab's preset, which some views resolve against user context.
  const activePreset = createMemo(() => {
    const view = activeListView();
    return view
      ? getViewPreset(view, activeTab(), {
          userId: userId(),
          isTeamAdmin: isTeamAdmin(),
        })
      : undefined;
  });

  const presetSortMethod = () => {
    const method = config().sortMethod?.() ?? activePreset()?.sortMethod;
    return method === 'notified_at' && !notifiedSortFF().enabled
      ? 'updated_at'
      : method;
  };

  const soupSort = createMemo(() => {
    const activeSort = soup.sort.active()[0];
    const sortId = activeSort?.id ?? 'updated_at';
    // Mail views use a smaller page size
    const limit = activeListView() === 'mail' ? 30 : 100;

    // The server pages names in the chosen direction, A to Z until the
    // viewer reverses it; reversing a timestamp sort only reorders the rows
    // already loaded.
    const forcedSortMethod = presetSortMethod();
    if (sortId === 'name' && !forcedSortMethod) {
      return {
        limit,
        sortMethod: 'name' as const,
        sortDirection: activeSort?.reversed
          ? ('desc' as const)
          : ('asc' as const),
      };
    }

    // Client-only sorts (priority, status) fall back to created_at for the API
    const sortMethod =
      VALID_API_SORT_METHODS.find((method) => method === sortId) ??
      'created_at';

    // The direction and any forced sort belong to what the tab means —
    // Reminders' Active list reads soonest-first, Recent reads by the
    // user's own touches — not to the sort method state, so the preset owns
    // them. Omitted when absent so the server default (desc) applies and
    // the query keys of every existing view stay byte-identical.
    return {
      limit,
      sortMethod: forcedSortMethod ?? sortMethod,
      sortDirection: activePreset()?.sortDirection,
    };
  });

  // A tab whose preset forces the notified server sort pins the client sort
  // to match, so the rows keep the page's order and the date headers bucket
  // on the same stamp; every other tab sorts by the sort state, so the
  // inbox's All and Reminders tabs stay on update recency even when a row
  // carries a notification stamp from a Signal page or a live delivery.
  const clientSort = createMemo((): SortConfig<SoupEntity>[] =>
    presetSortMethod() === 'notified_at'
      ? [SORT_CONFIGS.notified_at]
      : config().sortMethod?.() === 'touched_by_me'
        ? []
        : soup.sort.active()
  );

  const isClientPropertyGroup = createMemo(
    () =>
      !!props.extensions?.propertyGrouping &&
      groupByField()?.type === 'property'
  );

  // The group-by actually sent to the backend (drives the grouped queries).
  const serverGroupByField = createMemo(() =>
    isClientPropertyGroup() || groupByField()?.type === 'date'
      ? undefined
      : groupByField()
  );

  // The inbox surfaces channel threads the current user participates in —
  // the root sender, anyone who replied, or anyone @-mentioned — via the
  // `channelThreadParticipantId` filter, since soup otherwise only surfaces
  // whole channels.
  const isHomeView = () => activeListView() === 'home';

  const applyInboxFilter = (state: QueryState): QueryState => {
    const inboxes = inboxFilter();
    if (inboxes === undefined) return state;
    return {
      ...state,
      include: {
        ...state.include,
        emailLinkId: inboxes.length ? inboxes : [NIL_UUID],
      },
    };
  };

  const applyInboxThreadFilter = (state: QueryState): QueryState => {
    if (!isHomeView()) {
      return {
        ...state,
        include: { ...state.include, channelThreadId: [NIL_UUID] },
      };
    }

    const id = userId();
    if (!id) return state;
    return {
      ...state,
      include: {
        ...state.include,
        channelThreadParticipantId: [id],
      },
    };
  };

  // Unread/read/all filter for the inbox: injects the per-entity-type seen
  // filters ('all' leaves them unset). Matches the experimental inbox.
  const applyInboxReadFilter = (state: QueryState): QueryState => {
    if (!isHomeView()) return state;
    const filter = readFilter();
    if (filter === 'all') return state;
    const seen = filter === 'read';
    return {
      ...state,
      include: {
        ...state.include,
        documentSeen: seen,
        emailSeen: seen,
        channelSeen: seen,
        channelThreadSeen: seen,
        chatSeen: seen,
        folderSeen: seen,
        foreignEntitySeen: seen,
      },
    };
  };

  const applyViewFilters = (state: QueryState): QueryState => {
    let next = applyInboxFilter(state);
    next = applyInboxThreadFilter(next);
    next = applyInboxReadFilter(next);
    if (activeListView() === 'documents') {
      next = applyDocumentTabScope(next, activeTab(), userId());
    }
    return next;
  };

  const [searchText, setSearchText] = useEntryState<string>('search.text', {
    default: props.initialSearchText ?? '',
  });

  // The Search view's query holds its filters as typed operators. The search
  // service reads them beside a word; a query of operators alone, which it
  // refuses, lists through this view's feed with the filters they set.
  // An opener's tokens the field can't search by name stand for ids.
  const [searchBindings, setSearchBindings] = useEntryState<
    SearchOperatorBinding[]
  >('search.bindings', { default: [] });
  // A token edited or removed lets go of its ids for good.
  createEffect(
    on(searchText, (text) => {
      const kept = searchBindingsIn(text, searchBindings());
      if (kept.length !== searchBindings().length) setSearchBindings(kept);
    })
  );
  const [operatorLookup, setOperatorLookup] = createSignal<
    Accessor<SearchOperatorLookup> | undefined
  >();
  // A tag or channel name typed across words reads whole once the lookup
  // knows it, and as typed until then.
  const searchParts = createMemo(() => {
    if (activeListView() !== 'search' || !typedSearch()) return undefined;
    const lookup = operatorLookup();
    return searchQueryParts(
      searchText(),
      searchBindings(),
      undefined,
      lookup ? searchOperatorKnownNames(lookup()) : undefined
    );
  });
  const operatorNames = () => {
    const lookup = operatorLookup();
    return {
      ...(lookup ? lookup() : NO_SEARCH_OPERATOR_NAMES),
      taskStatusCategories: statusCategories(),
    };
  };
  // The types picked from Search's filter row go to the service as typed
  // search sends them, so the service narrows the kinds itself: the filters'
  // query can't leave tasks out of the documents. Two of them are
  // alternatives, as two typed `type:` are.
  const pickedTypeTokens = () => {
    if (activeListView() !== 'search') return '';
    return soup.predicates
      .orIds()
      .filter((id): id is SearchIndexId => id in SEARCH_INDEX_SEEDS)
      .flatMap((type) => searchTypeToken(type) ?? [])
      .join(' ');
  };
  // Words a minus leaves out need a word beside them, so until one is typed
  // nothing goes to the service.
  const serviceText = () => {
    const parts = searchParts();
    if (!parts) {
      const text = searchText();
      const tokens = pickedTypeTokens();
      return tokens && text.trim() ? `${tokens} ${text}` : text;
    }
    return parts.waitsForWord ? '' : searchServiceText(parts, operatorNames());
  };
  const provideOperatorLookup = (
    lookup: Accessor<SearchOperatorLookup> | undefined
  ) => setOperatorLookup(() => lookup);
  let searchFieldFocus: (() => void) | undefined;
  const provideSearchFieldFocus = (focus: (() => void) | undefined) => {
    searchFieldFocus = focus;
  };
  const operatorFilters = createMemo(() => {
    const parts = searchParts();
    const lookup = operatorLookup();
    if (!parts || parts.read.operators === 0 || !lookup) return undefined;
    return searchOperatorFilters(parts.read, operatorNames());
  });
  // The feed can't check channel senders or call speakers, the only senders
  // `from:` names here: a sender alone goes to the service, which lists what
  // they sent, and otherwise waits rather than listing every channel.
  const listsOperators = () => {
    const parts = searchParts();
    return (
      parts !== undefined &&
      searchServiceText(parts, operatorNames()) === '' &&
      operatorFilters() !== undefined &&
      !parts.read.groups.some((group) => group.name === 'from')
    );
  };
  // A name the operators give is still loading: the feed waits for it, and
  // the view shows it loading rather than finding nothing.
  const operatorNamesPending = () =>
    listsOperators() && operatorFilters()?.namesPending === true;
  // Bound tokens are left out of the service's text and go with the request
  // as filters by id, which it joins with the operators it reads.
  const boundFilters = createMemo(() => {
    const parts = searchParts();
    if (!parts || parts.bound.groups.length === 0) return undefined;
    // Bound values are ids; only names typed beside them need the lookup.
    return searchOperatorFilters(parts.bound, operatorNames());
  });

  const soupFilters = createMemo(() => {
    const operators = listsOperators() ? operatorFilters() : undefined;
    const state = operators
      ? withSearchOperatorQuery(
          queryFilters.state,
          searchOperatorQuery(operators)
        )
      : queryFilters.state;
    return { state: applyViewFilters(state), operators };
  });
  // Server-side filters change the result set without touching the client
  // predicates or sort, so they release held row positions too.
  soup.positions.scopeTo(soupFilters);

  const search = createSearchState({
    surface: () => activeListView() ?? 'soup',
    soup,
    filters: () => {
      const bound = boundFilters();
      return applyViewFilters(
        bound
          ? withSearchOperatorQuery(
              queryFilters.state,
              searchOperatorQuery(bound)
            )
          : queryFilters.state
      );
    },
    assignees: assigneeFilter,
    statusCategories,
    disableLocalSearch: () => config().disableLocalSearch ?? false,
    searchPaused: sourceSearchPaused,
    searchText,
    setSearchText,
    serviceText,
    nameText: () => searchParts()?.nameText ?? searchText(),
    leftOutWords: () => searchParts()?.leftOutWords ?? [],
    operatorIndexes: () => {
      const parts = searchParts();
      const filters = operatorFilters();
      return parts && filters
        ? searchNameMatchIndexes(parts.read, filters.indexes)
        : undefined;
    },
  });

  // Search lists nothing until there is something to search for.
  const searchAwaitingInput = () =>
    activeListView() === 'search' &&
    (searchWantsAWord(search.searchQuery.error) ||
      searchAwaitsInput({
        // Half-typed operators alone, or words a minus leaves out alone,
        // search for nothing yet.
        text: listsOperators() ? searchText() : serviceText(),
        state: queryFilters.state,
        activeFilterIds: soup.predicates.activeIds(),
        assigneeCount: assigneeFilter().length,
        preset: activePreset(),
      }));

  const initialize = (options: SoupViewInitializeOptions = {}) => {
    initializing = true;
    try {
      batch(() => {
        setConfig(options);

        const entryState = panel.handle.currentEntryState();
        const entryQuery = entryState?.['search.filters'] as Query | undefined;
        const view = activeListView();
        const tabId = view
          ? resolveTabId(
              view,
              (entryState?.['soup.tab'] as string | undefined) ??
                (filterPersistenceEnabled()
                  ? persistedActiveTabs()[view]
                  : undefined)
            )
          : undefined;
        if (tabId) setActiveTab(tabId);

        const persistedQuery =
          filterPersistenceEnabled() && view && tabId
            ? persistedQueryFor(view, tabId)
            : undefined;
        const entryPredicates = entryState?.['search.predicates'] as
          | SetPredicatesInput<string>
          | undefined;
        const savedPredicates =
          filterPersistenceEnabled() && view && tabId
            ? persistedPredicatesFor(view, tabId)
            : undefined;

        const filters = resolveInitialViewFilters({
          entry: { query: entryQuery, predicates: entryPredicates },
          persisted: { query: persistedQuery, predicates: savedPredicates },
          initial: {
            query: options.initialQuery,
            predicates: options.initialClientFilters,
          },
          preferInitialFilters: options.preferInitialFilters,
        });
        // Typed search holds its filters as operators, so only its preset
        // applies: filters an older entry or session picked would be hidden
        // from its field.
        const preset =
          view === 'search' && typedSearch()
            ? getViewPreset('search')
            : undefined;
        queryFilters.replace(
          preset ? (preset.filters ?? null) : (filters.query ?? null)
        );
        soup.predicates.set(
          preset ? (preset.clientFilters ?? {}) : (filters.predicates ?? {})
        );
        setSearchText(options.initialSearchText ?? '');
        setSearchBindings(options.initialSearchBindings ?? []);
        setEnabled(true);
      });
    } finally {
      initializing = false;
    }
  };
  // Typed search holds Search's filters in its field. When the flag turns it
  // on after Search opened, the filters its filter row picked go: the field
  // couldn't show them.
  createEffect(
    on(
      typedSearch,
      (typed) => {
        if (!typed || !enabled() || activeListView() !== 'search') return;
        const preset = getViewPreset('search');
        batch(() => {
          queryFilters.replace(preset?.filters ?? null);
          soup.predicates.set(preset?.clientFilters ?? {});
        });
      },
      { defer: true }
    )
  );

  const showSupportedForeignEntitiesFF = useFeatureFlag(
    enableSupportedSoupForeignEntities
  );
  // Create filter context for context-aware filter predicates
  const getFilterContext = (): FilterContext => ({
    userId: userId(),
    notificationSource,
    assignees: assigneeFilter(),
    taskStatusCategories: statusCategories(),
    taskStatusQuery: queryStateFrom(unwrap(store.state)),
    ...props.extensions?.filterContext?.(),
  });

  // This is temporary while we are experimenting/handling
  // the migration to graphql. We should not need this since
  // the items themselves have the notifications on them. Remove
  // when completely migrated
  const attachNotifications = (entity: EntityData) =>
    withEntityNotifications(entity, notificationSource, {
      scopeChannelThreads: isHomeView(),
    });

  // Active tag option ids and combine mode, used to gate optimistic websocket
  // inserts so an active tag filter is honored even on the grouped render path.
  const activeTagOptionIds = createMemo(() =>
    (queryFilters.state.include.tagFilters ?? []).map((t) => t.value)
  );
  const activeTagFilterMode = () =>
    queryFilters.state.include.tagFilterMode ?? 'any';

  // Live, not snapshotted: the cache membership filter reads `.current` when it
  // runs. Declared before the query hooks below, whose options accessors run
  // synchronously at setup. Written by `admittedByStatusFilter` once it exists.
  const admittedIds: { current: ReadonlySet<string> } = { current: new Set() };

  // Everything else the cache membership filter needs, read at options time so
  // the options accessor tracks it. The filter itself is built at module scope
  // so the cached query never retains this provider's scope.
  const filterSnapshot = (
    view: ListView | undefined
  ): SoupViewFilterSnapshot => ({
    view,
    tab: view === 'documents' ? activeTab() : undefined,
    userId: userId(),
    tagOptionIds: activeTagOptionIds(),
    tagFilterMode: activeTagFilterMode(),
    membership: config().membership,
    testPredicates: soup.predicates.test,
    filterContext: getFilterContext(),
    readFilter: readFilter(),
    admittedIds,
  });

  // The Soup query facade owns GraphQL eligibility and its error state. Its
  // urql implementation keeps loaded pages subscribed to the normalized cache.
  const itemsInput = () =>
    soupViewSoupInput({
      ...soupFilters(),
      ...soupSort(),
      groupBy: serverGroupByField(),
      taskStatusCategories: statusCategories(),
    });
  const itemsQuery = useSoupItemsQuery(
    () => itemsInput(),
    () => {
      const view = activeListView();
      // The clientFilters predicates can't separate signal from noise emails
      // (the email branch defers to the server), so importance tabs gate
      // websocket inserts row-side or the insert lands in both tabs. The
      // importance is captured from the same filter state the query key
      // compiles from, so a cached tab keeps gating by its own membership
      // after a tab switch.
      const emailImportance = queryFilters.state.include.emailImportance;
      return {
        enabled:
          enabled() &&
          !search.isSearching() &&
          !searchAwaitingInput() &&
          !operatorNamesPending(),
        showSupportedForeignEntities: showSupportedForeignEntitiesFF().enabled,
        onBeforeGraphqlRefresh: () => groupQueries.resetToInitialPage(),
        meta: {
          itemFilter: createSoupViewEntityFilter(filterSnapshot(view)),
          insertFilter: emailImportanceInsertFilter(emailImportance),
        },
      };
    }
  );

  // Reading `.data` on a cold TanStack query suspends the nearest <Suspense>.
  // Read loading first so a cold list leaves the view shell rendered.
  // A disabled query's data read suspends too, so Search skips it while it
  // waits for input or for the names its operators give.
  const itemsQueryData = () =>
    itemsQuery.isLoading || searchAwaitingInput() || operatorNamesPending()
      ? undefined
      : itemsQuery.data;
  const itemsQueryHasData = () =>
    itemsQueryData() !== undefined && !itemsQuery.isPlaceholderData;
  const itemsQueryError = () =>
    itemsQuery.error ?? nativeOfflineLoadError(itemsQueryHasData);

  const soupItemsSource = {
    data: itemsQueryData,
    error: itemsQueryError,
    hasData: itemsQueryHasData,
    isLoading: () => itemsQuery.isLoading,
    isFetching: () => itemsQuery.isFetching,
    isPlaceholderData: () => itemsQuery.isPlaceholderData,
    isFetchingNextPage: () => itemsQuery.isFetchingNextPage,
    isEnabled: () => itemsQuery.isEnabled,
    hasNextPage: () => itemsQuery.hasNextPage,
    fetchNextPage: () => itemsQuery.fetchNextPage(),
  };

  const itemsSource = () => soupItemsSource;

  const [chatsShownFor, setChatsShownFor] = createSignal<string>();
  // A search narrowed to one kind lists every chat, so nothing folds.
  const chatsNarrowed = () =>
    soup.predicates.orIds().some((id) => id in SEARCH_INDEX_SEEDS) ||
    operatorFilters()?.indexes?.length === 1;
  const chatsFolded = () =>
    chatsShownFor() !== search.localSearchText() && !chatsNarrowed();

  const featuredRows = ENABLE_FEATURED_SEARCH_RESULTS
    ? (() => {
        const reads = createMemo(() =>
          featuredRowReads(search.localFuzzyResults(), {
            searchView: activeListView() === 'search',
            text: search.localSearchText(),
            chatsFolded: chatsFolded(),
          })
        );
        const listed = useFeaturedRows(() => reads().listed);
        const unfolded = useFeaturedRows(() => reads().unfolded);
        return () => [...listed(), ...unfolded()];
      })()
    : () => [];

  const localDrafts = createLocalDraftSource(() => true);
  const localDraftRows = () => {
    const filters = applyViewFilters(queryFilters.state);
    if (!search.isSearching() && filters.emailView !== 'drafts') return [];
    return localDraftEntities(
      localDrafts
        .drafts()
        .filter((draft) => localDraftMatchesFilters(draft, filters))
    ).map((entity) => attachNotifications(entity)) as SoupEntity[];
  };
  const { searchQuery } = search;
  // A page can come back without a row but with a cursor: the service checks
  // a page of candidates and may keep none (`has:attachment` alone, when
  // recent mail has no attachment). Search reads on through such pages, a
  // few a load as Mail does, so it says it found nothing only at the end.
  // Each request reads on afresh: the text the service gets, the tokens bound
  // to ids, and the filters both lists go by.
  const searchPagesScope = createMemo(() => {
    const bound = boundFilters();
    let listInput: unknown = null;
    try {
      listInput = itemsInput();
    } catch {
      // The list reports a filter it can't read, and has no pages to read on.
    }
    return JSON.stringify([
      serviceText().trim(),
      bound ? searchOperatorQuery(bound) : null,
      listInput,
    ]);
  });
  const searchPages = advanceEmptyPages({
    scope: searchPagesScope,
    enabled: () =>
      enabled() &&
      activeListView() === 'search' &&
      !searchAwaitingInput() &&
      !operatorNamesPending(),
    ready: () =>
      search.isSearching()
        ? !search.isSearchServiceLoading() &&
          searchQuery.isSuccess &&
          !searchQuery.isPlaceholderData &&
          !searchQuery.isFetching
        : itemsQueryHasData() && !itemsQuery.isFetching && !itemsQuery.error,
    // The server's own rows: a page client filters empty is not one the
    // service cut short.
    rows: () =>
      (search.isSearching()
        ? search.serviceSearchResults()
        : (itemsQueryData()?.entities ?? [])
      ).map((entity) => entity.id),
    hasNextPage: () => searchPagesLeft(),
    loadMore: () =>
      search.isSearching()
        ? searchQuery.fetchNextPage()
        : itemsQuery.fetchNextPage(),
  });
  function searchPagesLeft() {
    return search.isSearching()
      ? searchQuery.isEnabled && searchQuery.hasNextPage
      : itemsQuery.isEnabled && itemsQuery.hasNextPage;
  }
  const readsOnEmptyPages = () => enabled() && activeListView() === 'search';
  // A page that fails on the way leaves pages to read: Search further
  // retries it rather than the list ending at nothing found.
  const searchPageFailed = () =>
    !!searchPages.error() ||
    (search.isSearching()
      ? searchQuery.isFetchNextPageError
      : itemsQuery.isFetchNextPageError);
  const searchStoppedShort = () =>
    readsOnEmptyPages() &&
    (searchPages.stoppedShort() || (searchPageFailed() && searchPagesLeft()));

  // While a new search reads on through pages that held none of its rows,
  // the last search's rows stay on screen, as they do while it loads.
  const readsOnWithoutRows = () =>
    readsOnEmptyPages() &&
    search.isSearching() &&
    searchPages.isFetching() &&
    search.serviceSearchResults().length === 0;
  // The operators and the request of the search whose rows are on screen,
  // set below once a search's rows are current.
  const [foundWith, setFoundWith] = createSignal(untrack(searchParts));
  const [foundScope, setFoundScope] = createSignal(untrack(searchPagesScope));
  // Only another search's rows stay: the same search reading on again (its
  // last row deleted) shows none.
  const readsOnForNewSearch = () =>
    readsOnWithoutRows() && foundScope() !== searchPagesScope();
  const shownServiceRows = createMemo<EntityData[]>((shown) => {
    const rows = search.serviceSearchResults();
    return rows.length === 0 && readsOnForNewSearch() ? shown : rows;
  }, []);

  const items = createMemo<SoupEntity[]>(
    (prev) => {
      const searching = search.isSearching();

      if (!searching) {
        if (searchAwaitingInput()) return [];
        const data = itemsSource().data();
        const extras = [
          ...(config().additionalEntities?.() ?? []),
          ...localDraftRows(),
        ];
        const extraEntities = extras.map((e) =>
          isWithNotification(e) ? e : attachNotifications(e)
        ) as SoupEntity[];

        if (!data) {
          // Query rebinding can temporarily produce no data without an
          // error; keep the previous rows to avoid a flash on back
          // navigation. Once the active query fails, those rows belong to
          // the previous query and must go so the load-error state can
          // render — only client-local rows remain valid.
          return itemsSource().error()
            ? extraEntities
            : deduplicateEntities([...extraEntities, ...prev]);
        }
        if (data.groups) return localDraftRows();

        const base = data.entities.map((e) =>
          isWithNotification(e) ? e : attachNotifications(e)
        ) as SoupEntity[];

        if (extraEntities.length === 0) return base;

        const extraIds = new Set(
          extraEntities.map((entity) => `${entity.type}:${entity.id}`)
        );
        return [
          ...extraEntities,
          ...base.filter(
            (entity) => !extraIds.has(`${entity.type}:${entity.id}`)
          ),
        ];
      }

      const local = withFeaturedRowData(
        search.localFuzzyResults(),
        featuredRows()
      );
      const service = shownServiceRows();

      const needle = search.searchText().toLowerCase();
      const recovery = localDraftRows().filter((entity) =>
        entity.name.toLowerCase().includes(needle)
      );
      const merged: SoupEntity[] = [...recovery, ...service, ...local];

      if (
        merged.length === 0 &&
        prev.length > 0 &&
        search.isLocalSearchSettling()
      ) {
        return prev;
      }

      for (let i = 0; i < merged.length; i++) {
        const entity = merged[i];
        if (isWithNotification(entity)) continue;
        merged[i] = attachNotifications(entity);
      }

      return merged;
    },
    [],
    {
      equals: false,
    }
  );

  // Ids that have matched the inbox status filter at some point during this
  // visit, so `entityMatchesReadFilter` can keep admitting a row after the user
  // reads it.
  //
  // A visit is one view/tab/filter combination: changing any of them starts a
  // new set, and returning a new object is what re-runs every consumer. An
  // effect that emptied the set in place would not — a plain Set notifies
  // nothing — and the list would keep rendering the previous visit's rows.
  // The memo also publishes the set to `admittedIds`, so the cache membership
  // filter reads it without holding this provider's reactive graph.
  const admittedByStatusFilter = createMemo<{
    scope: string;
    ids: Set<string>;
  }>((prev) => {
    const filter = readFilter();
    const scope = `${activeListView()}:${activeTab()}:${filter}`;
    const ids = prev?.scope === scope ? new Set(prev.ids) : new Set<string>();

    if (filter !== 'all' && isHomeView()) {
      const wantUnread = filter === 'unread';
      for (const entity of items()) {
        if (unreadFilterFn(entity) === wantUnread) ids.add(entity.id);
      }
    }

    admittedIds.current = ids;
    return { scope, ids };
  });

  const predicatesFor = (indexes: readonly string[] | undefined) =>
    (indexes ?? []).flatMap((id) =>
      soup.predicates.available.filter((candidate) => candidate.id === id)
    );
  // While the next search loads, Search keeps the last search's rows
  // (`keepRowsWhileSearching`). They stay filtered by the operators they were
  // found with, so a new `type:` doesn't empty the list before its own rows
  // arrive; the name matches for the new text go by the new operators.
  // The operators are taken once the service's rows are the current search's
  // (settled, not pending, not a placeholder; a cached search refetching in
  // the background is current), in an effect, after the query has taken in
  // the update that changed the search.
  const searchResultsCurrent = () =>
    search.isSearching() &&
    search.isServiceDebounceSettled() &&
    !search.searchQuery.isPending &&
    !search.searchQuery.isPlaceholderData &&
    !readsOnForNewSearch();
  createEffect(() => {
    if (!searchResultsCurrent()) return;
    setFoundWith(() => searchParts());
    setFoundScope(searchPagesScope());
  });
  // The rows the last search left on screen while the next one loads.
  const keptRowIds = createMemo(() => {
    if (
      activeListView() !== 'search' ||
      !search.isSearching() ||
      searchResultsCurrent()
    )
      return undefined;
    const kept = new Set(shownServiceRows().map((entity) => entity.id));
    // The new text's own name matches are the new search's.
    if (!search.isLocalSearchSettling()) {
      for (const entity of search.localFuzzyResults()) kept.delete(entity.id);
    }
    return kept;
  });
  const isKeptSearchRow = (id: string) => keptRowIds()?.has(id) ?? false;
  const keptSearchRows = () => {
    // The current search's rows go by its own operators at once, before the
    // effect records them.
    if (searchResultsCurrent()) return;
    const found = foundWith();
    if (!search.isSearching() || !found || found === searchParts()) return;
    return {
      ids: new Set(shownServiceRows().map((entity) => entity.id)),
      predicates: predicatesFor(searchResultIndexes(found.read)),
    };
  };

  const baseEntities = () => {
    let transformed = items();
    const ctx = getFilterContext();
    const tagOptionIds = activeTagOptionIds();
    const tagFilterMode = activeTagFilterMode();
    const statusFilter = readFilter();
    const homeView = isHomeView();
    // Only an active status filter on Home consults the admitted rows.
    const admitted =
      statusFilter !== 'all' && homeView
        ? admittedByStatusFilter().ids
        : new Set<string>();

    // The service resolved every name in the operators for its results; the
    // lookup's names narrow only what the view lists itself.
    const operators = operatorFilters();
    const parts = searchParts();
    const fromService = search.isSearching();
    const operatorIndexes = fromService
      ? parts && searchResultIndexes(parts.read)
      : operators?.indexes;
    if (
      fromService
        ? operatorIndexes?.length === 0
        : operators?.matchesNothing || operatorNamesPending()
    )
      return [];
    const operatorPredicates = predicatesFor(operatorIndexes);
    const kept = keptSearchRows();
    const typedFor = (entity: SoupEntity) =>
      kept?.ids.has(entity.id) ? kept.predicates : operatorPredicates;

    const next = [];
    for (const entity of transformed) {
      if (
        taskStatusMatchesQuery(
          entity,
          ctx.taskStatusQuery,
          ctx.taskStatusCategories
        ) === false
      )
        continue;
      if (!soup.predicates.test(entity, ctx)) {
        continue;
      }
      // The types `type:` and the other operators leave are alternatives.
      const typed = typedFor(entity);
      if (
        typed.length > 0 &&
        !typed.some((candidate) => candidate.predicate(entity, ctx))
      ) {
        continue;
      }
      if (!entityMatchesReadFilter(entity, statusFilter, homeView, admitted)) {
        continue;
      }
      if (!entityMatchesTagFilter(entity, tagOptionIds, tagFilterMode)) {
        continue;
      }
      next.push(entity);
    }

    transformed = deduplicateEntities(next);

    const sorts = clientSort();
    if (sorts.length > 0 && !search.isSearching()) {
      transformed.sort((a, b) => {
        for (const sort of sorts) {
          const result = sort.fn(a, b);
          if (result !== 0) return result;
        }
        return 0;
      });
    }

    if (search.isSearching()) return transformed;
    return soup.positions.apply(transformed);
  };

  // Search leads with its best few name matches and folds the other chats
  // behind one row, unless it is narrowed to one kind; other views feature
  // every name match.
  const featuredSearch = createLazyMemo(() => {
    if (!ENABLE_FEATURED_SEARCH_RESULTS || !search.isSearching()) return;
    const entities = baseEntities();
    if (activeListView() !== 'search')
      return {
        ...featureSearchResults(entities, search.featuredIds()),
        moreChats: [],
        shownChats: [],
      };
    const shown = new Set(entities.map((entity) => entity.id));
    const ranked = rankBestMatches(
      search.localFuzzyResults().filter((entity) => shown.has(entity.id)),
      search.localSearchText()
    );
    if (!chatsFolded())
      return {
        ...featureSearchResults(
          entities,
          [...ranked.best, ...ranked.moreChats],
          [],
          ranked.others
        ),
        moreChats: [],
        shownChats: chatsNarrowed() ? [] : ranked.moreChats,
      };
    return {
      ...featureSearchResults(
        entities,
        ranked.best,
        ranked.moreChats,
        ranked.others
      ),
      moreChats: ranked.moreChats,
      shownChats: [],
    };
  });
  const moreChatCount = () => featuredSearch()?.moreChats.length ?? 0;
  const shownChatIds = createMemo(
    () => featuredSearch()?.shownChats ?? [],
    [],
    { equals: arrayEquals }
  );
  const showMoreChats = () => setChatsShownFor(search.localSearchText());
  const hideMoreChats = () => setChatsShownFor(undefined);

  const entities = () => featuredSearch()?.entities ?? baseEntities();
  const featuredIds = createMemo(
    () => featuredSearch()?.featuredIds ?? [],
    [],
    {
      equals: arrayEquals,
    }
  );

  // Group readers test every row against this filter: rebuild it only when
  // the view's filter state changes, not on every query option read.
  const groupEntityFilter = createMemo(() =>
    createSoupViewEntityFilter(filterSnapshot(activeListView()))
  );

  const groupQueries = createGroupedSoupQueries({
    groupedPaging: () => itemsQuery.groupedPaging,
    initialPage: createMemo(() => {
      if (itemsSource().isPlaceholderData()) return;

      const data = itemsSource().data();
      const groups = data?.groups;
      const entitiesById = data?.entitiesById;
      if (!groups || !entitiesById) return;
      return { groups, entitiesById, cachedMail: data?.cachedMail };
    }),
    queryOptions: () => ({
      enabled:
        enabled() &&
        !search.isSearching() &&
        !searchAwaitingInput() &&
        !operatorNamesPending(),
      entityFilter: groupEntityFilter(),
    }),
  });

  const groupQueryFor = (groupKey: string) => groupQueries.map().get(groupKey);

  const fetchNextGroupPage = async (groupKey: string) => {
    await groupQueryFor(groupKey)?.fetchNextPage();
  };

  const isFetchingGroupPage = (groupKey: string) =>
    groupQueryFor(groupKey)?.isFetchingNextPage() ?? false;

  const hasNextGroupPage = (groupKey: string) =>
    groupQueryFor(groupKey)?.hasNextPage() ?? false;

  const groupPageError = (groupKey: string) =>
    groupQueryFor(groupKey)?.error() ?? null;

  const resolveGroupLabel = (key: string): string | undefined => {
    const field = groupByField();
    const definitionId =
      field?.type === 'property' ? field.propertyDefinitionId : '';
    return (
      props.extensions?.propertyGrouping?.label(key, definitionId) ??
      getPropertyOptionLabel(key)
    );
  };

  const buildGroupMeta = (group: ApiGroupMeta): GroupMeta => {
    const resolvedLabel = resolveGroupLabel(group.key) ?? group.label;
    return {
      key: group.key,
      value: group.key,
      label: resolvedLabel,
      count: group.totalCount,
      isExpanded: () => soup.grouping.isExpanded(group.key),
      toggle: () => soup.grouping.toggle(group.key),
    };
  };

  // Group key an entity falls under for a property grouping: the first
  // select-option id / entity-reference id, or '' for "Not set".
  const clientPropertyGroupKey = (
    entity: SoupEntity,
    propertyDefinitionId: string
  ): string => {
    const properties = 'properties' in entity ? (entity.properties ?? []) : [];
    const property = properties.find(
      (p) => p.definition.id === propertyDefinitionId
    );
    const value = property?.value;
    if (!value) return '';
    if (value.type === 'SelectOption' || value.type === 'Link') {
      const first = value.value[0];
      return typeof first === 'string' ? first : '';
    }
    if (value.type === 'EntityReference') {
      const first = value.value[0];
      return first && typeof first === 'object' && 'entity_id' in first
        ? String(first.entity_id)
        : '';
    }
    return '';
  };

  const builtRows = createMemo((): SoupRow[] => {
    if (searchAwaitingInput()) return [];
    const field = groupByField();
    const groups = itemsSource().data()?.groups;

    // Client-side property grouping (Customers view): bucket the flat
    // (paginated) list by property value; option order comes from the
    // statically-known stage options, then label, with "Not set" last.
    if (enabled() && isClientPropertyGroup() && !search.isSearching()) {
      const definitionId =
        field?.type === 'property' ? field.propertyDefinitionId : '';
      // Stage grouping resolves through the active deal-stage set so legacy
      // system-stage values land in the matching custom-stage bucket.
      const buckets = new Map<string, SoupEntity[]>();
      for (const entity of entities()) {
        const key =
          props.extensions?.propertyGrouping?.value(entity, definitionId) ??
          clientPropertyGroupKey(entity, definitionId);
        const bucket = buckets.get(key);
        if (bucket) {
          bucket.push(entity);
        } else {
          buckets.set(key, [entity]);
        }
      }

      const stageOrder =
        props.extensions?.propertyGrouping?.order(definitionId) ?? [];
      const order = [...buckets.keys()].sort((a, b) => {
        if (a === '') return 1;
        if (b === '') return -1;
        const aStage = stageOrder.indexOf(a);
        const bStage = stageOrder.indexOf(b);
        if (aStage !== -1 || bStage !== -1) {
          return (
            (aStage === -1 ? stageOrder.length : aStage) -
            (bStage === -1 ? stageOrder.length : bStage)
          );
        }
        const aLabel = resolveGroupLabel(a) ?? a;
        const bLabel = resolveGroupLabel(b) ?? b;
        return aLabel.localeCompare(bLabel);
      });

      const groupedRows: SoupRow[] = [];
      let index = 0;
      for (const key of order) {
        const groupEntities = buckets.get(key)!;
        const groupMeta: GroupMeta = {
          key,
          value: key,
          label: key === '' ? 'Not set' : (resolveGroupLabel(key) ?? key),
          count: groupEntities.length,
          isExpanded: () => soup.grouping.isExpanded(key),
          toggle: () => soup.grouping.toggle(key),
        };
        groupedRows.push(
          soup.buildRow({
            id: `header:${key}`,
            index: index++,
            original: groupEntities[0],
            group: groupMeta,
            isGrouped: true,
          })
        );
        for (const entity of groupEntities) {
          groupedRows.push(
            soup.buildRow({
              id: entity.id,
              index: index++,
              original: entity,
              group: groupMeta,
            })
          );
        }
      }
      return groupedRows;
    }

    // Client-side date grouping: reuse the single flat (paginated) list and
    // regenerate date buckets from whatever's loaded — no per-group fetching.
    if (enabled() && isClientDateGroup() && !search.isSearching()) {
      const all = entities();
      const buckets = new Map<
        string,
        { label: string; entities: SoupEntity[] }
      >();
      const order: string[] = [];
      const now = new Date();
      // Under the inbox's notified sort a row belongs to the day it was last
      // notified about, not the day its content last changed — otherwise a
      // fresh comment on a stale task sits under "Yesterday" while sorting
      // as today's.
      const bucketOnNotification =
        clientSort()[0]?.id === SORT_CONFIGS.notified_at.id;

      for (const entity of all) {
        const ts =
          (bucketOnNotification ? entity.notifiedAt : undefined) ??
          soup.positions.sortTs(entity.id) ??
          entity.sortTs ??
          entity.updatedAt ??
          entity.createdAt;
        const bucket = dateBucket(ts, now);
        let group = buckets.get(bucket.key);

        if (!group) {
          group = { label: bucket.label, entities: [] };
          buckets.set(bucket.key, group);
          order.push(bucket.key);
        }

        group.entities.push(entity);
      }

      const dateRows: SoupRow[] = [];
      let index = 0;
      for (const key of order) {
        const group = buckets.get(key)!;
        const groupMeta: GroupMeta = {
          key,
          value: key,
          label: group.label,
          count: group.entities.length,
          isExpanded: () => soup.grouping.isExpanded(key),
          toggle: () => soup.grouping.toggle(key),
        };
        dateRows.push(
          soup.buildRow({
            id: `header:${key}`,
            index: index++,
            original: group.entities[0],
            group: groupMeta,
            isGrouped: true,
          })
        );
        for (const entity of group.entities) {
          dateRows.push(
            soup.buildRow({
              id: entity.id,
              index: index++,
              original: entity,
              group: groupMeta,
            })
          );
        }
      }
      return dateRows;
    }

    if (!enabled() || !field || !groups || search.isSearching()) {
      return entities().map((entity, index) =>
        soup.buildRow({ id: entity.id, index, original: entity })
      );
    }

    const result: SoupRow[] = [];
    let globalIndex = 0;
    // Local working copies have no server group membership yet. Keep them
    // discoverable, subject to the same filters as the flat Drafts view.
    const recovery = entities();
    const recoveryIds = new Set(
      recovery.map((entity) => `${entity.type}:${entity.id}`)
    );
    if (recovery.length) {
      const key = 'local-email-drafts';
      const group: GroupMeta = {
        key,
        value: key,
        label: 'Saved on this device',
        count: recovery.length,
        isExpanded: () => soup.grouping.isExpanded(key),
        toggle: () => soup.grouping.toggle(key),
      };
      result.push(
        soup.buildRow({
          id: `header:${key}`,
          index: globalIndex++,
          original: recovery[0],
          group,
          isGrouped: true,
        })
      );
      for (const entity of recovery)
        result.push(
          soup.buildRow({
            id: entity.id,
            index: globalIndex++,
            original: entity,
            group,
          })
        );
    }

    for (const apiGroup of groups) {
      const groupMeta = buildGroupMeta(apiGroup);
      const groupData = groupQueryFor(apiGroup.key)?.data();
      const groupEntities =
        groupData?.entities
          ?.map(
            (entity) =>
              (isWithNotification(entity)
                ? entity
                : attachNotifications(entity)) as SoupEntity
          )
          .filter(
            (entity) => !recoveryIds.has(`${entity.type}:${entity.id}`)
          ) ?? [];

      const firstEntity = groupEntities[0];
      if (!firstEntity) continue;

      result.push(
        soup.buildRow({
          id: `header:${apiGroup.key}`,
          index: globalIndex++,
          original: firstEntity,
          group: groupMeta,
          isGrouped: true,
        })
      );

      for (const entity of groupEntities) {
        result.push(
          soup.buildRow({
            id: entity.id,
            index: globalIndex++,
            original: entity,
            group: groupMeta,
          })
        );
      }

      if (!hasNextGroupPage(apiGroup.key)) continue;

      const lastEntity = groupEntities[groupEntities.length - 1];
      result.push(
        soup.buildRow({
          id: `loadmore:${apiGroup.key}`,
          index: globalIndex++,
          original: lastEntity,
          group: groupMeta,
          isLoadMore: true,
        })
      );
    }

    return result;
  });

  const searchSourceHasData = () =>
    (searchQuery.data !== undefined && !searchQuery.isPlaceholderData) ||
    (!searchQuery.isPlaceholderData && entities().length > 0);
  const searchSourceError = () =>
    searchWantsAWord(searchQuery.error)
      ? null
      : ((searchQuery.error as Error | null) ??
        nativeOfflineLoadError(searchSourceHasData));
  const hasLocalRecoveryRows = () => {
    const ids = new Set(localDraftRows().map((entity) => entity.id));
    return entities().some(
      (entity) => entity.type === 'email' && ids.has(entity.id)
    );
  };

  const context = {
    extensions: props.extensions,
    soup,
    initialize,
    isKeptSearchRow,
    source: {
      data: entities,
      deferRowInteractions: () => !search.isSearching(),
      cachedMail: () =>
        !search.isSearching() && itemsQueryData()?.cachedMail === true,
      error: () =>
        search.isSearching() ? searchSourceError() : itemsSource().error(),
      hasData: () =>
        search.isSearching()
          ? searchSourceHasData()
          : itemsSource().hasData() ||
            hasLocalRecoveryRows() ||
            // Rows retained across a query rebind count as data so the view
            // doesn't flash, but once the query errors only client-local
            // rows remain and must not suppress the load-error state.
            (!itemsSource().error() &&
              !itemsSource().isPlaceholderData() &&
              entities().length > 0),
      isLoading: () => itemsSource().isLoading() || operatorNamesPending(),
      isFetching: () =>
        itemsSource().isFetching() ||
        searchQuery.isFetching ||
        operatorNamesPending() ||
        searchPages.isFetching(),
      isPlaceholderData: () =>
        itemsSource().isPlaceholderData() && !search.isSearching(),
      // Pages read for a search with no rows yet are its search, not more of
      // a list.
      isFetchingNextPage: () =>
        !readsOnWithoutRows() &&
        (itemsSource().isFetchingNextPage() ||
          searchQuery.isFetchingNextPage ||
          searchPages.isFetching()),
      hasNextPage: () => {
        if (!enabled()) return false;

        return (
          (itemsSource().isEnabled() && itemsSource().hasNextPage()) ||
          (searchQuery.isEnabled && searchQuery.hasNextPage)
        );
      },
      stoppedShort: searchStoppedShort,
      readingOn: () => readsOnEmptyPages() && searchPages.isFetching(),
      readScope: searchPagesScope,
      fetchNextPage: async () => {
        if (!enabled()) return;
        if (readsOnEmptyPages()) {
          await searchPages.loadMore();
          return;
        }

        await Promise.all([
          itemsSource().isEnabled() ? itemsSource().fetchNextPage() : undefined,
          searchQuery.isEnabled ? searchQuery.fetchNextPage() : undefined,
        ]);
      },
      refresh: async () => {
        if (!enabled()) return;

        resetToInitialPage();

        // Reconcile everything else in the background. Awaiting it would hold
        // the caller (mobile pull-to-refresh) hostage to every active soup
        // query in the app — other mounted panels refetch their whole page
        // chain one request at a time — and would let an unrelated view's
        // failure report the visible refresh as failed.
        void queryClient
          .invalidateQueries({ queryKey: soupKeys._def })
          .catch(() => undefined);

        // Only the visible list decides the outcome. It throws on refetch
        // failure, so pull-to-refresh can tell "nothing came back" apart from
        // "still on its way" instead of retracting as if it had succeeded.

        // Search renders its own results and disables the items query, whose
        // refresh then no-ops — awaiting that would settle as success without
        // anything on screen having been refetched.
        if (search.isSearching()) {
          await search.refresh();
          return;
        }

        // urql pages sit outside the TanStack invalidation above.
        await itemsQuery.refresh();
      },
    },
    items,
    rows: soup.rows,
    searchText: search.searchText,
    typedSearch,
    searchAwaitingInput,
    setSearchText: search.setSearchText,
    searchBindings,
    setSearchBindings,
    searchPaused: sourceSearchPaused,
    setSearchPaused,
    featuredIds,
    moreChatCount,
    shownChatIds,
    provideOperatorLookup,
    searchOperatorLookup: () => operatorLookup()?.(),
    focusSearchField: () => searchFieldFocus?.(),
    provideSearchFieldFocus,
    showMoreChats,
    hideMoreChats,
    isSearchServiceLoading: () =>
      search.isSearchServiceLoading() || readsOnWithoutRows(),
    isLocalSearchSettling: search.isLocalSearchSettling,
    queryFilters,
    restorePersistedQueryFilters,
    restorePersistedPredicates,
    tagFilter,
    filterByTag,
    assigneeFilter,
    setAssigneeFilter,
    inboxFilter,
    setInboxFilter,
    activeTab,
    setActiveTab,
    clientSort,
    getPersistedActiveTab,
    readFilter,
    setReadFilter,
    groupByField,
    fetchNextGroupPage,
    isFetchingGroupPage,
    hasNextGroupPage,
    groupPageError,
  };

  return { context, rows: builtRows };
};

export const SoupViewStateProvider: FlowComponent<{
  state: ReturnType<typeof createSoupViewState>;
}> = (props) => (
  <SoupViewContext.Provider value={props.state.context}>
    {props.children}
    <Suspense>
      <SyncWithSoup soup={props.state.context.soup} rows={props.state.rows()} />
    </Suspense>
  </SoupViewContext.Provider>
);

export const SoupViewContextProvider: FlowComponent<
  SoupViewContextProviderProps
> = (props) => {
  const state = createSoupViewState(props);
  return (
    <SoupViewStateProvider state={state}>
      {props.children}
    </SoupViewStateProvider>
  );
};

interface SyncWithSoupProps {
  soup: SoupState;
  rows: SoupRow[];
}

const SyncWithSoup = (props: SyncWithSoupProps) => {
  createRenderEffect(on(() => props.rows, props.soup.setRows));

  return null;
};
