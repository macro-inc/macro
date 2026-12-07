import { describe, expect, it } from 'vitest';
import {
  combinePullRequestState,
  type LivePullRequestState,
  type PullRequestState,
  parsePullRequestState,
  rememberReportedState,
} from './pull-request';

const current = (state?: PullRequestState): LivePullRequestState => ({
  state,
  current: state !== undefined,
});
const lastKnown = (state?: PullRequestState): LivePullRequestState => ({
  state,
  current: false,
});

describe('combinePullRequestState', () => {
  it('reports a merge from either source, however the other lags', () => {
    expect(combinePullRequestState(current('open'), 'merged')).toBe('merged');
    expect(combinePullRequestState(current('merged'), 'open')).toBe('merged');
    expect(combinePullRequestState(lastKnown('merged'), 'open')).toBe('merged');
    expect(combinePullRequestState(current(), 'merged')).toBe('merged');
  });

  it('lets a current live read decide close and reopen', () => {
    expect(combinePullRequestState(current('open'), 'closed')).toBe('open');
    expect(combinePullRequestState(current('closed'), 'open')).toBe('closed');
  });

  it('prefers the synced record once the live read stops reporting', () => {
    expect(combinePullRequestState(lastKnown('open'), 'closed')).toBe('closed');
    expect(combinePullRequestState(lastKnown('closed'), 'open')).toBe('open');
    expect(combinePullRequestState(lastKnown('closed'), undefined)).toBe(
      'closed'
    );
    expect(combinePullRequestState(current(), 'closed')).toBe('closed');
    expect(combinePullRequestState(current(), undefined)).toBeUndefined();
  });

  it('keeps the last reported state for the same PR only', () => {
    const url = 'https://github.com/o/r/pull/1';
    const merged = rememberReportedState(
      { url: undefined, state: undefined },
      url,
      'merged'
    );
    expect(rememberReportedState(merged, url, undefined).state).toBe('merged');
    expect(rememberReportedState(merged, url, 'open').state).toBe('open');
    expect(
      rememberReportedState(merged, 'https://github.com/o/r/pull/2', undefined)
        .state
    ).toBeUndefined();
  });

  it('parses only GitHub pull request states', () => {
    expect(parsePullRequestState('closed')).toBe('closed');
    expect(parsePullRequestState('draft')).toBeUndefined();
    expect(parsePullRequestState(null)).toBeUndefined();
  });
});
