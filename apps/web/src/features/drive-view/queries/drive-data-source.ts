import { createSoupRowStore } from '@app/features/soup/collection/row-store';
import { buildFlatSoupRows } from '@app/features/soup/collection/rows';
import { withEntityNotifications } from '@app/features/soup/entity-notifications';
import {
  createTagFacetContext,
  NIL_UUID,
  tagFacetReady,
  testFacets,
} from '@app/features/soup/filters';
import {
  createSearchState,
  createSoupFreshSearch,
  nameFuzzySearchFilter,
  type SoupSearchPoolEntry,
  useOptionalSearchContext,
} from '@app/features/soup/search';
import { arrayEquals } from '@core/util/compareUtils';
import { fireAndForget } from '@core/util/fireAndForget';
import type { EntityData } from '@entity';
import type { CacheHost } from '@graphql-cache/host/types';
import type { NotificationSource } from '@notifications';
import {
  balancedOr,
  soupEntityKey,
  soupFiltersForKind,
} from '@queries/soup/graphql/entity-input';
import {
  type SoupEntityFilter,
  type SoupItemsQuery,
  useSoupItemsQuery,
} from '@queries/soup/items';
import type { TagSetResponse } from '@service-properties/generated/schemas/tagSetResponse';
import { startOfDay } from 'date-fns';
import { ResultAsync } from 'neverthrow';
import {
  type Accessor,
  createMemo,
  createRenderEffect,
  createSignal,
  on,
  onCleanup,
} from 'solid-js';
import type {
  DriveListSource,
  DriveSelection,
  DriveSharedSection,
} from '../context/drive-source';
import {
  DRIVE_SHARE_SOURCE_FACET_ID,
  driveShareScopeFromFacet,
} from '../core/drive-share-provenance';
import type { DriveSortDirection } from '../core/drive-view-mode';
import { DRIVE_FACETS, type DriveFacetContext } from '../filters/drive-facets';
import {
  buildDriveCatalogSearchInput,
  buildDriveSoupInput,
} from './drive-query';
import {
  driveEntityMatchesLocation,
  orderDriveEntities,
} from './drive-results';
import { buildDriveSearchRequest } from './drive-search';

// Cached query meta outlives the view, so these filters are built at module
// scope over plain snapshots and cannot retain the data source's scope.

// Inserted rows carry no attachment status. Let a scoped server refetch admit
// them rather than inserting an unverifiable document.
function driveInsertFilter(current: DriveSelection): SoupEntityFilter {
  return (entity) => current.scope === 'all' || entity.type !== 'document';
}

const isCatalogEntity: SoupEntityFilter = (entity) =>
  entity.type === 'database' || entity.type === 'form';

function driveItemFilter(
  current: DriveSelection,
  viewer: string | undefined,
  context: DriveFacetContext,
  allowCrossOwnerCreatorFilter: boolean,
  hideProjectBackingFolders: boolean
): SoupEntityFilter {
  return (entity) =>
    driveEntityMatchesLocation(entity, current, viewer, {
      allowCrossOwnerCreatorFilter,
      hideProjectBackingFolders,
    }) && testFacets(current.facets, DRIVE_FACETS, entity, context);
}

type SharedSectionScope = DriveSharedSection['scope'];

/** The selection one Shared with me section asks the server for. */
function withShareSource(
  current: DriveSelection,
  scope: SharedSectionScope
): DriveSelection {
  return {
    ...current,
    facets: { ...current.facets, [DRIVE_SHARE_SOURCE_FACET_ID]: [scope] },
  };
}

/**
 * The redesign's Shared with me (All) without a search reads one query per
 * section, each filtered on the server by how items were shared, so each
 * section pages on its own. Text search has no share-source filter, and
 * flag-off Drive keeps its single feed.
 */
