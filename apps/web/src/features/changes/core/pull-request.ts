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
