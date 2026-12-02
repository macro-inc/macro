import { createUrqlInfiniteQuery } from '@app/lib/urql-solid/create-urql-infinite-query';
import { usePending } from '@app/observability/flow';
import { buildGraphqlEntitiesSoupInput } from '@queries/soup/graphql/entity-input';
import {
  TaskDependencyAccessDocument,
  type TaskDependencyAccessQuery,
  type TaskDependencyAccessQueryVariables,
} from '@service-storage/graphql/generated/graphql';
import { getGraphqlSoupClient } from '@service-storage/graphql-soup';
import { type Accessor, createMemo } from 'solid-js';
import { NIL } from 'uuid';

const PAGE_SIZE = 50;

/** One permission-bearing read per picker page; the query owns cancellation and retries. */
export function createTaskDependencyEditAccess(
  taskIds: Accessor<readonly string[]>,
  enabled: Accessor<boolean>
) {
  const ids = createMemo(() => [...new Set(taskIds())]);
  const query = createUrqlInfiniteQuery<
    TaskDependencyAccessQuery,
    TaskDependencyAccessQueryVariables,
    number
  >(() => {
    const tasks = ids();
    return {
      query: TaskDependencyAccessDocument,
      client: getGraphqlSoupClient(),
      enabled: enabled() && tasks.length > 0,
      initialPageParam: 0,
      variables: (offset) => {
        const page = tasks.slice(offset, offset + PAGE_SIZE);
        // A paused empty query still needs a valid, nonmatching identity.
        const input = buildGraphqlEntitiesSoupInput(
          (page.length ? page : [NIL]).map((entityId) => ({
            entityType: 'DOCUMENT',
            entityId,
          }))
        );
        if (!input) throw new Error('Missing task picker page input');
        return { input };
      },
      getNextPageParam: (_page, _pages, offset) =>
        offset + PAGE_SIZE < tasks.length ? offset + PAGE_SIZE : undefined,
      requestPolicy: 'network-only',
      keepPreviousData: false,
    };
  });
  usePending('tasks.dependencies.picker', () => enabled() && query.isLoading);
  const editable = createMemo(
    () =>
      new Set(
        (query.data?.pages ?? []).flatMap((page) =>
          page.user.soup.items.flatMap((item) =>
            item.__typename === 'GraphqlSoupDocument' &&
            item.viewerPermission?.__typename ===
              'GraphqlAccessLevelPermission' &&
            (item.viewerPermission.accessLevel === 'EDIT' ||
              item.viewerPermission.accessLevel === 'OWNER')
              ? [item.id]
              : []
          )
        )
      )
  );
  return {
    isEligible: (id: string) => editable().has(id),
    pending: () => query.isLoading,
    hasMore: () => query.hasNextPage,
    loadingMore: () => query.isFetchingNextPage,
    loadMore: () => query.fetchNextPage(),
    error: () => query.error,
    retry: () =>
      query.isFetchNextPageError ? query.fetchNextPage() : query.refetch(),
  };
}