function readsSharedSections(
  current: DriveSelection,
  redesignEnabled: boolean
): boolean {
  return (
    redesignEnabled &&
    current.location.kind === 'tab' &&
    current.location.tab === 'shared' &&
    driveShareScopeFromFacet(current.facets[DRIVE_SHARE_SOURCE_FACET_ID]) ===
      'all' &&
    !current.search.trim()
  );
}

/** A section's loaded rows, none while a placeholder stands in. */
function sectionEntities(query: SoupItemsQuery): EntityData[] {
  if (query.isPending || query.isPlaceholderData) return [];
  return query.data?.entities ?? [];
}

/** Cache surface needed to verify attachment membership for local search hits. */
export type DriveSearchCacheHost = Pick<
  CacheHost,
  'entityFilter' | 'onCacheChanged'
> & {
  onCacheGenerationChanged: (listener: () => void) => () => void;
};

type AttachmentScope = Exclude<DriveSelection['scope'], 'all'>;

type ScopedDocumentSnapshot = {
  readonly scope: AttachmentScope;
  readonly generation: number;
  readonly ids: readonly string[];
};

// Baseline rows carry a sort value only for rows whose membership the cache
// cannot decide, and those are dropped; a fixed value keeps requests stable.
const UNUSED_SORT_TIMESTAMP = '1970-01-01T00:00:00.000Z';
const NO_DOCUMENT_IDS: readonly string[] = [];
const EMPTY_DOCUMENT_IDS: ReadonlySet<string> = new Set();
// Local search surfaces at most 3 featured non-channel rows; checking the top
// 64 ranked document name matches leaves headroom for non-matching rows in the
// opposite attachment scope without growing with the account.
const MAX_SCOPED_DOCUMENT_CHECKS = 64;
const UUID_PATTERN =
  /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
// Quick Access emits 'note' for markdown and 'document', 'snippet' or 'skill'
// for binary files, snippets and skills.
const DOCUMENT_SEARCH_BUCKETS: ReadonlySet<string> = new Set([
  'document',
  'note',
  'snippet',
  'skill',
]);

function scopedDocumentFilter(
  ids: readonly string[],
  isEmailAttachment: boolean
) {
  // The cache seeks an exact-value list of 2+ IDs directly by index, whereas a
  // single ID falls through the sort window; pad a lone ID with NIL_UUID.
  const paddedIds = ids.length === 1 ? [...ids, NIL_UUID] : ids;
  const idExpr = balancedOr(paddedIds.map((id) => ({ literal: { id } })));
  if (!idExpr) return undefined;
  return soupFiltersForKind(
    {
      documentFilter: {
        and: {
          left: idExpr,
          right: { literal: { isEmailAttachment } },
        },
      },
    },
    'GraphqlSoupDocument'
  );
}

/**
 * Evaluates bounded document IDs against the GraphQL cache's local
 * `isEmailAttachment` predicate projection, dropping retained keys whose
 * projection lacks attachment facts (for example a document record seeded from
 * a Mail attachment open before list or sync projection facts arrive).
 */
