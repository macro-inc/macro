import { describe, expect, it } from 'vitest';
import { soupQueryExcludesDone } from './excludes-done';

const literal = (notificationState: string) => ({
  literal: { notificationState },
});
const or = (left: unknown, right: unknown) => ({ or: { left, right } });
const and = (left: unknown, right: unknown) => ({ and: { left, right } });

// Keys carry the list's GraphQL Soup input; done-excluding lists read the
// inbox or an active notification-state filter.
describe('soupQueryExcludesDone', () => {
  it('recognizes the inbox and active-state filters', () => {
    const cases = [
      { emailView: 'INBOX' },
      { filters: { emailFilter: or(literal('UNSEEN'), literal('SEEN')) } },
      { filters: { documentFilter: literal('UNSEEN') } },
      {
        filters: {
          documentFilter: and(literal('UNSEEN'), { literal: { id: 'd-1' } }),
        },
      },
    ];
    for (const input of cases)
      expect(soupQueryExcludesDone([input])).toBe(true);
  });

  it('keeps done-inclusive views', () => {
    expect(soupQueryExcludesDone([{ emailView: 'ALL' }])).toBe(false);
    expect(soupQueryExcludesDone([{ filters: {} }])).toBe(false);
  });

  it('does not treat negated or mixed-OR state filters as active-only', () => {
    const active = literal('UNSEEN');
    const cases = [
      { not: active },
      or(active, literal('DONE')),
      or(active, { literal: { id: 'e-1' } }),
      literal('DONE'),
    ];
    for (const documentFilter of cases)
      expect(soupQueryExcludesDone([{ filters: { documentFilter } }])).toBe(
        false
      );
  });

  it('accepts an arriving item only in a state every filter admits', () => {
    const input = { filters: { documentFilter: literal('UNSEEN') } };
    expect(soupQueryExcludesDone([input], 'unseen')).toBe(true);
    expect(soupQueryExcludesDone([input], 'seen')).toBe(false);
    expect(
      soupQueryExcludesDone(
        [{ emailView: 'INBOX', filters: { emailFilter: literal('SEEN') } }],
        'unseen'
      )
    ).toBe(false);
  });
});
