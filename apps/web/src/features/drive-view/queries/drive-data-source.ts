import { createSoupRowStore } from '@app/features/soup/collection/row-store';
import { buildFlatSoupRows } from '@app/features/soup/collection/rows';
import { withEntityNotifications } from '@app/features/soup/entity-notifications';
import {
  createTagFacetContext,
  tagFacetReady,
  testFacets,
} from '@app/features/soup/filters';
import {
  createSearchState,
  useOptionalSearchContext,
} from '@app/features/soup/search';
import type { EntityData } from '@entity';
import type { NotificationSource } from '@notifications';
import { type SoupEntityFilter, useSoupItemsQuery } from '@queries/soup/items';
import type { TagSetResponse } from '@service-properties/generated/schemas/tagSetResponse';
import { startOfDay } from 'date-fns';
import { type Accessor, createMemo } from 'solid-js';
import type { DriveListSource, DriveSelection } from '../context/drive-source';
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
  allowCrossOwnerCreatorFilter: boolean
): SoupEntityFilter {
  return (entity) =>
    driveEntityMatchesLocation(entity, current, viewer, {
      allowCrossOwnerCreatorFilter,
    }) && testFacets(current.facets, DRIVE_FACETS, entity, context);
}

/** Query, local/service search and row assembly owned by Drive. */
export function createDriveDataSource(options: {
  selection: Accessor<DriveSelection>;
  /** Whether the redesigned workspace renders this source. */
  redesignEnabled?: Accessor<boolean>;
  /** The redesign's sort direction; Soup reads it for a name sort. */
  sortDirection?: Accessor<DriveSortDirection>;
  userId: Accessor<string | undefined>;
  myAgentIds?: Accessor<readonly string[]>;
  teamAgentIds?: Accessor<readonly string[]>;
  tagSets: Accessor<readonly TagSetResponse[]>;
  tagSetsReady: Accessor<boolean>;
  notificationSource: NotificationSource;
}): DriveListSource {
  const { selection, userId, notificationSource } = options;
  const allowCrossOwnerCreatorFilter = () =>
    options.redesignEnabled?.() ?? false;

  const entityPool = useOptionalSearchContext()?.entityPool(() =>
    Boolean(selection().search.trim())
  );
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

      const isDedicatedTab =
        current.location.kind === 'tab' &&
        (current.location.tab === 'starred' ||
          current.location.tab === 'trash');

      return {
        enabled:
          Boolean(viewer) &&
          facetsReady() &&
          !current.search.trim() &&
          !isDedicatedTab,
        // Folder contents mix email with indexed project members. Seed the
        // latter locally without narrowing the authoritative server request.
        graphqlLocalReconciliation:
          current.location.kind === 'folder' && current.location.id
            ? 'without-email'
            : undefined,
        meta: {
          insertFilter: driveInsertFilter(current),
          itemFilter: driveItemFilter(current, viewer, context, crossOwner),
        },
      };
    }
  );

  // Cold REST data suspends; keep the shell and its controls available.
  const queryData = () => (query.isPending ? undefined : query.data);

  const matchesFacets = (entity: EntityData) =>
    testFacets(selection().facets, DRIVE_FACETS, entity, facetContext());

  const localPool = createMemo(() => {
    const attachmentScoped = selection().scope !== 'all';

    const admittedDocuments = new Set<string>();

    if (attachmentScoped && !query.isPlaceholderData) {
      for (const entity of queryData()?.entities ?? []) {
        if (entity.type === 'document') admittedDocuments.add(entity.id);
      }
    }

    return (entityPool?.() ?? []).filter(({ data: entity }) => {
      if (
        !driveEntityMatchesLocation(entity, selection(), userId(), {
          allowCrossOwnerCreatorFilter: allowCrossOwnerCreatorFilter(),
        })
      )
        return false;
      if (!matchesFacets(entity)) return false;
      if (entity.type !== 'document' || !attachmentScoped) return true;

      // Local documents lack attachment status: trust only membership already
      // established by this exact scoped query, never another view's cache.
      return admittedDocuments.has(entity.id);
    });
  });

  const isDedicatedTab = () => {
    const loc = selection().location;
    return loc.kind === 'tab' && (loc.tab === 'starred' || loc.tab === 'trash');
  };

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
        }
      );

      return matchesLocation && matchesFacets(entity);
    });

    return orderDriveEntities(matching, selection(), search.featuredIds()).map(
      (entity) => withEntityNotifications(entity, notificationSource)
    );
  });

  const items = createSoupRowStore(() => buildFlatSoupRows(entities()));

  const isFetching = () =>
    search.isSearching()
      ? search.isFetching() ||
        search.isLocalSearchSettling() ||
        (catalog.isEnabled && catalog.isFetching)
      : query.isFetching;

  const hasMore = () =>
    search.isSearching() ? search.hasNextPage() : query.hasNextPage;

  const error = () =>
    search.isSearching()
      ? (search.error() ?? catalog.error ?? undefined)
      : (query.error ?? undefined);

  return {
    items,

    isLoading: () => {
      if (items().length > 0) return false;
      if (!facetsReady()) return true;
      if (search.isSearching()) return isFetching();

      return query.isLoading || query.isFetching;
    },

    isFetching,

    error,

    hasData: () => {
      if (search.isSearching())
        return items().length > 0 || (!isFetching() && !error());

      return (
        items().length > 0 ||
        (queryData() !== undefined && !query.isPlaceholderData)
      );
    },

    hasMore,

    isLoadingMore: () =>
      search.isSearching()
        ? search.isFetchingNextPage()
        : query.isFetchingNextPage,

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
      else await query.refresh();
    },

    featuredIds: search.featuredIds,

    deferInteractions: () => {
      if (search.isSearching()) return search.isLocalSearchSettling();

      return query.isFetching && query.isPlaceholderData;
    },
  };
}
