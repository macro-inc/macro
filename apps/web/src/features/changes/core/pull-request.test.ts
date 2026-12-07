import { describe, expect, it } from 'vitest';
import { latestPullRequestState, parsePullRequestState } from './pull-request';

describe('latestPullRequestState', () => {
  it('takes the state read most recently from either source', () => {
    const live = { state: 'open' as const, readAt: 1 };
    const synced = { state: 'merged' as const, readAt: 2 };
    expect(latestPullRequestState(live, synced)).toBe('merged');
    expect(latestPullRequestState({ state: 'open', readAt: 3 }, synced)).toBe(
      'open'
    );
  });

  it('ignores sources that do not know the state', () => {
    expect(
      latestPullRequestState(
        { state: 'merged', readAt: 1 },
        { state: undefined, readAt: 5 }
      )
    ).toBe('merged');
    expect(latestPullRequestState(undefined, undefined)).toBeUndefined();
  });

  it('parses only GitHub pull request states', () => {
    expect(parsePullRequestState('closed')).toBe('closed');
    expect(parsePullRequestState('draft')).toBeUndefined();
    expect(parsePullRequestState(null)).toBeUndefined();
  });
});
