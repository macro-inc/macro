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

interface PullRequestStats {
  title: string | undefined;
  /** What GitHub reported in this read, if anything. */
  state: PullRequestState | undefined;
  /** When this read reported no state, the last one an earlier read did. */
  previousState?: PullRequestState;
  counts: { additions: number; deletions: number } | undefined;
}

function isPullRequestStats(value: unknown): value is PullRequestStats {
  return typeof value === 'object' && value !== null && 'counts' in value;
}

/**
 * The state GitHub last reported for this PR in any cached capture, so a lookup
 * that answers without one, a remount, or a new capture does not forget it.
 */
function lastReportedState(
  canonicalGithubKey: string
): PullRequestState | undefined {
  const prefix = changesKeys
    .pullRequestStats(canonicalGithubKey, '')
    .queryKey.slice(0, -1);
  let latest: { at: number; state: PullRequestState } | undefined;
  for (const query of queryClient.getQueryCache().findAll({
    queryKey: prefix,
  })) {
    const data = query.state.data;
    if (!isPullRequestStats(data)) continue;
    const state = data.state ?? data.previousState;
    const at = query.state.dataUpdatedAt;
    if (state && (!latest || at > latest.at)) latest = { at, state };
  }
  return latest?.state;
}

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
    queryFn: async (): Promise<PullRequestStats | null> => {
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
      const state = parsePullRequestState(pr.status);
      // A title can be known even when GitHub totals are unavailable.
      return {
        title: pr.name ?? undefined,
        state,
        ...(state
          ? {}
          : { previousState: lastReportedState(canonicalGithubKey) }),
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
  // Only a successful read that reported a state is current. After a failed
  // refresh or a read without one, the synced record decides, and the last
  // state GitHub reported is kept for when the record has none.
  const state = (): LivePullRequestState => {
    const data = queryReadyGate(query) ? query.data : undefined;
    return {
      state: data?.state ?? data?.previousState,
      current: query.isSuccess && data?.state !== undefined,
    };
  };
  return { stats, state };
}
