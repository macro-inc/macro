import { queryClient } from '@queries/client';
import { fetchGithubPullRequestMergeOptions } from '@queries/storage/github-pull-requests';
import { queryOptions, skipToken, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import type { PrRef } from '../util/prKey';
import { prMergeOptionsQueryKey } from './keys';

export { prMergeOptionsQueryKey } from './keys';

/** GitHub owns these settings; pushes and completed writes refresh the snapshot. */
export function prMergeOptionsQueryOptions(id: string, reference?: PrRef) {
  return queryOptions({
    queryKey: [
      ...prMergeOptionsQueryKey(id),
      reference?.owner,
      reference?.repo,
      reference?.number,
    ] as const,
    queryFn: reference
      ? () => fetchGithubPullRequestMergeOptions(reference)
      : skipToken,
    staleTime: 60_000,
    retry: false,
  });
}

export function usePrMergeOptionsQuery(
  id: Accessor<string>,
  reference: Accessor<PrRef | undefined>
) {
  return useQuery(
    () => {
      const current = reference();
      const snapshot = current
        ? { owner: current.owner, repo: current.repo, number: current.number }
        : undefined;
      return prMergeOptionsQueryOptions(id(), snapshot);
    },
    () => queryClient
  );
}
