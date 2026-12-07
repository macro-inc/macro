export function pullRequestNumber(url: string): number | undefined {
  const match = /\/pull\/(\d+)(?:[/?#]|$)/.exec(url);
  return match ? Number(match[1]) : undefined;
}

/** GitHub's state of a pull request. */
export type PullRequestState = 'open' | 'closed' | 'merged';

export function parsePullRequestState(
  value: unknown
): PullRequestState | undefined {
  return value === 'open' || value === 'closed' || value === 'merged'
    ? value
    : undefined;
}

/**
 * One state from GitHub's live read and Macro's synced record, which refresh
 * independently. A merge is final on GitHub, so either source reporting it
 * wins; otherwise the live read, which can see a reopen, decides.
 */
export function combinePullRequestState(
  live: PullRequestState | undefined,
  synced: PullRequestState | undefined
): PullRequestState | undefined {
  if (live === 'merged' || synced === 'merged') return 'merged';
  return live ?? synced;
}
