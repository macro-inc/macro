import { describe, expect, it } from 'vitest';
import type { SearchOperatorValues } from './search-operator-completions';
import type { SearchOperatorLookup } from './search-operator-filters';
import {
  closestName,
  searchOperatorFix,
  searchWaitReason,
  unmatchedSearchOperator,
} from './search-unmatched';

const LOOKUP: SearchOperatorLookup = {
  userId: 'macro|me@example.com',
  tags: (name) =>
    name.toLowerCase() === 'finance'
      ? [{ propertyId: 'tags', optionId: 'finance' }]
      : [],
  inboxes: (address) =>
    address.toLowerCase() === 'me@example.com' ? ['inbox-1'] : [],
  channels: (name) => (name.toLowerCase() === 'launchpad' ? ['c1'] : []),
};

describe('unmatchedSearchOperator', () => {
  it('names the operator that reaches nothing', () => {
    expect(unmatchedSearchOperator('tag:nonexistenttag', LOOKUP)).toEqual({
      kind: 'tag',
      name: 'nonexistenttag',
      start: 0,
      end: 18,
    });
    expect(unmatchedSearchOperator('budget in:#launch', LOOKUP)).toEqual({
      kind: 'channel',
      name: 'launch',
      start: 7,
      end: 17,
    });
    expect(unmatchedSearchOperator('assignee:pine', LOOKUP)).toEqual({
      kind: 'person',
      name: 'pine',
      start: 0,
      end: 13,
    });
    // A whole quoted phrase is words, though it starts like an operator.
    expect(
      unmatchedSearchOperator('"author: Jane Doe"', LOOKUP)
    ).toBeUndefined();
    // Quoted, a full name keeps its space and reads as words, not an address.
    expect(unmatchedSearchOperator('author:"Pine Martin"', LOOKUP)).toEqual({
      kind: 'person',
      name: 'Pine Martin',
      start: 0,
      end: 20,
    });
  });

  it('names nothing when every operator reaches something', () => {
    expect(
      unmatchedSearchOperator(
        'tag:Finance in:#launchpad assignee:me inbox:me@example.com budget',
        LOOKUP
      )
    ).toBeUndefined();
    expect(unmatchedSearchOperator('budget', LOOKUP)).toBeUndefined();
  });

  it('reads the query whole, so in:# beside email names a label', () => {
    expect(
      unmatchedSearchOperator('type:email in:#receipts budget', LOOKUP)
    ).toBeUndefined();
    expect(
      unmatchedSearchOperator('budget in:#receipts', LOOKUP)
    ).toMatchObject({ kind: 'channel', name: 'receipts' });
  });

  it('reads a bound token as what it stands for', () => {
    expect(
      unmatchedSearchOperator('in:#general budget', LOOKUP, [
        { token: 'in:#general', channelIds: ['c9'] },
      ])
    ).toBeUndefined();
  });

  it('reads a known name of several words whole, as the search does', () => {
    const lookup: SearchOperatorLookup = {
      ...LOOKUP,
      tags: (name) =>
        name.toLowerCase() === 'q3 plan'
          ? [{ propertyId: 'tags', optionId: 'q3' }]
          : [],
      channels: (name) => (name.toLowerCase() === 'launch pad' ? ['c2'] : []),
    };
    expect(
      unmatchedSearchOperator('budget tag:Q3 plan', lookup)
    ).toBeUndefined();
    expect(
      unmatchedSearchOperator('in:#launch pad budget', lookup)
    ).toBeUndefined();
    expect(unmatchedSearchOperator('budget tag:Q4 plan', lookup)).toEqual({
      kind: 'tag',
      name: 'Q4',
      start: 7,
      end: 13,
    });
  });

  it('names nothing of a kind whose names are still loading', () => {
    const channelsLoading: SearchOperatorLookup = {
      ...LOOKUP,
      pending: (kind) => kind === 'channel',
    };
    expect(
      unmatchedSearchOperator('budget in:#launch', channelsLoading)
    ).toBeUndefined();
    // Kinds that have loaded still say what they lack.
    expect(
      unmatchedSearchOperator('in:#launch tag:nope', channelsLoading)
    ).toMatchObject({ kind: 'tag', name: 'nope' });
    const inboxesLoading: SearchOperatorLookup = {
      ...LOOKUP,
      pending: (kind) => kind === 'inbox',
    };
    expect(unmatchedSearchOperator('inbox:me', inboxesLoading)).toBeUndefined();
    expect(
      unmatchedSearchOperator('budget inbox:work@example.com', inboxesLoading)
    ).toBeUndefined();
  });

  it('waits while a person may still become me', () => {
    expect(unmatchedSearchOperator('assignee:m', LOOKUP)).toBeUndefined();
    expect(unmatchedSearchOperator('author:ME', LOOKUP)).toBeUndefined();
    expect(
      unmatchedSearchOperator('assignee:pine@example.com', LOOKUP)
    ).toBeUndefined();
  });

  it('names an inbox written as me, which inbox: does not take', () => {
    expect(unmatchedSearchOperator('inbox:me', LOOKUP)).toEqual({
      kind: 'inbox',
      name: 'me',
      start: 0,
      end: 8,
    });
  });
});

