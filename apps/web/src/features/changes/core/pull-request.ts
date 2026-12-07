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

/** A PR state and when the client read it (ms since epoch). */
export type PullRequestStateReading = {
  state: PullRequestState | undefined;
  readAt: number;
};

/**
 * The most recent known state. GitHub's live read and Macro's synced record
 * each refresh on their own (a push updates the record first, a refetch the
 * live read), so whichever arrived last is current.
 */
export function latestPullRequestState(
  ...readings: (PullRequestStateReading | undefined)[]
): PullRequestState | undefined {
  let latest: PullRequestStateReading | undefined;
  for (const reading of readings) {
    if (!reading?.state) continue;
    if (!latest || reading.readAt > latest.readAt) latest = reading;
  }
  return latest?.state;
}
