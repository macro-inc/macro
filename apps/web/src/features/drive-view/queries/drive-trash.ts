import {
  currentQueryAccount,
  isCurrentQueryAccount,
} from '@queries/auth/account-scope';
import { useQueryAccount } from '@queries/auth/use-query-account';
import {
  invalidateDeletedItems,
  useDeletedItemsInfiniteQuery,
} from '@queries/storage/deleted';
import {
  permanentlyDeleteEntity,
  restoreEntity,
} from '@queries/storage/entity-mutations';
import { refreshActiveGraphqlFoldersQueries } from '@queries/storage/graphql-folders';
import type { Item } from '@service-storage/generated/schemas/item';
import * as Effect from 'effect/Effect';
import * as Layer from 'effect/Layer';
import { type Accessor, createMemo } from 'solid-js';
import { match } from 'ts-pattern';
import {
  DriveAccountScope,
  type DriveTrashRef,
  DriveTrashWrites,
} from '../context/drive-services';
import type { DriveTrashReads } from '../context/drive-source';
import type { DriveTrashItem } from '../core/drive-trash';
import { refreshing, traced } from './drive-host-services';

const GRAPHQL_TRASH_ENTITY_TYPE = {
  document: 'DOCUMENT',
  project: 'PROJECT',
  chat: 'CHAT',
} as const;

export function toDriveTrashItem(item: Item): DriveTrashItem | undefined {
  return match(item)
    .with({ type: 'document' }, (doc) => ({
      id: doc.id,
      itemType: 'document' as const,
      name: doc.name,
      fileType: doc.fileType ?? undefined,
      subType: doc.subType?.type,
      deletedAt: doc.deletedAt ?? null,
      updatedAt: doc.updatedAt ?? null,
      parentFolderId: doc.projectId ?? null,
      ownerId: doc.owner,
    }))
    .with({ type: 'project' }, (project) => ({
      id: project.id,
      itemType: 'project' as const,
      name: project.name,
      deletedAt: project.deletedAt ?? null,
      updatedAt: project.updatedAt ?? null,
      parentFolderId: project.parentId ?? null,
      ownerId: project.userId,
    }))
    .with({ type: 'chat' }, (chat) => ({
      id: chat.id,
      itemType: 'chat' as const,
      name: chat.name,
      deletedAt: chat.deletedAt ?? null,
      updatedAt: chat.updatedAt ?? null,
      parentFolderId: chat.projectId ?? null,
      ownerId: chat.userId,
    }))
    .exhaustive(() => undefined);
}

/** Trash's list for the signed-in account, while Trash is open. */
export function createDriveTrashReads(
  enabled: Accessor<boolean>
): DriveTrashReads {
  const account = useQueryAccount();
  const query = useDeletedItemsInfiniteQuery(enabled);

  const items = createMemo(() => {
    if (!account() || query.isPending) return [];
    const seen = new Set<string>();
    const rows: DriveTrashItem[] = [];
    for (const page of query.data?.pages ?? []) {
      for (const raw of page.items) {
        const mapped = toDriveTrashItem(raw);
        if (!mapped) continue;
        const key = `${mapped.itemType}:${mapped.id}`;
        if (seen.has(key)) continue;
        seen.add(key);
        rows.push(mapped);
      }
    }
    return rows;
  });

  return {
    items,
    isLoading: () => (!account() || query.isPending) && items().length === 0,
    isFetching: () => query.isFetching,
    isLoadingMore: () => query.isFetchingNextPage,
    hasMore: () => Boolean(account() && query.hasNextPage),
    error: () => (account() ? (query.error ?? undefined) : undefined),
    loadMore: async () => {
      if (!account() || !query.hasNextPage || query.isFetchingNextPage) return;
      await query.fetchNextPage();
    },
    refresh: async () => {
      if (!account()) return;
      await query.refetch();
    },
  };
}

const graphqlTrashRef = (item: DriveTrashRef) => ({
  type: GRAPHQL_TRASH_ENTITY_TYPE[item.itemType],
  id: item.id,
});

/** Trash's writes over GraphQL, and the reads they change. */
export const DRIVE_TRASH_WRITES_LIVE = Layer.succeed(DriveTrashWrites, {
  restore: (item) =>
    traced('restore', () => restoreEntity(graphqlTrashRef(item))),
  deleteForever: (item) =>
    traced('delete', () => permanentlyDeleteEntity(graphqlTrashRef(item))),
  refresh: (folders) =>
    Effect.all(
      [
        refreshing(() => invalidateDeletedItems()),
        folders
          ? refreshing(() => refreshActiveGraphqlFoldersQueries())
          : Effect.void,
      ],
      { concurrency: 'unbounded', discard: true }
    ),
});

/** The signed-in account, as the query layer tracks it. */
export const DRIVE_ACCOUNT_SCOPE_LIVE = Layer.succeed(DriveAccountScope, {
  current: currentQueryAccount,
  isCurrent: isCurrentQueryAccount,
});
