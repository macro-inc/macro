import { describe, expect, it } from 'vitest';
import {
  filterQuickAccessItems,
  searchQuickAccessItems,
} from './entity-search';
import type { EntityItem, UserItem } from './types';

function items(...names: string[]): UserItem[] {
  return names.map((name, index) => ({
    id: String(index),
    kind: 'user',
    bucket: 'person',
    searchText: name,
    sortTimestamp: 0,
    timestamps: {},
    data: { id: String(index), name, email: `${index}@macro.com` },
  }));
}

function withMembers(item: EntityItem, participantIds: string[]): EntityItem {
  if (item.data.type !== 'channel') return item;
  return { ...item, data: { ...item.data, participantIds } };
}

describe('pending Quick Access matches', () => {
  it('keeps cache order and row identity even when the legacy ranker would reorder them', () => {
    const ranked = items(
      'Seamus snip',
      'seamus todo',
      'seamus@macro.com taskium'
    );
    for (const query of ['seam', 'seamu', 'seamus', 'seamu']) {
      const matches = filterQuickAccessItems(ranked, query);
      expect(matches).toEqual(ranked);
      expect(matches[0]).toBe(ranked[0]);
    }
  });

  // [name, query, matches as an ordered subsequence, matches as an unbroken run]
  it.each([
    ['Seamus snip', ' SNIP\tSEAMU ', true, true],
    ['Seamus snip', 'seamux', false, false],
    ['Seamus snip', 'suames', false, false],
    ['Some early afternoon music', 'seamu', true, false],
    ['a😀b🎵c', '😀b', true, true],
    ['a😀b🎵c', '😀🎵', true, false],
    ['a😀b🎵c', '🎵😀', false, false],
    ['Alpha', 'lph', true, true],
    ['Alpha', 'aa', true, false],
    ['Alpha', 'aaa', false, false],
    ['User Zero', 'userzero', true, true],
    ['User Zero', 'serzero', true, false],
    ['Macro Support x campus events', 'acme', true, false],
    ['The contract amendment', 'team', true, false],
    ['Macro Support x cold paper', 'copper', true, false],
    ['Avery Morgan, Blair Chen', 'Blair, aver', true, true],
    ['Avery Morgan, Blair Chen', 'Blair,Avery', true, true],
    ['Avery Morgan, Blair Chen', 'Blair, casey', false, false],
    ['Avery Morgan, Blair Chen', ' , ', false, false],
  ])(
    'matches cache semantics for %s and %s in both modes',
    (name, query, asSubsequence, asRun) => {
      const ranked = items(name);
      expect(filterQuickAccessItems(ranked, query)).toEqual(
        asSubsequence ? ranked : []
      );
      expect(
        filterQuickAccessItems(ranked, query, undefined, {
          unbrokenTermsOnly: true,
        })
      ).toEqual(asRun ? ranked : []);
    }
  );

  it('preserves the full list when the query is cleared', () => {
    const ranked = items('Seamus snip', 'other');
    expect(filterQuickAccessItems(ranked, ' \t ')).toBe(ranked);
  });
});

describe('local Quick Access search', () => {
  function channel(id: string, bucket: 'channel' | 'dm', name: string) {
    const item: EntityItem = {
      id,
      kind: 'entity',
      bucket,
      searchText: name,
      sortTimestamp: 0,
      timestamps: {},
      data: {
        id,
        type: 'channel',
        name,
        ownerId: 'owner',
        channelType: bucket === 'dm' ? 'direct_message' : 'private',
      },
    };
    return item;
  }

  it('finds a channel only where each word runs unbroken in its name, when asked', () => {
    const items = [
      channel('campus', 'channel', 'Macro Support x campus events'),
      channel('acme', 'channel', 'Acme renewal'),
      channel('amendment', 'channel', 'The contract amendment'),
      channel('team', 'channel', 'Support team'),
      channel('paper', 'channel', 'Macro Support x cold paper'),
      channel('copper', 'channel', 'Macro Support x north-copper'),
      channel('zero', 'dm', 'User Zero'),
    ];
    const found = (query: string) =>
      searchQuickAccessItems(items, query, undefined, {
        unbrokenTermsOnly: true,
      }).map((item) => item.id);

    expect(found('acme')).toEqual(['acme']);
    expect(found('team')).toEqual(['team']);
    expect(found('copper')).toEqual(['copper']);
    expect(found('userzero')).toEqual(['zero']);
    const loosely = searchQuickAccessItems(items, 'acme').map(
      (item) => item.id
    );
    expect(loosely).toContain('campus');
    expect(loosely).toContain('acme');
  });

  it('finds a channel through an outside member after every name match, and keeps it while the next search loads', () => {
    const support = channel('support', 'channel', 'Support x north');
    if (support.data.type !== 'channel') throw new Error('a channel row');
    const withCustomer: EntityItem = {
      ...support,
      data: {
        ...support.data,
        outsideMembers: [
          {
            name: 'Ana Customer',
            email: 'ana@copper.example',
            domain: 'copper.example',
          },
        ],
      },
    };
    const named = channel('named', 'channel', 'Copper launch');
    const items = [withCustomer, named];
    const strict = { unbrokenTermsOnly: true };

    expect(
      searchQuickAccessItems(items, 'copper', undefined, strict).map(
        (item) => item.id
      )
    ).toEqual(['named', 'support']);
    expect(
      filterQuickAccessItems(items, 'customer', undefined, strict).map(
        (item) => item.id
      )
    ).toEqual(['support']);
    expect(
      filterQuickAccessItems(items, 'acr', undefined, strict).map(
        (item) => item.id
      )
    ).toEqual([]);
    expect(filterQuickAccessItems([support], 'customer')).toEqual([]);
  });

  it('finds channels and DMs by names typed in any order', () => {
    const items = [
      channel('group', 'channel', 'Avery Morgan, Blair Chen'),
      channel('dm', 'dm', 'Blair Chen'),
    ];
    const found = (query: string) =>
      searchQuickAccessItems(items, query).map((item) => item.id);

    expect(found('Blair, Avery')).toEqual(['group']);
    expect(found('chen blair')).toEqual(['group', 'dm']);
  });

  it("finds channels by another member's address, and never by the viewer's", () => {
    const viewer = 'macro|viewer@example.com';
    const members = (other: string) => [viewer, `macro|${other}`];
    const launch = withMembers(
      channel('launch', 'channel', 'Launch'),
      members('ana@example.com')
    );
    const roadmap = withMembers(
      channel('roadmap', 'channel', 'Roadmap'),
      members('bo@example.org')
    );
    const items = [launch, roadmap];
    const found = (query: string) =>
      searchQuickAccessItems(items, query, viewer).map((item) => item.id);
    const kept = (query: string) =>
      filterQuickAccessItems(items, query, viewer).map((item) => item.id);

    expect(found('ana@example.com')).toEqual(['launch']);
    expect(found('ANA@')).toEqual(['launch']);
    expect(found('@example.org')).toEqual(['roadmap']);
    expect(found('viewer@')).toEqual([]);
    expect(kept('na@exa')).toEqual(['launch']);
    expect(kept('viewer@example.com')).toEqual([]);
  });
});