function createScopedDocumentIds(options: {
  scope: Accessor<AttachmentScope | undefined>;
  documentIds: Accessor<readonly string[]>;
  host: Accessor<DriveSearchCacheHost | undefined>;
  projectionSupported: Accessor<boolean>;
}): Accessor<ReadonlySet<string>> {
  const [snapshot, setSnapshot] = createSignal<ScopedDocumentSnapshot>();
  const [generation, setGeneration] = createSignal(0);
  const [cacheEpoch, setCacheEpoch] = createSignal(0);
  const activeHost = createMemo(() =>
    options.scope() ? options.host() : undefined
  );

  let hasRetained = false;
  let evaluated:
    | {
        readonly host: DriveSearchCacheHost;
        readonly scope: AttachmentScope;
        readonly generation: number;
        readonly epoch: number;
        readonly checked: ReadonlySet<string>;
      }
    | undefined;

  createRenderEffect(
    on(activeHost, (currentHost) => {
      hasRetained = false;
      evaluated = undefined;
      if (!currentHost) return;
      const unsubscribeChanges = currentHost.onCacheChanged(
        (_revision, changes) => {
          const buckets = changes?.searchChangedBuckets;
          if (
            buckets !== undefined &&
            !buckets.some((bucket) => DOCUMENT_SEARCH_BUCKETS.has(bucket)) &&
            !hasRetained
          )
            return;
          setCacheEpoch((value) => value + 1);
        },
        { includeHydration: true }
      );
      const unsubscribeGeneration = currentHost.onCacheGenerationChanged(() => {
        hasRetained = false;
        evaluated = undefined;
        setGeneration((value) => value + 1);
        setSnapshot(undefined);
      });
      onCleanup(() => {
        unsubscribeChanges();
        unsubscribeGeneration();
      });
    })
  );

  createRenderEffect(
    on(
      [
        options.scope,
        options.documentIds,
        activeHost,
        options.projectionSupported,
        generation,
        cacheEpoch,
      ],
      ([
        currentScope,
        rawIds,
        currentHost,
        supported,
        currentGeneration,
        currentEpoch,
      ]) => {
        const ids = rawIds.filter((id) => UUID_PATTERN.test(id));
        if (!currentScope || !currentHost || !supported || ids.length === 0) {
          evaluated = undefined;
          hasRetained = false;
          setSnapshot(undefined);
          return;
        }
        const lastEvaluated = evaluated;
        if (
          lastEvaluated &&
          lastEvaluated.host === currentHost &&
          lastEvaluated.scope === currentScope &&
          lastEvaluated.generation === currentGeneration &&
          lastEvaluated.epoch === currentEpoch &&
          ids.every((id) => lastEvaluated.checked.has(id))
        ) {
          return;
        }
        const filters = scopedDocumentFilter(
          ids,
          currentScope === 'attachments'
        );
        if (!filters) return;
        const controller = new AbortController();
        let active = true;
        onCleanup(() => {
          active = false;
          controller.abort();
        });
        const keyEntries = ids.flatMap((id) => {
          const key = soupEntityKey({ type: 'document', id });
          return key ? [{ id, key }] : [];
        });
        const checkDocuments = async () => {
          const result = await ResultAsync.fromPromise(
            currentHost.entityFilter(
              {
                filters,
                sortMethod: 'UPDATED_AT',
                sortDirection: 'DESC',
                limit: 1,
                baseline: keyEntries.map(({ key }) => ({
                  key,
                  sortTimestamp: UNUSED_SORT_TIMESTAMP,
                })),
              },
              { priority: 'typed-search', signal: controller.signal }
            ),
            (cause) => cause
          );
          if (!active || controller.signal.aborted) return;
          if (result.isErr() || result.value.kind !== 'reconciled') {
            evaluated = undefined;
            hasRetained = false;
            setSnapshot({
              scope: currentScope,
              generation: currentGeneration,
              ids: NO_DOCUMENT_IDS,
            });
            return;
          }
          const retained = new Set(result.value.retainedKeys);
          const members = new Set(result.value.keys);
          for (const key of retained) members.delete(key);
          hasRetained = keyEntries.some(({ key }) => retained.has(key));
          evaluated = {
            host: currentHost,
            scope: currentScope,
            generation: currentGeneration,
            epoch: currentEpoch,
            checked: new Set(ids),
          };
          const admitted = keyEntries
            .filter(({ key }) => members.has(key))
            .map(({ id }) => id);
          setSnapshot((previous) =>
            previous &&
            previous.scope === currentScope &&
            previous.generation === currentGeneration &&
            arrayEquals(previous.ids, admitted)
              ? previous
              : {
                  scope: currentScope,
                  generation: currentGeneration,
                  ids: admitted,
                }
          );
        };
        fireAndForget(checkDocuments(), 'drive-local-search');
      }
    )
  );

  return createMemo((): ReadonlySet<string> => {
    const currentScope = options.scope();
    const currentSnapshot = snapshot();
    if (
      !currentScope ||
      !currentSnapshot ||
      currentSnapshot.scope !== currentScope ||
      currentSnapshot.generation !== generation()
    ) {
      return EMPTY_DOCUMENT_IDS;
    }
    return new Set(currentSnapshot.ids);
  });
}

