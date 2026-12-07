import { describe, expect, it } from 'vitest';
import { reviewSuggestion } from '../tests/fixtures';
import { type FeedEntry, groupByPriority, type RowState } from './lists';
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
