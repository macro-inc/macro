import { describe, expect, it } from 'vitest';
import {
  backgroundSuggestion,
  composerSuggestion,
  replySuggestion,
  reviewSuggestion,
  routineSuggestion,
} from '../tests/fixtures';
import {
  checkAction,
  type FeedEntry,
  groupByPriority,
  type RowState,
} from './lists';
import type { Suggestion } from './suggestion';

function row(suggestion: Suggestion, state: RowState = 'open'): FeedEntry {
  return {
    suggestion,
    state,
    isNew: false,
    busy: false,
    failed: false,
    changed: false,
    canUndo: false,
  };
}

describe('groupByPriority', () => {
  it('bands rows at 70 and 40, keeps each band in the order given, and leaves out an empty band', () => {
    const ranked = (id: string, importance: number) =>
      row({ ...reviewSuggestion, id, importance });
    const groups = groupByPriority([
      ranked('a', 40),
      ranked('b', 100),
      ranked('c', 69),
      ranked('d', 70),
    ]);

    expect(
      groups.map(({ priority, entries }) => [
        priority,
        entries.map((entry) => entry.suggestion.id),
      ])
    ).toEqual([
      ['high', ['b', 'd']],
      ['medium', ['a', 'c']],
    ]);
    expect(groupByPriority([ranked('e', 39)])[0]?.priority).toBe('low');
  });
});

describe('checkAction', () => {
  it('marks done only what taking up finishes, and dismisses a run or a reply', () => {
    expect(checkAction(row(reviewSuggestion))).toBe('done');
    expect(checkAction(row(composerSuggestion))).toBe('done');
    expect(checkAction(row(backgroundSuggestion))).toBe('dismiss');
    expect(checkAction(row(backgroundSuggestion, 'failed'))).toBe('dismiss');
    expect(checkAction(row(replySuggestion))).toBe('dismiss');
  });

  it('offers nothing for a run under way, a settled row, or a routine idea', () => {
    expect(checkAction(row(backgroundSuggestion, 'running'))).toBeUndefined();
    expect(checkAction(row(reviewSuggestion, 'markedDone'))).toBeUndefined();
    expect(checkAction(row(reviewSuggestion, 'dismissed'))).toBeUndefined();
    expect(checkAction(row(routineSuggestion))).toBeUndefined();
  });
});
