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
  channels: (name) => (name.toLowerCase() === 'battlefield' ? ['c1'] : []),
};

describe('unmatchedSearchOperator', () => {
  it('names the operator that reaches nothing', () => {
    expect(unmatchedSearchOperator('tag:nonexistenttag', LOOKUP)).toEqual({
      kind: 'tag',
      name: 'nonexistenttag',
      term: 'tag:nonexistenttag',
    });
    expect(unmatchedSearchOperator('budget in:#battle', LOOKUP)).toEqual({
      kind: 'channel',
      name: 'battle',
      term: 'in:#battle',
    });
    expect(unmatchedSearchOperator('assignee:pine', LOOKUP)).toEqual({
      kind: 'person',
      name: 'pine',
      term: 'assignee:pine',
    });
  });

  it('names nothing when every operator reaches something', () => {
    expect(
      unmatchedSearchOperator(
        'tag:Finance in:#battlefield assignee:me inbox:me@example.com budget',
        LOOKUP
      )
    ).toBeUndefined();
    expect(unmatchedSearchOperator('budget', LOOKUP)).toBeUndefined();
  });
});

describe('closestName', () => {
  it('offers a name it starts, then one holding it, then one a letter off', () => {
    expect(closestName('battle', ['general', 'battlefield'])).toBe(
      'battlefield'
    );
    expect(closestName('field', ['general', 'battlefield'])).toBe(
      'battlefield'
    );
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
  });
});

const VALUES: SearchOperatorValues = {
  people: [{ id: 'u1', email: 'pine.martin@example.com', name: 'Pine Martin' }],
  tags: ['Finance', 'Legal'],
  inboxes: ['me@example.com'],
  channels: [
    { id: 'c1', name: 'general' },
    { id: 'c2', name: 'battle plans' },
  ],
};

describe('searchOperatorFix', () => {
  const fix = (text: string) => {
    const unmatched = unmatchedSearchOperator(text, LOOKUP);
    return unmatched && searchOperatorFix(text, unmatched, VALUES);
  };

  it('writes the closest known name over the one that reaches nothing', () => {
    expect(fix('budget in:#battle')).toEqual({
      label: '#battle plans',
      text: 'budget in:#"battle plans"',
    });
    expect(fix('tag:finanse q3')).toEqual({
      label: 'Finance',
      text: 'tag:Finance q3',
    });
    expect(fix('Assignee:pine')).toEqual({
      label: 'Pine Martin',
      text: 'assignee:pine.martin@example.com',
    });
  });

  it('offers nothing when no name is close', () => {
    expect(fix('tag:nonexistenttag')).toBeUndefined();
  });
});