/** Query, local/service search and row assembly owned by Drive. */
export function createDriveDataSource(options: {
  selection: Accessor<DriveSelection>;
  /** Whether the redesigned workspace renders this source. */
  redesignEnabled?: Accessor<boolean>;
  /** When true, hides project-backed folders (used when enable-project-folders is off). */
  hideProjectBackingFolders?: Accessor<boolean>;
  /** The redesign's sort direction; Soup reads it for a name sort. */
  sortDirection?: Accessor<DriveSortDirection>;
  userId: Accessor<string | undefined>;
  myAgentIds?: Accessor<readonly string[]>;
  teamAgentIds?: Accessor<readonly string[]>;
  tagSets: Accessor<readonly TagSetResponse[]>;
  tagSetsReady: Accessor<boolean>;
  notificationSource: NotificationSource;
  cacheHost?: Accessor<DriveSearchCacheHost | undefined>;
  projectionSupported?: Accessor<boolean>;
}): DriveListSource {
  const { selection, userId, notificationSource } = options;
  const allowCrossOwnerCreatorFilter = () =>
    options.redesignEnabled?.() ?? false;
  const hideProjectBackingFolders = () =>
    options.hideProjectBackingFolders?.() ?? false;

  const isDedicatedTab = () => {
    const loc = selection().location;
    return loc.kind === 'tab' && (loc.tab === 'starred' || loc.tab === 'trash');
  };
  const isSearching = createMemo(
    () => Boolean(selection().search.trim()) && !isDedicatedTab()
  );
  const entityPool = useOptionalSearchContext()?.entityPool(isSearching);
  const todayAnchor = startOfDay(new Date());

  const facetContext = createMemo<DriveFacetContext>(() => ({
    ...createTagFacetContext(options.tagSets()),
    userId: userId(),
    myAgentIds: options.myAgentIds?.(),
    teamAgentIds: options.teamAgentIds?.(),
    now: todayAnchor,
  }));

  const facetsReady = () =>
    tagFacetReady(selection().facets, options.tagSetsReady());

  const query = useSoupItemsQuery(
    () =>
      buildDriveSoupInput({
        selection: selection(),
        userId: userId(),
        facetContext: facetContext(),
        allowCrossOwnerCreatorFilter: allowCrossOwnerCreatorFilter(),
        excludeTasksInFolder: !hideProjectBackingFolders(),
        nameSortDirection: options.redesignEnabled?.()
          ? options.sortDirection?.()
          : undefined,
      }),
    () => {
      // Bind optimistic cache membership to this query, not a later location.
      const current = selection();

      const viewer = userId();

      const context = facetContext();

      const crossOwner = allowCrossOwnerCreatorFilter();
      const hideBacking = hideProjectBackingFolders();

      const isDedicatedTab =
        current.location.kind === 'tab' &&
        (current.location.tab === 'starred' ||
          current.location.tab === 'trash');

      return {
        enabled:
          Boolean(viewer) &&
          facetsReady() &&
          !current.search.trim() &&
          !isDedicatedTab &&
          !readsSharedSections(current, crossOwner),
        // Folder contents mix email with indexed project members. Seed the
        // latter locally without narrowing the authoritative server request.
        graphqlLocalReconciliation:
          current.location.kind === 'folder' && current.location.id
            ? 'without-email'
            : undefined,
        meta: {
          insertFilter: driveInsertFilter(current),
          itemFilter: driveItemFilter(
            current,
            viewer,
            context,
            crossOwner,
            hideBacking
          ),
        },
      };
    }
  );

  // Cold REST data suspends; keep the shell and its controls available.
  const queryData = () => (query.isPending ? undefined : query.data);

  const createSharedSection = (scope: SharedSectionScope) => {
    const sectionSelection = () => withShareSource(selection(), scope);
    const sectionQuery = useSoupItemsQuery(
      () =>
        buildDriveSoupInput({
          selection: sectionSelection(),
          userId: userId(),
          facetContext: facetContext(),
          allowCrossOwnerCreatorFilter: allowCrossOwnerCreatorFilter(),
          nameSortDirection: options.sortDirection?.(),
        }),
      () => {
        const current = sectionSelection();
        const viewer = userId();
        return {
          enabled: Boolean(viewer) && facetsReady() && sharedSections(),
          meta: {
            insertFilter: driveInsertFilter(current),
            itemFilter: driveItemFilter(
              current,
              viewer,
              facetContext(),
              allowCrossOwnerCreatorFilter(),
              hideProjectBackingFolders()
            ),
          },
        };
      }
    );
    const ids = createMemo(
      () => new Set(sectionEntities(sectionQuery).map((entity) => entity.id))
    );
    const section: DriveSharedSection = {
      scope,
      has: (id) => ids().has(id),
      hasMore: () => sectionQuery.hasNextPage,
      isLoading: () =>
        sectionQuery.isLoading ||
        (sectionQuery.isFetching && !sectionQuery.hasPageData),
      isLoadingMore: () => sectionQuery.isFetchingNextPage,
      failed: () => Boolean(sectionQuery.error) && !sectionQuery.isFetching,
      loadMore: async () => {
        if (sectionQuery.isFetching) return;
        if (sectionQuery.error && !sectionQuery.isFetchNextPageError)
          await sectionQuery.refresh();
        else if (sectionQuery.hasNextPage) await sectionQuery.fetchNextPage();
        else return;
        // A failed page can resolve instead of rejecting.
        if (sectionQuery.error) throw sectionQuery.error;
      },
    };
    return { query: sectionQuery, section };
  };

  const sharedSections = () =>
    readsSharedSections(selection(), allowCrossOwnerCreatorFilter());
  const directSection = createSharedSection('direct');
  const teamSection = createSharedSection('team_or_channel');
  const sectionQueries = [directSection.query, teamSection.query];

  // An item both sections list (a cached list re-evaluated locally, before
  // the server answers again) shows once, under Direct: the server lists an
  // item shared both ways only there.
  const sectionRows = () => {
    const direct = sectionEntities(directSection.query);
    const listed = new Set(direct.map((entity) => entity.id));
    return [
      ...direct,
      ...sectionEntities(teamSection.query).filter(
        (entity) => !listed.has(entity.id)
      ),
    ];
  };

  const matchesFacets = (entity: EntityData) =>
    testFacets(selection().facets, DRIVE_FACETS, entity, facetContext());

  const locationPool = createMemo<SoupSearchPoolEntry[]>(() => {
    if (!isSearching()) return [];
    const current = selection();
    const viewer = userId();
    const crossOwner = allowCrossOwnerCreatorFilter();
    const hideBacking = hideProjectBackingFolders();
    return (entityPool?.() ?? []).filter(
      ({ data: entity }) =>
        driveEntityMatchesLocation(entity, current, viewer, {
          allowCrossOwnerCreatorFilter: crossOwner,
          hideProjectBackingFolders: hideBacking,
        }) && matchesFacets(entity)
    );
  });

  const attachmentScope = createMemo<AttachmentScope | undefined>(() => {
    if (!isSearching()) return undefined;
    const currentScope = selection().scope;
    return currentScope === 'all' ? undefined : currentScope;
  });

  const matchedDocumentIds = createMemo<readonly string[]>(
    () => {
      const currentScope = attachmentScope();
      const queryText = selection().search.trim();
      if (!currentScope || !queryText) return NO_DOCUMENT_IDS;
      const documents = locationPool().filter(
        (entry) => entry.data.type === 'document'
      );
      if (documents.length === 0) return NO_DOCUMENT_IDS;
      const ranked = createSoupFreshSearch(userId())(documents, queryText);
      const matchedIds = new Set(
        nameFuzzySearchFilter(
          ranked.map((hit) => hit.item.data),
          queryText
        ).map((entity) => entity.id)
      );
      const ids: string[] = [];
      for (const { item } of ranked) {
        if (!matchedIds.has(item.data.id) || ids.includes(item.data.id))
          continue;
        ids.push(item.data.id);
        if (ids.length >= MAX_SCOPED_DOCUMENT_CHECKS) break;
      }
      return ids;
    },
    NO_DOCUMENT_IDS,
    { equals: arrayEquals }
  );

  const admittedScopedDocuments = createScopedDocumentIds({
    scope: attachmentScope,
    documentIds: matchedDocumentIds,
    host: () => options.cacheHost?.(),
    projectionSupported: options.projectionSupported ?? (() => true),
  });

  const localPool = createMemo(() => {
    const inLocation = locationPool();
    if (selection().scope === 'all') return inLocation;
    const admitted = admittedScopedDocuments();
    return inLocation.filter(
      ({ data: entity }) =>
        entity.type !== 'document' || admitted.has(entity.id)
    );
  });

  const search = createSearchState({
    surface: () => 'drive',
    text: () => selection().search,

    enabled: () => facetsReady() && !isDedicatedTab(),
    localPool,

    buildRequest: (request) =>
      buildDriveSearchRequest({
        ...request,
        selection: selection(),
        userId: userId(),
        facetContext: facetContext(),
        allowCrossOwnerCreatorFilter: allowCrossOwnerCreatorFilter(),
      }),
  });

  // Search indexes no databases or forms: while searching, read this
  // location's databases and forms A to Z and match them by name.
  const catalog = useSoupItemsQuery(
    () =>
      buildDriveCatalogSearchInput({
        selection: selection(),
        userId: userId(),
        facetContext: facetContext(),
        allowCrossOwnerCreatorFilter: allowCrossOwnerCreatorFilter(),
      }),
    () => ({
      enabled:
        Boolean(userId()) && facetsReady() && !!selection().search.trim(),
      meta: { itemFilter: isCatalogEntity },
    })
  );

  const catalogMatches = () => {
    const text = selection().search.trim().toLocaleLowerCase();
    if (!text || catalog.isPending || catalog.isPlaceholderData) return [];

    return (catalog.data?.entities ?? []).filter(
      (entity) =>
        (entity.type === 'database' || entity.type === 'form') &&
        entity.name.toLocaleLowerCase().includes(text)
    );
  };

  const rawEntities = createMemo<EntityData[]>((previous) => {
    if (!search.isSearching()) {
      if (sharedSections()) return sectionRows();
      if (query.isPlaceholderData) return [];

      return queryData()?.entities ?? [];
    }

    const results = search.data();

    if (results.length === 0 && search.isLocalSearchSettling()) return previous;

    return [...results, ...catalogMatches()];
  }, []);

  const entities = createMemo(() => {
    if (!facetsReady()) return [];

    const matching = rawEntities().filter((entity) => {
      const matchesLocation = driveEntityMatchesLocation(
        entity,
        selection(),
        userId(),
        {
          trustFolderMembership: true,
          allowCrossOwnerCreatorFilter: allowCrossOwnerCreatorFilter(),
          hideProjectBackingFolders: hideProjectBackingFolders(),
        }
      );

      return matchesLocation && matchesFacets(entity);
    });

    return orderDriveEntities(matching, selection(), search.featuredIds()).map(
      (entity) => withEntityNotifications(entity, notificationSource)
    );
  });

  const items = createSoupRowStore(() => buildFlatSoupRows(entities()));

  const isFetching = () => {
    if (search.isSearching())
      return (
        search.isFetching() ||
        search.isLocalSearchSettling() ||
        (catalog.isEnabled && catalog.isFetching)
      );
    if (sharedSections()) return sectionQueries.some((q) => q.isFetching);
    return query.isFetching;
  };

  const hasMore = () => {
    if (search.isSearching()) return search.hasNextPage();
    // Sections page from their own Load more, never the list's.
    if (sharedSections()) return false;
    return query.hasNextPage;
  };

  const error = () => {
    if (search.isSearching())
      return search.error() ?? catalog.error ?? undefined;
    if (sharedSections())
      return sectionQueries.find((q) => q.error)?.error ?? undefined;
    return query.error ?? undefined;
  };

  return {
    items,

    isLoading: () => {
      if (items().length > 0) return false;
      if (!facetsReady()) return true;
      if (search.isSearching()) return isFetching();
      if (sharedSections())
        return sectionQueries.some((q) => q.isLoading || q.isFetching);

      return query.isLoading || query.isFetching;
    },

    isFetching,

    error,

    hasData: () => {
      if (search.isSearching())
        return items().length > 0 || (!isFetching() && !error());
      // A section whose first page failed has no data: with nothing else
      // listed the view shows the failure, not an empty Drive.
      if (sharedSections())
        return (
          items().length > 0 ||
          sectionQueries.every((q) => q.hasPageData && !q.isPlaceholderData)
        );

      return (
        items().length > 0 ||
        (queryData() !== undefined && !query.isPlaceholderData)
      );
    },

    hasMore,

    isLoadingMore: () => {
      if (search.isSearching()) return search.isFetchingNextPage();
      // Each section shows its own next page loading.
      if (sharedSections()) return false;
      return query.isFetchingNextPage;
    },

    sharedSections: () =>
      sharedSections()
        ? [directSection.section, teamSection.section]
        : undefined,

    loadMore: async () => {
      if (isFetching()) return;

      if (search.isSearching()) {
        // Try again asks every failed read again: a search whose first
        // page failed has no next page to ask for, and the catalog read
        // has none at all.
        // A paused service search (text still debouncing, or too short)
        // has nothing to ask again.
        const retrySearch =
          search.usesServiceSearch() &&
          Boolean(search.error()) &&
          !search.searchQuery.isFetchNextPageError;
        const retryCatalog = Boolean(catalog.error);
        const nextPage = !retrySearch && search.hasNextPage();
        if (!retrySearch && !retryCatalog && !nextPage) return;

        await Promise.all([
          retrySearch ? search.refetch() : undefined,
          nextPage ? search.fetchNextPage() : undefined,
          retryCatalog ? catalog.refresh() : undefined,
        ]);
      } else if (sharedSections()) {
        // Sections page on their own; the list's retry asks again only for
        // a section whose read failed, not for a further page.
        await Promise.all(
          sectionQueries.map((q) =>
            q.error && !q.isFetchNextPageError ? q.refresh() : undefined
          )
        );
      } else {
        if (!query.hasNextPage) return;
        await query.fetchNextPage();
      }

      // Both transports can resolve failed page requests instead of rejecting.
      const failure = error();

      if (failure) throw failure;
    },

    refresh: async () => {
      if (search.isSearching())
        await Promise.all([search.refresh(), catalog.refresh()]);
      else if (sharedSections())
        await Promise.all(sectionQueries.map((q) => q.refresh()));
      else await query.refresh();
    },

    featuredIds: search.featuredIds,

    deferInteractions: () => {
      if (search.isSearching()) return search.isLocalSearchSettling();
      if (sharedSections())
        return sectionQueries.some((q) => q.isFetching && q.isPlaceholderData);

      return query.isFetching && query.isPlaceholderData;
    },
  };
}