describe('closestName', () => {
  it('offers a name it starts, then one holding it, then one a letter off', () => {
    expect(closestName('launch', ['general', 'launchpad'])).toBe('launchpad');
    expect(closestName('pad', ['general', 'launchpad'])).toBe('launchpad');
    expect(closestName('finanse', ['Finance', 'Legal'])).toBe('Finance');
    expect(closestName('nonexistenttag', ['Finance', 'Legal'])).toBeUndefined();
    expect(
      closestName('zzqxnonexistent', ['🦋🧭🍒⚙️🐙🎷🪐🧊🍄🚲'])
    ).toBeUndefined();
    expect(closestName('🦋🧭🍒x', ['🦋🧭🍒🐙'])).toBe('🦋🧭🍒🐙');
  });
});

describe('searchWaitReason', () => {
  it('says what an unsent search waits for', () => {
    expect(searchWaitReason('-budget', [])).toBe('left-out');
    expect(searchWaitReason('type:task -budget', [])).toBe('left-out');
    expect(searchWaitReason('status:', [])).toBe('unfinished');
    expect(searchWaitReason('type:channel from:ana@example.com', [])).toBe(
      'sender'
    );
  });
});

const VALUES: SearchOperatorValues = {
  people: [{ id: 'u1', email: 'pine.martin@example.com', name: 'Pine Martin' }],
  tags: ['Finance', 'Legal', 'Q3 plan'],
  inboxes: ['me@example.com'],
  channels: [
    { id: 'c1', name: 'general' },
    { id: 'c2', name: 'launch plans' },
  ],
};

describe('searchOperatorFix', () => {
  const fix = (text: string) => {
    const unmatched = unmatchedSearchOperator(text, LOOKUP);
    return unmatched && searchOperatorFix(text, unmatched, VALUES);
  };

  it('writes the closest known name over the one that reaches nothing', () => {
    expect(fix('budget in:#launch')).toEqual({
      label: '#launch plans',
      text: 'budget in:#"launch plans"',
    });
    expect(fix('tag:finanse q3')).toEqual({
      label: 'Finance',
      text: 'tag:Finance q3',
    });
    expect(fix('Assignee:pine')).toEqual({
      label: 'Pine Martin',
      text: 'assignee:pine.martin@example.com',
    });
    // Quotes go with the token they surround.
    expect(fix('budget author:"Pine Martin" q3')).toEqual({
      label: 'Pine Martin',
      text: 'budget author:pine.martin@example.com q3',
    });
    expect(fix('"author:pine"')).toEqual({
      label: 'Pine Martin',
      text: 'author:pine.martin@example.com',
    });
  });

  it('offers nothing when no name is close', () => {
    expect(fix('tag:nonexistenttag')).toBeUndefined();
    // Two letters held inside a longer name are too loose to offer.
    expect(fix('in:#le')).toBeUndefined();
  });

  it('writes over the token that names nothing, wherever it sits', () => {
    expect(fix('tag:finance OR tag:fin')).toEqual({
      label: 'Finance',
      text: 'tag:finance OR tag:Finance',
    });
    expect(fix('tag:"Q3 planz" budget')).toEqual({
      label: 'Q3 plan',
      text: 'tag:"Q3 plan" budget',
    });
    expect(
      searchOperatorFix(
        'tag:$',
        { kind: 'tag', name: '$', start: 0, end: 5 },
        { ...VALUES, tags: ['$$'] }
      )
    ).toEqual({ label: '$$', text: 'tag:$$' });
  });
});
