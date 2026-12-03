import { prSourceContextQueryKey } from '@app/features/block-pr/data/keys';
import { throwOnErr } from '@core/util/result';
import { storageServiceClient } from '@service-storage/client';
import type { StoredGithubPullRequest } from '@service-storage/generated/schemas';
import { queryOptions, skipToken, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import {
  assertQueryAccount,
  currentQueryAccount,
  isCurrentQueryAccount,
  type QueryAccount,
} from '../auth/account-scope';
import { queryClient } from '../client';

/** Provider-authorized context only; Soup remains the sole owner of the PR record. */
export type PrSourceContext = Pick<
  StoredGithubPullRequest,
  'stack' | 'linkedMacroUsers'
>;

type PrSourceReference = { owner: string; repo: string; number: number };

export { prSourceContextQueryKey } from '@app/features/block-pr/data/keys';

export function prSourceContextQueryOptions(
  id: string,
  reference?: PrSourceReference,
  account?: QueryAccount
) {
  return queryOptions({
    queryKey: [
      ...prSourceContextQueryKey(id),
      reference?.owner,
      reference?.repo,
      reference?.number,
      account?.userId,
      account?.session,
    ] as const,
    queryFn:
      reference && account
        ? async (): Promise<PrSourceContext> => {
            assertQueryAccount(account);
            const response = await throwOnErr(() =>
              storageServiceClient.getGithubPullRequest({ id })
            );
            assertQueryAccount(account);
            // Project before caching: never retain the REST record or merge its
            // title, status, checks, reviews, comments, or counts back into Soup.
            return {
              stack: response.stack,
              linkedMacroUsers: response.linkedMacroUsers,
            };
          }
        : skipToken,
    staleTime: 60_000,
    retry: (failureCount) => failureCount < 1 && isCurrentQueryAccount(account),
  });
}

export function usePrSourceContextQuery(
  id: Accessor<string>,
  reference: Accessor<PrSourceReference | undefined>
) {
  return useQuery(
    () => {
      const current = reference();
      const snapshot = current
        ? { owner: current.owner, repo: current.repo, number: current.number }
        : undefined;
      return prSourceContextQueryOptions(id(), snapshot, currentQueryAccount());
    },
    () => queryClient
  );
}
