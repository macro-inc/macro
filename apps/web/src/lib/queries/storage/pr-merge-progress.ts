import type { Telemetry } from '@macro-inc/observability';
import {
  currentQueryAccount,
  isCurrentQueryAccount,
  type QueryAccount,
  queryAccountSession,
} from '@queries/auth/account-scope';
import { queryClient } from '@queries/client';
import type {
  MergeGithubPullRequestRequest,
  MergeGithubPullRequestResponse,
  ReadGithubPullRequestMergeStatus,
} from '@service-auth/generated/schemas';
import { queryOptions, skipToken, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';

type Reference = Pick<
  MergeGithubPullRequestRequest,
  'owner' | 'repo' | 'number'
>;

export type AcceptedMergeTarget = Reference & {
  title?: string | null;
  foreignEntityId?: string;
  includeStack?: boolean;
};

/** Memory-only ownership survives navigation and a response arriving after unmount. */
export type AcceptedMergeOperation = {
  target: AcceptedMergeTarget;
  uuid?: string;
  kind: 'direct' | 'queue';
  response: MergeGithubPullRequestResponse;
  traceContext?: ReturnType<typeof Telemetry.captureContext>;
  reported: boolean;
};

function operationOptions(
  reference?: Reference,
  account = currentQueryAccount()
) {
  return queryOptions<AcceptedMergeOperation>({
    queryKey: [
      'pr-accepted-merge',
      queryAccountSession(),
      account?.userId,
      reference?.owner.toLowerCase(),
      reference?.repo.toLowerCase(),
      reference?.number,
    ],
    queryFn: skipToken,
    // GitHub retains accepted results for 24 hours. Do not lose an unresolved
    // handle just because every route observer has been disposed.
    gcTime: 24 * 60 * 60 * 1000,
    staleTime: Infinity,
  });
}

export function rememberMergeOperation(
  target: AcceptedMergeTarget,
  response: MergeGithubPullRequestResponse,
  kind: AcceptedMergeOperation['kind'],
  account: QueryAccount | undefined,
  traceContext?: AcceptedMergeOperation['traceContext']
): void {
  if (!isCurrentQueryAccount(account)) return;
  const options = operationOptions(target, account);
  // Set retention before publishing, including when no observer remains mounted.
  const query = queryClient
    .getQueryCache()
    .build<AcceptedMergeOperation>(queryClient, options);
  query.setData({
    target: { ...target },
    uuid: response.status === 'pending' ? response.uuid : undefined,
    kind,
    response,
    reported: kind === 'direct' && response.status !== 'pending',
    traceContext,
  });
}

/** Apply a progress read only to the operation it actually describes. */
export function updateAcceptedMerge(
  request: ReadGithubPullRequestMergeStatus,
  response: MergeGithubPullRequestResponse,
  account: QueryAccount | undefined
): AcceptedMergeOperation | undefined {
  if (!isCurrentQueryAccount(account)) return;
  const options = operationOptions(request, account);
  const current = queryClient.getQueryData(options.queryKey);
  if (!current || current.uuid !== request.uuid) return;
  if (current.response.status !== 'pending') return;
  if (response.status === 'pending' && response.uuid !== request.uuid) return;
  const updated = { ...current, response };
  queryClient.setQueryData(options.queryKey, updated);
  return updated;
}

/** Claim one terminal notification across all mounted views of this operation. */
export function claimAcceptedMergeResult(
  reference: Reference,
  uuid: string | undefined
) {
  const options = operationOptions(reference);
  const current = queryClient.getQueryData(options.queryKey);
  if (
    !current ||
    current.uuid !== uuid ||
    current.reported ||
    current.response.status === 'pending'
  )
    return;
  queryClient.setQueryData(options.queryKey, { ...current, reported: true });
  return current;
}
export function useAcceptedMergeOperation(
  reference: Accessor<Reference | undefined>
) {
  return useQuery(
    () => operationOptions(reference()),
    () => queryClient
  );
}
