import { fireAndForget } from '@core/util/fireAndForget';
import type { Telemetry } from '@macro-inc/observability';
import {
  currentQueryAccount,
  isCurrentQueryAccount,
  queryAccountSession,
} from '@queries/auth/account-scope';
import { queryClient } from '@queries/client';
import { fetchGithubPullRequestMergeStatus } from '@queries/storage/github-pull-requests';
import { invalidateActivePrGithubQueries } from '@queries/storage/pr-detail-sync';
import { invalidateMergedPullRequestCaches } from '@queries/storage/pr-merge';
import { updateAcceptedMerge } from '@queries/storage/pr-merge-progress';
import type { ReadGithubPullRequestMergeStatus } from '@service-auth/generated/schemas';
import { queryOptions, skipToken, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';

/** UUIDs identify accepted operations; terminal queue admission never turns into merged here. */
export function prMergeStatusQueryOptions(
  request?: ReadGithubPullRequestMergeStatus,
  traceContext?: ReturnType<typeof Telemetry.captureContext>
) {
  const snapshot = request ? { ...request } : undefined;
  const accountSession = queryAccountSession();
  const account = currentQueryAccount();
  return queryOptions({
    queryKey: [
      'pr-merge-status',
      accountSession,
      account?.userId,
      snapshot?.owner,
      snapshot?.repo,
      snapshot?.number,
      snapshot?.uuid,
    ] as const,
    queryFn: snapshot
      ? async () => {
          const response = await (traceContext
            ? traceContext.run(() =>
                fetchGithubPullRequestMergeStatus(snapshot)
              )
            : fetchGithubPullRequestMergeStatus(snapshot));
          const operation = updateAcceptedMerge(snapshot, response, account);
          if (operation && response.status !== 'pending') {
            if (response.status === 'merged')
              invalidateMergedPullRequestCaches();
            if (operation.target.foreignEntityId)
              fireAndForget(
                invalidateActivePrGithubQueries(
                  queryClient,
                  operation.target.foreignEntityId,
                  () => isCurrentQueryAccount(account),
                  `${operation.target.owner}/${operation.target.repo}/pull/${operation.target.number}`
                ),
                'pr-merge-progress-refresh'
              );
          }
          return response;
        }
      : skipToken,
    retry: false,
    staleTime: (query) =>
      query.state.data && query.state.data.status !== 'pending' ? Infinity : 0,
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
