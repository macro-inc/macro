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
 * GitHub's live read through the viewer's account: the last state it reported
 * for the PR, and whether its latest fetch reported one.
 */
export interface LivePullRequestState {
  state: PullRequestState | undefined;
  current: boolean;
}

/**
 * One state from GitHub's live read and Macro's synced record, which refresh
 * independently. A merge is final on GitHub, so either source reporting it
 * wins. Otherwise a current live read, which can see a reopen, decides; when
 * its latest fetch failed or reported no state, the synced record does.
 */
export function combinePullRequestState(
  live: LivePullRequestState,
  synced: PullRequestState | undefined
): PullRequestState | undefined {
  if (live.state === 'merged' || synced === 'merged') return 'merged';
  if (live.current) return live.state;
  return synced ?? live.state;
}

/** A state GitHub reported for a PR in one cached read, and when it was read. */
export interface PullRequestReport {
  state: PullRequestState | undefined;
  at: number;
}

/**
 * The state GitHub last reported across a PR's cached reads. A merge is final
 * on GitHub, so one wins over any read that finished after it.
 */
export function latestReportedState(
  reports: readonly PullRequestReport[]
): PullRequestState | undefined {
  let latest: PullRequestReport | undefined;
  for (const report of reports) {
    if (report.state === 'merged') return 'merged';
    if (report.state && (!latest || report.at > latest.at)) latest = report;
  }
  return latest?.state;
}
