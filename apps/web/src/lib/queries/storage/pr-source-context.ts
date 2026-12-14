import { prSourceContextQueryKey } from '@app/features/block-pr/data/keys';
import type { PrRef } from '@app/features/block-pr/util/prKey';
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

/**
 * Source-authorized identity links, and the pull request's GitHub identity so
 * reads keyed on it start before Soup answers. Soup owns the PR record and stack.
 */
type PrSourceContext = Pick<StoredGithubPullRequest, 'linkedMacroUsers'> & {
  prRef: PrRef;
};

export function prSourceContextQueryOptions(
  id: string,
  enabled = false,
  account?: QueryAccount
) {
  return queryOptions({
    queryKey: [
      ...prSourceContextQueryKey(id),
      account?.userId,
      account?.session,
    ] as const,
    queryFn:
      id && enabled && account
        ? async (): Promise<PrSourceContext> => {
            assertQueryAccount(account);
            const response = await throwOnErr(() =>
              storageServiceClient.getGithubPullRequest({ id })
            );
            assertQueryAccount(account);
            // Project before caching: never retain the REST record or merge its
            // title, stack, status, checks, reviews, comments, or counts into Soup.
            return {
              linkedMacroUsers: response.linkedMacroUsers,
              prRef: {
                owner: response.owner,
                repo: response.repo,
                number: response.number,
              },
            };
          }
        : skipToken,
    staleTime: 60_000,
    retry: (failureCount) => failureCount < 1 && isCurrentQueryAccount(account),
  });
}

export function usePrSourceContextQuery(
  id: Accessor<string>,
  enabled: Accessor<boolean>
) {
  return useQuery(
    () => prSourceContextQueryOptions(id(), enabled(), currentQueryAccount()),
    () => queryClient
  );
}
