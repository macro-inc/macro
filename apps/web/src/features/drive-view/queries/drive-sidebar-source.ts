import { fireAndForget } from '@core/util/fireAndForget';
import type { DatabaseEntity } from '@entity';
import { useFavoritesData } from '@queries/favorites/favorites';
import {
  QUICK_ACCESS_FEED_OPTIONS,
  type SoupItemsQuery,
  type SoupItemsQueryOptions,
  useSoupItemsQuery,
} from '@queries/soup/items';
import { createGraphqlFoldersQuery } from '@queries/storage/graphql-folders';
import { type Accessor, createEffect, createMemo } from 'solid-js';
import type { DriveSidebarSource } from '../context/drive-source';
import { buildDriveSidebarDatabasesInput } from './drive-query';

export function createDriveSidebarSource(options: {
  /** Whether the sidebar lists databases: the redesign's lists none. */
  databases: Accessor<boolean>;
}): DriveSidebarSource {
  const folders = createGraphqlFoldersQuery();

  return {
    folders: () => folders.data ?? [],
    foldersLoading: () => folders.isPending && !folders.data,
    foldersError: () => folders.isError && !folders.data,
    retryFolders: async () => {
      await folders.refetch({ requestPolicy: 'network-only' });
    },
    favorites: createSidebarFavorites(),
    ...createSidebarDatabases(options.databases),
  };
}

function createSidebarFavorites() {
  const favoritesData = useFavoritesData();
  return createMemo(() =>
    (favoritesData()?.favorites ?? [])
      .filter(
        (favorite) =>
          favorite.entityType === 'project' ||
          favorite.entityType === 'database' ||
          favorite.entityType === 'form' ||
          (favorite.entityType === 'document' &&
            favorite.documentSubType !== 'task')
      )
      .sort((a, b) => a.sortOrder - b.sortOrder)
  );
}

/** Reads the sidebar's databases: `useSoupItemsQuery` in the app. */
export type ReadSidebarDatabases = (
  input: typeof buildDriveSidebarDatabasesInput,
  options: Accessor<SoupItemsQueryOptions>
) => Pick<
  SoupItemsQuery,
  | 'data'
  | 'error'
  | 'isPending'
  | 'isPlaceholderData'
  | 'isFetching'
  | 'isFetchNextPageError'
  | 'hasNextPage'
  | 'fetchNextPage'
  | 'refresh'
>;

/** Every database, while `listed`; nothing is read while it is not. */
export function createSidebarDatabases(
  listed: Accessor<boolean>,
  read: ReadSidebarDatabases = useSoupItemsQuery
) {
  const query = read(buildDriveSidebarDatabasesInput, () => ({
    ...QUICK_ACCESS_FEED_OPTIONS,
    enabled: listed(),
    meta: { itemFilter: (entity) => entity.type === 'database' },
  }));
  // The sidebar lists every database, as its REST list did: read on past
  // the first page until the last one.
  createEffect(() => {
    if (
      listed() &&
      query.hasNextPage &&
      !query.isFetching &&
      !query.isPlaceholderData &&
      !query.error
    )
      fireAndForget(query.fetchNextPage(), 'drive-sidebar-databases');
  });
  const databases = createMemo(() =>
    !listed() || query.isPending || query.isPlaceholderData
      ? []
      : (query.data?.entities ?? []).filter(
          (entity): entity is DatabaseEntity => entity.type === 'database'
        )
  );
  return {
    databases,
    databasesError: () => Boolean(query.error),
    // A failed later page is asked again; any other failure refreshes.
    retryDatabases: async () => {
      // One retry at a time: a second press would refresh every page.
      if (query.isFetching) return;
      if (query.isFetchNextPageError) await query.fetchNextPage();
      else await query.refresh();
    },
  };
}
