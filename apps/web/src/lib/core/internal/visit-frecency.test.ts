import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  recordItemVisit,
  resetVisitFrecencyForTests,
  visitFrecencyScorer,
} from './visit-frecency';

describe('visit frecency store', () => {
  afterEach(() => {
    vi.useRealTimers();
    localStorage.clear();
    resetVisitFrecencyForTests();
  });

  it('keeps each person their own opens across reloads', () => {
    vi.useFakeTimers({ now: Date.parse('2026-12-14T12:00:00Z') });
    recordItemVisit('user-1', 'channel');
    vi.advanceTimersByTime(60 * 60 * 1000);
    recordItemVisit('user-1', 'channel');
    resetVisitFrecencyForTests();

    expect(visitFrecencyScorer('user-1')('channel')).toBeCloseTo(2, 2);
    expect(visitFrecencyScorer('user-2')('channel')).toBe(0);
    expect(visitFrecencyScorer(undefined)('channel')).toBe(0);
  });

  it('ignores stored data it cannot read', () => {
    localStorage.setItem('macro:visit-frecency:v1:user-1', '{not json');
    expect(visitFrecencyScorer('user-1')('channel')).toBe(0);
    localStorage.setItem(
      'macro:visit-frecency:v1:user-2',
      JSON.stringify({ channel: { score: 'x' } })
    );
    expect(visitFrecencyScorer('user-2')('channel')).toBe(0);
  });
});
