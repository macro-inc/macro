/*
 * Reactive urql-backed grouped Soup parent query. The initial GroupSoup
 * operation remains subscribed so normalized property writes update grouped
 * rows and group membership without a TanStack invalidation round-trip.
 */

import { isTransientRequestError } from '@core/util/request-error';
import { Telemetry } from '@macro-inc/observability';
import {
  type GroupedSoupInitialInput,
  GroupSoupDocument,
} from '@service-storage/graphql/generated/graphql';
import type { CombinedError } from '@urql/core';
import {
  type Accessor,
  createComputed,
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
} from 'solid-js';
import { soupQueryExcludesDone } from '../excludes-done';
import { groupByFieldOf } from '../grouped/group-by-input';
import { registerGraphqlSoupRevalidations } from './active-queries';
import { createGroupedSoupLiveQuery } from './create-grouped-soup-live-query';
import { createGraphqlSoupDoneProjection } from './done-projection';
import { soupEntityKey } from './entity-input';
import { hasGroupedSoupBins } from './grouped-local-projection';
import { createGraphqlGroupedSoupProjection } from './grouped-projection';
import type { GraphqlSoupItemsQuery } from './items';
import {
  observeGraphqlSoupDeletions,
  usePendingGraphqlSoupDeleteKeys,
} from './optimistic-deletions';
import { usePendingGraphqlSoupDone } from './optimistic-done';

/** The key a grouped list keys its freshness and persisted pages on. */
export function groupedSoupInputKey(initial: GroupedSoupInitialInput): string {
  return JSON.stringify({ initial });
}

export type GraphqlGroupedSoupItemsQueryOptions = {
  enabled: boolean;
  networkPaused?: boolean;
  keepPreviousData?: boolean;
  showSupportedForeignEntities?: boolean;
};

/** Creates the live urql parent query for a grouped Soup input. */
export function createGraphqlGroupedSoupItemsQuery(
  initial: Accessor<GroupedSoupInitialInput | undefined>,
  options: Accessor<GraphqlGroupedSoupItemsQueryOptions>
): GraphqlSoupItemsQuery {
  const pendingDeleteKeys = usePendingGraphqlSoupDeleteKeys();
  const pendingDone = usePendingGraphqlSoupDone();
  const projectDone = createGraphqlSoupDoneProjection();
  const excludesDone = createMemo(() => soupQueryExcludesDone([initial()]));
  const [now, setNow] = createSignal(new Date());
  createEffect(
    on(
      () => options().enabled,
      (enabled) => {
        if (!enabled) return;
        setNow(new Date());
        const dateTimer = setInterval(() => setNow(new Date()), 60_000);
        onCleanup(() => clearInterval(dateTimer));
      }
    )
  );

  const input = createMemo(() => {
    const value = initial();
    return value ? { initial: value } : undefined;
  });
  const groupBy = createMemo(() => {
    const value = initial();
    return value ? groupByFieldOf(value.groupBy) : undefined;
  });
  const isSupported = () => input() !== undefined;
  const inputKey = createMemo(() => {
    const value = initial();
    return value ? groupedSoupInputKey(value) : undefined;
  });

  const grouped = createGroupedSoupLiveQuery(input, options, now);
  const query = grouped.query;

  const projected = createGraphqlGroupedSoupProjection(
    grouped.data,
    groupBy,
    () => ({
      showSupportedForeignEntities: options().showSupportedForeignEntities,
    })
  );

  // Missing data during a refetch does not itself switch identities. A new
  // viewer's first response still invalidates every old restoration snapshot.
  const viewerId = createMemo<string | undefined>(
    (previous) => query.data?.data?.user?.id ?? previous,
    undefined
  );

  onCleanup(
    registerGraphqlSoupRevalidations(
      () => {
        const queryInput = input();
        return query.isEnabled && queryInput
          ? [{ document: GroupSoupDocument, variables: { input: queryInput } }]
          : [];
      },
      undefined,
      undefined,
      () => input()?.initial?.filters
    )
  );

  const hasPageData = () =>
    query.data?.inputKey === inputKey() && hasGroupedSoupBins(query.data?.data);
  const error = (): CombinedError | undefined => {
    const error = query.error;
    // A failed refresh must not hide usable current-query data, including an
    // empty page. Retained data from other filters is not an offline fallback.
    // Server/GraphQL errors and failures without cached data still surface.
    if (
      error &&
      isTransientRequestError(error) &&
      !error.response &&
      options().enabled &&
      isSupported() &&
      hasPageData()
    ) {
      return undefined;
    }
    return error ?? undefined;
  };
  createComputed(
    on(error, (queryError) => {
      if (queryError) {
        Telemetry.error(queryError, { graphqlOperation: 'GroupSoup' });
      }
    })
  );

  observeGraphqlSoupDeletions(function* (keys) {
    if (!query.isEnabled) return;
    for (const entity of Object.values(projected()?.entitiesById ?? {})) {
      const key = soupEntityKey(entity);
      if (key && keys.has(key)) yield key;
    }
  });

  return {
    groupedPaging: grouped.paging,
    data: createMemo(() =>
      projectDone(
        JSON.stringify([input(), viewerId()]),
        projected(),
        pendingDone(),
        excludesDone(),
        pendingDeleteKeys()
      )
    ),
    error,
    isSupported,
    isEnabled: () => query.isEnabled,
    isLoading: () => query.isLoading,
    isFetching: () => query.isFetching,
    hasPageData,
    isFetchingNextPage: () => false,
    isFetchNextPageError: () => false,
    isPlaceholderData: () => false,
    hasNextPage: () => false,
    fetchNextPage: async () => {},
    resetToInitialPage: grouped.paging.resetToInitialPage,
    refresh: async (trace) => {
      if (input() === undefined) return;
      await grouped.refresh(trace);
    },
  };
}
