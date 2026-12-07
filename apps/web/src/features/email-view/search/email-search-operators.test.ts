import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import {
  canMailAddress,
  completeEmailSearchOperator,
  emailSearchCompletionText,
  isUnfinishedEmailSearchOperator,
  matchEmailSearchLabels,
  readsAsEmailSearchOperator,
  typedEmailSearchValue,
  wordFilterAtEnd,
} from './email-search-operators';

type TypedOperator = { typed: string; operator: boolean };

// The search service's tests read the same cases, so the field draws exactly
// the terms the service reads as operators.
const repositoryRoot = resolve(
  dirname(fileURLToPath(import.meta.url)),
  '../../../../../..'
);
const TYPED_OPERATORS: TypedOperator[] = JSON.parse(
  readFileSync(
    resolve(
      repositoryRoot,
      'crates/search/search_service/inbound/src/api/search/email_operators/typed_operators.json'
    ),
    'utf8'
  )
);

describe('readsAsEmailSearchOperator', () => {
  it.each(TYPED_OPERATORS)('$typed: $operator', ({ typed, operator }) => {
    expect(readsAsEmailSearchOperator(typed)).toBe(operator);
  });
});

describe('isUnfinishedEmailSearchOperator', () => {
  it('holds an operator with no value yet, or part of one', () => {
    for (const typed of [
      'subject:',
      '-from:',
      'is:',
      'is:un',
      'has:att',
      'after:',
      'after:2026',
      'after:2026/',
      'after:2026/0',
      'before:2026/06',
      'before:2026/06/',
      'before:2026/12/0',
      'newer_than:3',
      '-in:',
      '-in:se',
      'label:“',
    ]) {
      expect(isUnfinishedEmailSearchOperator(typed), typed).toBe(true);
    }
  });

  it('lets a finished operator, a value that can no longer be one, or a word through', () => {
    for (const typed of [
      'subject:lunch',
      'is:unread',
      'is:important',
      'newer_than:3x',
      'after:2026/06/01',
      'after:2026/13/01',
      'after:2026/02/30',
      'after:2026/13/',
      'after:2026/0/',
      'after:2026/01-05',
      '-in:sent',
      '-in:berlin',
      'after:/',
      'newer_than:-',
      'constructor:',
      '__proto__:x',
      'lunch',
      're:',
    ]) {
      expect(isUnfinishedEmailSearchOperator(typed), typed).toBe(false);
    }
  });
});

describe('completeEmailSearchOperator', () => {
  const texts = (token: string) =>
    completeEmailSearchOperator(token).map(emailSearchCompletionText);

  it('offers the operators whose names start with two or more letters typed', () => {
    expect(texts('s')).toEqual([]);
    expect(texts('su')).toEqual(['subject:']);
    expect(texts('Ne')).toEqual(['newer_than:']);
    expect(texts('-fr')).toEqual(['-from:']);
    expect(texts('budget')).toEqual([]);
  });

  it('offers the values that finish is: and has:', () => {
    expect(texts('is:')).toEqual([
      'is:unread ',
      'is:read ',
      'is:starred ',
      'is:shared ',
    ]);
    expect(texts('is:s')).toEqual(['is:starred ', 'is:shared ']);
    expect(texts('-has:')).toEqual(['-has:attachment ']);
    expect(texts('subject:')).toEqual([]);
  });

  it('offers nothing inside a quoted phrase, or for a name that is not an operator', () => {
    expect(texts('"su')).toEqual([]);
    expect(texts('constructor:')).toEqual([]);
    expect(texts('__proto__:')).toEqual([]);
  });
});

describe('typedEmailSearchValue', () => {
  it('names the person or label typed after an operator that takes one', () => {
    expect(typedEmailSearchValue('from:an')).toEqual({
      kind: 'person',
      key: 'from',
      exclude: false,
      value: 'an',
    });
    expect(typedEmailSearchValue('-Cc:')).toEqual({
      kind: 'person',
      key: 'cc',
      exclude: true,
      value: '',
    });
    expect(typedEmailSearchValue('label:"team off')).toEqual({
      kind: 'label',
      key: 'label',
      exclude: false,
      value: 'team off',
    });
    expect(typedEmailSearchValue('in:trav')?.kind).toBe('label');
  });

  it('names nothing for other operators or words', () => {
    for (const token of ['subject:lunch', 'is:', 'from', 'lunch', '--from:x']) {
      expect(typedEmailSearchValue(token), token).toBeUndefined();
    }
  });
});

