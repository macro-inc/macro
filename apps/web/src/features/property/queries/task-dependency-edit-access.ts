import { createUrqlInfiniteQuery } from '@app/lib/urql-solid/create-urql-infinite-query';
import { usePending } from '@app/observability/flow';
import { arrayEquals } from '@core/util/compareUtils';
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

type PickerPage = { offset: number; taskIds: readonly string[] };

/** One permission-bearing read per picker page; the query owns cancellation and retries. */
export function createTaskDependencyEditAccess(
  taskIds: Accessor<readonly string[]>,
  enabled: Accessor<boolean>
) {
  const taskIdSet = createMemo(() => new Set(taskIds()));
  const pages = createMemo<PickerPage[]>((previous) => {
    const ids = [...taskIdSet()];
    const pages: PickerPage[] = [];
    for (let offset = 0; offset < ids.length; offset += PAGE_SIZE) {
      const pageIds = ids.slice(offset, offset + PAGE_SIZE);
      const prior = previous[pages.length];
      pages.push(
        prior && arrayEquals(prior.taskIds, pageIds)
          ? prior
          : { offset, taskIds: pageIds }
      );
    }
    return pages;
  }, []);
  const emptyPage: PickerPage = { offset: 0, taskIds: [NIL] };
  const query = createUrqlInfiniteQuery<
    TaskDependencyAccessQuery,
    TaskDependencyAccessQueryVariables,
    PickerPage
  >(() => {
    const currentPages = pages();
    return {
      query: TaskDependencyAccessDocument,
      client: getGraphqlSoupClient(),
      enabled: enabled() && currentPages.length > 0,
      initialPageParam: currentPages[0] ?? emptyPage,
      variables: (page) => {
        const input = buildGraphqlEntitiesSoupInput(
          page.taskIds.map((entityId) => ({
            entityType: 'DOCUMENT',
            entityId,
          }))
        );
        if (!input) throw new Error('Missing task picker page input');
        return { input };
      },
      getNextPageParam: (_page, _pages, page) =>
        currentPages[page.offset / PAGE_SIZE + 1],
      // Stable page identities let urql repair a changed tail without resetting sealed pages.
      repairContinuations: true,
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
    isEligible: (id: string) => taskIdSet().has(id) && editable().has(id),
    pending: () => query.isLoading,
    hasMore: () => query.hasNextPage,
    loadingMore: () => query.isFetchingNextPage,
    loadMore: () => query.fetchNextPage(),
    error: () => query.error,
    retry: () =>
      query.isFetchNextPageError ? query.fetchNextPage() : query.refetch(),
  };
}
