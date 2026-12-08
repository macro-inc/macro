import { throwOnErr } from '@core/util/result';
import { queryClient } from '@queries/client';
import { authServiceClient } from '@service-auth/client';
import { useQuery } from '@tanstack/solid-query';
import { type Accessor, createSignal, onCleanup } from 'solid-js';
import {
  parseGithubPrUrl,
  prDisplayName,
  prHtmlUrl,
  toGithubKey,
} from '../../block-pr/util/prKey';
import {
  type LivePullRequestState,
  latestReportedState,
  type PullRequestState,
  parsePullRequestState,
} from '../core/pull-request';
import { changesKeys } from './keys';

interface PullRequestStats {
  title: string | undefined;
  /** What GitHub reported in this read, if anything. */
  state: PullRequestState | undefined;
  /** When this read reported none, the last state cached for the PR. */
  previousState?: PullRequestState;
  counts: { additions: number; deletions: number } | undefined;
}

function isPullRequestStats(value: unknown): value is PullRequestStats {
  return typeof value === 'object' && value !== null && 'counts' in value;
}

function canonicalGithubKey(url: string | undefined): string {
  const reference = url ? parseGithubPrUrl(url) : null;
  return reference ? toGithubKey(reference).toLowerCase() : '';
}

/**
 * The state GitHub last reported for a PR in any cached capture's read, so a
 * read without one, a remount, a new capture, or other URL casing keeps it.
 * Only committed reads are cached; a canceled or failed one never counts.
 */
export function lastReportedPullRequestState(
  url: string | undefined
): PullRequestState | undefined {
  const githubKey = canonicalGithubKey(url);
  if (!githubKey) return undefined;
  const prefix = changesKeys
    .pullRequestStats(githubKey, '')
    .queryKey.slice(0, -1);
  return latestReportedState(
    queryClient
      .getQueryCache()
      .findAll({ queryKey: prefix })
      .map((query) => ({
        state: isPullRequestStats(query.state.data)
          ? (query.state.data.state ?? query.state.data.previousState)
          : undefined,
        at: query.state.dataUpdatedAt,
      }))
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
        (pr) => pr.githubKey.toLowerCase() === canonicalKey
      );
      if (!pr) return null;
      const state = parsePullRequestState(pr.status);
      // A title can be known even when GitHub totals are unavailable.
      return {
        title: pr.name ?? undefined,
        state,
        ...(state ? {} : { previousState: lastReportedPullRequestState(url) }),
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
  // Any capture of the PR can learn its state, so a cached read of one counts.
  const [revision, setRevision] = createSignal(0);
  const scope = changesKeys.pullRequestStats._def;
  const unsubscribe = queryClient.getQueryCache().subscribe((event) => {
    if (!['added', 'updated', 'removed'].includes(event.type)) return;
    if (scope.some((part, index) => event.query.queryKey[index] !== part)) {
      return;
    }
    setRevision((current) => current + 1);
  });
  onCleanup(unsubscribe);
  // Only this capture's latest read, when it succeeded and reported a state,
  // is current; otherwise the synced record decides before the last report.
  const state = (): LivePullRequestState => {
    revision();
    const current = query.isSuccess && query.data?.state !== undefined;
    return { state: lastReportedPullRequestState(url()), current };
  };
  return { stats, state };
}
