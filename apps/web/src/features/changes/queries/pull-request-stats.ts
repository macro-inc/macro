import { throwOnErr } from '@core/util/result';
import { queryClient } from '@queries/client';
import { queryReadyGate } from '@queries/gate';
import { authServiceClient } from '@service-auth/client';
import { useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import {
  parseGithubPrUrl,
  prDisplayName,
  prHtmlUrl,
  toGithubKey,
} from '../../block-pr/util/prKey';
import {
  type LivePullRequestState,
  type PullRequestState,
  parsePullRequestState,
} from '../core/pull-request';
import { changesKeys } from './keys';

function canonicalGithubKey(url: string | undefined): string {
  const reference = url ? parseGithubPrUrl(url) : null;
  return reference ? toGithubKey(reference).toLowerCase() : '';
}

/**
 * The state GitHub last reported for a PR, across captures, remounts, and URL
 * casing. Only a read seeds it, so a read without a state or a failed one keeps
 * it; a merge is final on GitHub, so a later read cannot replace it.
 */
export function pullRequestStateQueryOptions(url: string | undefined) {
  const githubKey = canonicalGithubKey(url);
  const queryKey = changesKeys.pullRequestState(githubKey).queryKey;
  return {
    queryKey,
    enabled: githubKey !== '',
    queryFn: () =>
      queryClient.getQueryData<PullRequestState | null>(queryKey) ?? null,
    staleTime: Number.POSITIVE_INFINITY,
  };
}

function rememberPullRequestState(url: string, state: PullRequestState): void {
  queryClient.setQueryData<PullRequestState | null>(
    pullRequestStateQueryOptions(url).queryKey,
    (previous) => (previous === 'merged' ? previous : state)
  );
}

export function pullRequestStatsQueryOptions(
  url: string | undefined,
  captureId?: string
) {
  const reference = url ? parseGithubPrUrl(url) : null;
  const githubKey = reference ? toGithubKey(reference) : '';
  const canonicalKey = canonicalGithubKey(url);
  return {
    queryKey: changesKeys.pullRequestStats(canonicalKey, captureId ?? '')
      .queryKey,
    enabled: reference !== null,
    queryFn: async () => {
      if (!reference) return null;
      // The auth-service proxy calls GitHub with the viewer's linked account.
      const response = await throwOnErr(() =>
        authServiceClient.enrichGithubPullRequests({
          pullRequests: [
            {
              ...reference,
              githubKey,
              displayName: prDisplayName(reference),
              url: prHtmlUrl(reference),
            },
          ],
        })
      );
      const pr = response.pullRequests.find(
        (pr) => pr.githubKey.toLowerCase() === canonicalKey
      );
      if (!pr) return null;
      const state = parsePullRequestState(pr.status);
      if (state) rememberPullRequestState(prHtmlUrl(reference), state);
      // A title can be known even when GitHub totals are unavailable.
      return {
        title: pr.name ?? undefined,
        state,
        counts:
          pr.additions != null && pr.deletions != null
            ? { additions: pr.additions, deletions: pr.deletions }
            : undefined,
      };
    },
    staleTime: 30_000,
    refetchOnWindowFocus: true,
    refetchOnReconnect: true,
    retry: false,
  };
}

/** One guarded source shared by the header and sidebar; never suspends them. */
export function createPullRequestStatsSource(
  url: Accessor<string | undefined>,
  captureId: Accessor<string | undefined>
) {
  const query = useQuery(() =>
    pullRequestStatsQueryOptions(url(), captureId())
  );
  const lastReported = useQuery(() => pullRequestStateQueryOptions(url()));
  const stats = () => (query.isSuccess ? (query.data ?? undefined) : undefined);
  // Only this capture's latest read, when it succeeded and reported a state,
  // is current; otherwise the synced record decides before the last report.
  const state = (): LivePullRequestState => ({
    state: queryReadyGate(lastReported)
      ? (lastReported.data ?? undefined)
      : undefined,
    current: query.isSuccess && query.data?.state !== undefined,
  });
  return { stats, state };
}
