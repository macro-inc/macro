import type { Telemetry } from '@macro-inc/observability';
import { queryClient } from '@queries/client';
import { fetchGithubPullRequestMergeStatus } from '@queries/storage/github-pull-requests';
import type { ReadGithubPullRequestMergeStatus } from '@service-auth/generated/schemas';
import { queryOptions, skipToken, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';

/** UUIDs identify accepted operations; terminal queue admission never turns into merged here. */
export function prMergeStatusQueryOptions(
  request?: ReadGithubPullRequestMergeStatus,
  traceContext?: ReturnType<typeof Telemetry.captureContext>
) {
  const snapshot = request ? { ...request } : undefined;
  return queryOptions({
    queryKey: [
      'pr-merge-status',
      snapshot?.owner,
      snapshot?.repo,
      snapshot?.number,
      snapshot?.uuid,
    ] as const,
    queryFn: snapshot
      ? () =>
          traceContext
            ? traceContext.run(() =>
                fetchGithubPullRequestMergeStatus(snapshot)
              )
            : fetchGithubPullRequestMergeStatus(snapshot)
      : skipToken,
    retry: false,
    staleTime: 0,
    refetchInterval: (query) => {
      if (
        query.state.status === 'error' ||
        query.state.data?.status !== 'pending'
      )
        return false;
      return Math.min(
        30_000,
        2_000 * 2 ** Math.min(Math.max(query.state.dataUpdateCount - 1, 0), 4)
      );
    },
  });
}

export function usePrMergeStatusQuery(
  request: Accessor<ReadGithubPullRequestMergeStatus | undefined>,
  traceContext: Accessor<
    ReturnType<typeof Telemetry.captureContext> | undefined
  > = () => undefined
) {
  return useQuery(
    () => prMergeStatusQueryOptions(request(), traceContext()),
    () => queryClient
  );
}
