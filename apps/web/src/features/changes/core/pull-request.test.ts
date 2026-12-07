import { describe, expect, it } from 'vitest';
import { combinePullRequestState, parsePullRequestState } from './pull-request';

describe('combinePullRequestState', () => {
  it('reports a merge from either source, however the other lags', () => {
    expect(combinePullRequestState('open', 'merged')).toBe('merged');
    expect(combinePullRequestState('merged', 'open')).toBe('merged');
    expect(combinePullRequestState(undefined, 'merged')).toBe('merged');
  });

  it('lets the live read decide close and reopen, else the synced record', () => {
    expect(combinePullRequestState('open', 'closed')).toBe('open');
    expect(combinePullRequestState('closed', 'open')).toBe('closed');
    expect(combinePullRequestState(undefined, 'closed')).toBe('closed');
    expect(combinePullRequestState(undefined, undefined)).toBeUndefined();
  });

  it('parses only GitHub pull request states', () => {
    expect(parsePullRequestState('closed')).toBe('closed');
    expect(parsePullRequestState('draft')).toBeUndefined();
    expect(parsePullRequestState(null)).toBeUndefined();
  });
});