describe('emailSearchCompletionText for people and labels', () => {
  it('names a person by address and quotes a label with a space', () => {
    expect(
      emailSearchCompletionText({
        kind: 'person',
        key: 'from',
        exclude: true,
        person: { id: 'u1', email: 'ana@example.com', name: 'Ana Lopez' },
      })
    ).toBe('-from:ana@example.com ');
    expect(
      emailSearchCompletionText({
        kind: 'label',
        key: 'label',
        exclude: false,
        label: { name: 'Team offsite', kind: 'tag' },
      })
    ).toBe('label:"Team offsite" ');
    expect(
      emailSearchCompletionText({
        kind: 'label',
        key: 'in',
        exclude: false,
        label: { name: 'travel', kind: 'label' },
      })
    ).toBe('in:travel ');
  });

  it('writes a name without its quote marks, and an emoji name as it is', () => {
    expect(
      emailSearchCompletionText({
        kind: 'label',
        key: 'label',
        exclude: false,
        label: { name: 'Q3 "Plan"', kind: 'tag' },
      })
    ).toBe('label:"Q3 Plan" ');
    expect(
      emailSearchCompletionText({
        kind: 'label',
        key: 'label',
        exclude: true,
        label: { name: '🔥', kind: 'tag' },
      })
    ).toBe('-label:🔥 ');
  });
});

describe('matchEmailSearchLabels', () => {
  const labels = [
    { name: 'Travel', kind: 'label' as const },
    { name: 'travel', kind: 'tag' as const },
    { name: 'Team offsite', kind: 'tag' as const },
    { name: 'Receipts/Travel', kind: 'label' as const },
    { name: 'Respond', kind: 'label' as const },
  ];

  it('lists each name once, those starting with the text first', () => {
    expect(matchEmailSearchLabels(labels, 'tr').map((l) => l.name)).toEqual([
      'Travel',
      'Receipts/Travel',
    ]);
    expect(matchEmailSearchLabels(labels, '').map((l) => l.name)).toEqual([
      'Receipts/Travel',
      'Respond',
      'Team offsite',
      'Travel',
    ]);
  });

  it('matches a name with its quote marks left out, as the search reads it', () => {
    const quoted = [
      ...labels,
      { name: 'Q3 "Plan"', kind: 'tag' as const },
      { name: '“Waiting”', kind: 'label' as const },
    ];
    expect(matchEmailSearchLabels(quoted, 'q3 p').map((l) => l.name)).toEqual([
      'Q3 "Plan"',
    ]);
    expect(matchEmailSearchLabels(quoted, 'wait').map((l) => l.name)).toEqual([
      '“Waiting”',
    ]);
  });

  it('offers a name an emoji makes, not one of ASCII punctuation alone', () => {
    const marked = [
      ...labels,
      { name: '🔥', kind: 'tag' as const },
      { name: '-', kind: 'tag' as const },
    ];
    expect(matchEmailSearchLabels(marked, '🔥').map((l) => l.name)).toEqual([
      '🔥',
    ]);
    expect(matchEmailSearchLabels(marked, '-')).toEqual([]);
  });

  it('needs two letters before matching inside a name', () => {
    expect(matchEmailSearchLabels(labels, 'r').map((l) => l.name)).toEqual([
      'Receipts/Travel',
      'Respond',
    ]);
  });
});

describe('wordFilterAtEnd', () => {
  it('offers the filter the whole plain words at the end stand for', () => {
    expect(wordFilterAtEnd('invoice attachment')).toEqual({
      filter: 'has:attachment',
      typed: 'attachment',
    });
    expect(wordFilterAtEnd('Unread')).toEqual({
      filter: 'is:unread',
      typed: 'Unread',
    });
    expect(wordFilterAtEnd('budget this week')).toEqual({
      filter: 'newer_than:7d',
      typed: 'this week',
    });
  });

  it('offers nothing for part of a word, a finished word, or a quoted or left-out one', () => {
    for (const text of [
      'attach',
      'resent',
      'budget week',
      'budget sent ',
      '"team sent',
      '-sent',
    ]) {
      expect(wordFilterAtEnd(text)).toBeUndefined();
    }
  });
});

describe('canMailAddress', () => {
  it('keeps addresses mail can reach and leaves out agent teammates', () => {
    expect(canMailAddress('ana@example.com')).toBe(true);
    expect(canMailAddress('ada-246c21@agents.macro.invalid')).toBe(false);
    expect(canMailAddress('not an address')).toBe(false);
  });
});
