import { describe, expect, it } from 'vitest';
import { storedPullRequestState } from './pull-request-state';

const record = (metadata: unknown, source = 'github_pull_request') => ({
  foreignEntitySource: source,
  metadata,
});

describe('storedPullRequestState', () => {
  it('reads the synced state of a pull-request record', () => {
    expect(storedPullRequestState(record({ status: 'merged' }))).toBe('merged');
    expect(storedPullRequestState(record({ status: 'closed' }))).toBe('closed');
    expect(storedPullRequestState(record({ status: 'open' }))).toBe('open');
  });

  it('knows no state without a pull-request record carrying one', () => {
    expect(storedPullRequestState(null)).toBeUndefined();
    expect(storedPullRequestState(undefined)).toBeUndefined();
    expect(storedPullRequestState(record(null))).toBeUndefined();
    expect(storedPullRequestState(record({}))).toBeUndefined();
    expect(storedPullRequestState(record({ status: 'draft' }))).toBeUndefined();
    expect(
      storedPullRequestState(record({ status: 'merged' }, 'github_issue'))
    ).toBeUndefined();
  });
});
