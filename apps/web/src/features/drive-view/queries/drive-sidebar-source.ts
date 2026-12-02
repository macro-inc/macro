import { fireAndForget } from '@core/util/fireAndForget';
import type { DatabaseEntity } from '@entity';
import { useFavoritesData } from '@queries/favorites/favorites';
import {
  QUICK_ACCESS_FEED_OPTIONS,
  useSoupItemsQuery,
} from '@queries/soup/items';
import { createGraphqlFoldersQuery } from '@queries/storage/graphql-folders';
import { createEffect, createMemo } from 'solid-js';
import type { DriveSidebarSource } from '../context/drive-source';
import { buildDriveSidebarDatabasesInput } from './drive-query';

export function createDriveSidebarSource(): DriveSidebarSource {
  const folders = createGraphqlFoldersQuery();

  return {
    folders: () => folders.data ?? [],
    foldersLoading: () => folders.isPending && !folders.data,
    foldersError: () => folders.isError && !folders.data,
    retryFolders: async () => {
      await folders.refetch({ requestPolicy: 'network-only' });
    },
    favorites: createSidebarFavorites(),
    databases: createSidebarDatabases(),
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

function createSidebarDatabases() {
  const query = useSoupItemsQuery(buildDriveSidebarDatabasesInput, () => ({
    ...QUICK_ACCESS_FEED_OPTIONS,
    meta: { itemFilter: (entity) => entity.type === 'database' },
  }));
  // The sidebar lists every database, as its REST list did: read on past
  // the first page until the last one.
  createEffect(() => {
    if (
      query.hasNextPage &&
      !query.isFetching &&
      !query.isPlaceholderData &&
      !query.error
    )
      fireAndForget(query.fetchNextPage(), 'drive-sidebar-databases');
  });
  return createMemo(() =>
    query.isPending || query.isPlaceholderData
      ? []
      : (query.data?.entities ?? []).filter(
          (entity): entity is DatabaseEntity => entity.type === 'database'
        )
  );
}
