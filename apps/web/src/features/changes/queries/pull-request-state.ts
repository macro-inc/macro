import { usePullRequestByGithubKeyQuery } from '@queries/storage/pr-mention';
import { type Accessor, createMemo } from 'solid-js';
import { parseGithubPrUrl, toGithubKey } from '../../block-pr/util/prKey';
import {
  type PullRequestState,
  type PullRequestStateReading,
  parsePullRequestState,
} from '../core/pull-request';

/** The PR state on a synced pull-request record's metadata, if any. */
export function storedPullRequestState(
  entity: { foreignEntitySource: string; metadata: unknown } | null | undefined
): PullRequestState | undefined {
  if (entity?.foreignEntitySource !== 'github_pull_request') return undefined;
  const metadata = entity.metadata;
  if (!metadata || typeof metadata !== 'object') return undefined;
  return parsePullRequestState(Reflect.get(metadata, 'status'));
}

/**
 * The state Macro last synced for a PR (GitHub App webhooks and viewer
 * refreshes), shared with the session header's PR chip. It covers viewers
 * whose own GitHub link cannot read the PR. Never suspends, and a failed
 * refetch keeps the cached record.
 */
export function createStoredPullRequestStateSource(
  url: Accessor<string | undefined>
): Accessor<PullRequestStateReading | undefined> {
  const githubKey = createMemo(() => {
    const value = url();
    const reference = value ? parseGithubPrUrl(value) : null;
    return reference ? toGithubKey(reference) : undefined;
  });
  const query = usePullRequestByGithubKeyQuery(githubKey);
  return () =>
    query.isPending
      ? undefined
      : {
          state: storedPullRequestState(query.data),
          readAt: query.dataUpdatedAt,
        };
}
