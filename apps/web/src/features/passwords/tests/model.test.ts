import { describe, expect, it } from 'vitest';
import { cardExpiryYears, formatCardExpiry } from '../core/kinds';
import {
  filterItems,
  groupByKind,
  type PasswordDraft,
  type PasswordItem,
  validateDraft,
} from '../core/types';

const ITEMS: PasswordItem[] = [
  {
    id: 'one',
    teamId: 'team',
    name: 'Docs',
    kind: 'login',
    url: 'https://docs.example',
    folderId: 'work',
    favorite: true,
    shared: false,
    shareCount: 0,
    sharedWithTeam: true,
    canManage: true,
    canEdit: true,
    credentialUse: null,
    cardBrand: null,
    version: 1,
    hasTotp: false,
    createdAt: '',
    updatedAt: '',
    lastUsedAt: '2026-11-01T01:00:00Z',
  },
  {
    id: 'two',
    teamId: 'team',
    name: 'Cloud',
    kind: 'api',
    url: null,
    folderId: null,
    favorite: false,
    shared: true,
    shareCount: 1,
    sharedWithTeam: true,
    canManage: true,
    canEdit: true,
    credentialUse: null,
    cardBrand: null,
    version: 1,
    hasTotp: false,
    createdAt: '',
    updatedAt: '',
    lastUsedAt: '2026-11-02T01:00:00Z',
  },
];
describe('metadata filters', () => {
  it('combines folder and case-insensitive website search', () => {
    expect(
      filterItems(ITEMS, 'folder:work', 'DOCS.EXAMPLE').map((item) => item.id)
    ).toEqual(['one']);
    expect(filterItems(ITEMS, 'shared', '').map((item) => item.id)).toEqual([
      'two',
    ]);
    expect(filterItems(ITEMS, 'favorites', '').map((item) => item.id)).toEqual([
      'one',
    ]);
  });
  it('finds a name a search misspells, after those that contain it', () => {
    expect(filterItems(ITEMS, 'all', 'cloudy').map((item) => item.id)).toEqual([
      'two',
    ]);
    expect(
      filterItems(ITEMS, 'all', 'docs acct').map((item) => item.id)
    ).toEqual(['one']);
  });
  it('sorts recent use without mutating the source', () => {
    expect(filterItems(ITEMS, 'recent', '').map((item) => item.id)).toEqual([
      'two',
      'one',
    ]);
    expect(ITEMS[0].id).toBe('one');
  });
});
describe('type filter and grouping', () => {
  const NOTE: PasswordItem = {
    ...ITEMS[0],
    id: 'three',
    name: 'Docs recovery',
    kind: 'note',
    url: null,
  };
  const ALL = [...ITEMS, NOTE];

  it('keeps only the chosen types, together with the folder and search', () => {
    expect(
      filterItems(ALL, 'all', '', [], ['login', 'note']).map((item) => item.id)
    ).toEqual(['one', 'three']);
    expect(
      filterItems(ALL, 'folder:work', 'recovery', [], ['note']).map(
        (item) => item.id
      )
    ).toEqual(['three']);
    expect(
      filterItems(ALL, 'folder:work', 'docs', [], ['api']).map(
        (item) => item.id
      )
    ).toEqual([]);
    expect(filterItems(ALL, 'all', '', [], []).map((item) => item.id)).toEqual([
      'one',
      'two',
      'three',
    ]);
  });

  it('groups by type in the New menu order and leaves out empty types', () => {
    expect(
      groupByKind(ALL).map((group) => [
        group.kind,
        group.items.map((item) => item.id),
      ])
    ).toEqual([
      ['login', ['one']],
      ['note', ['three']],
      ['api', ['two']],
    ]);
  });
});

it('blocks blank names and dangerous URL schemes before saving', () => {
  const draft: PasswordDraft = {
    name: 'Portal',
    kind: 'login',
    url: '',
    folderId: null,
    favorite: false,
    private: false,
    values: { username: '', password: '', notes: '', fields: [] },
  };
  expect(validateDraft(draft)).toBeUndefined();
  expect(validateDraft({ ...draft, name: ' ' })).toBe('name');
  expect(validateDraft({ ...draft, url: 'javascript:alert(1)' })).toBe('url');
  expect(
    validateDraft({ ...draft, url: 'https://example.com' })
  ).toBeUndefined();
});

it('writes a card expiry as cards print it', () => {
  expect(formatCardExpiry({ year: 2030, month: 12 })).toBe('12/30');
  expect(formatCardExpiry({ year: 2005, month: 3 })).toBe('03/05');
});

it('offers expiry years around now and keeps a stored year outside them', () => {
  const years = cardExpiryYears(2026);
  expect([years[0], years.at(-1)]).toEqual([2016, 2046]);
  expect(cardExpiryYears(2026, 2030)).toEqual(years);
  const withOld = cardExpiryYears(2026, 2001);
  expect([withOld[0], withOld[1], withOld.length]).toEqual([2001, 2016, 32]);
});
