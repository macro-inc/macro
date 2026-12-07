import { throwOnErr } from '@core/util/result';
import { queryReadyGate } from '@queries/gate';
import { authServiceClient } from '@service-auth/client';
import { useQuery } from '@tanstack/solid-query';
import { type Accessor, createMemo } from 'solid-js';
import {
  parseGithubPrUrl,
  prDisplayName,
  prHtmlUrl,
  toGithubKey,
} from '../../block-pr/util/prKey';
import {
  type LivePullRequestState,
  parsePullRequestState,
  type ReportedPullRequestState,
  rememberReportedState,
} from '../core/pull-request';
import { changesKeys } from './keys';

export function pullRequestStatsQueryOptions(
  url: string | undefined,
  captureId?: string
) {
  const reference = url ? parseGithubPrUrl(url) : null;
  const githubKey = reference ? toGithubKey(reference) : '';
  const canonicalGithubKey = githubKey.toLowerCase();
  return {
    queryKey: changesKeys.pullRequestStats(canonicalGithubKey, captureId ?? '')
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
        (pr) => pr.githubKey.toLowerCase() === canonicalGithubKey
      );
      if (!pr) return null;
      // A title can be known even when GitHub totals are unavailable.
      return {
        title: pr.name ?? undefined,
        state: parsePullRequestState(pr.status),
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
  const stats = () => (query.isSuccess ? (query.data ?? undefined) : undefined);
  // A failed refresh, a new capture's first fetch, or a GitHub lookup that
  // answers without a state keeps the last state reported for this PR.
  const reported = createMemo<ReportedPullRequestState>(
    (previous) =>
      rememberReportedState(
        previous,
        url(),
        queryReadyGate(query) ? query.data?.state : undefined
      ),
    { url: undefined, state: undefined }
  );
  const state = (): LivePullRequestState => ({
    state: reported().state,
    current: query.isSuccess && query.data?.state !== undefined,
  });
  return { stats, state };
}
