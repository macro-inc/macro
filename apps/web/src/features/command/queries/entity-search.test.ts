import type { EntityItem } from '@core/context/quickAccess/types';
import { describe, expect, it } from 'vitest';
import {
  entitySearchBuckets,
  pendingServiceItems,
  type ShownMembers,
  withMatchedMembers,
} from './entity-search';

describe('entitySearchBuckets', () => {
  it('lists the buckets asked for beyond the category, once each', () => {
    expect(
      entitySearchBuckets('channels', { typed: true, alsoList: ['dm'] })
    ).toEqual(['channel', 'dm']);
    expect(
      entitySearchBuckets('dms', { typed: true, alsoList: ['dm'] })
    ).toEqual(['dm', 'person']);
  });

  it('adds people, projects and routines only to a typed search', () => {
    const typedAll = entitySearchBuckets('all', { typed: true }) ?? [];
    const emptyAll = entitySearchBuckets('all', { typed: false }) ?? [];
    for (const bucket of ['person', 'initiative', 'routine'] as const) {
      expect(typedAll, bucket).toContain(bucket);
      expect(emptyAll, bucket).not.toContain(bucket);
    }
    expect(entitySearchBuckets('dms', { typed: true })).toContain('person');
    expect(entitySearchBuckets('dms', { typed: false })).not.toContain(
      'person'
    );
  });

  it('leaves mail out when asked, and lists nothing for commands', () => {
    expect(entitySearchBuckets('all', { typed: true })).toContain('email');
    expect(
      entitySearchBuckets('all', { typed: true, excludeEmails: true })
    ).not.toContain('email');
    expect(entitySearchBuckets('commands', { typed: true })).toBeUndefined();
  });
});

describe('pendingServiceItems', () => {
  const channel = (id: string, name: string): EntityItem => ({
    id,
    kind: 'entity',
    bucket: 'channel',
    searchText: name,
    sortTimestamp: 0,
    timestamps: {},
    data: {
      id,
      type: 'channel',
      name,
      ownerId: 'owner',
      channelType: 'private',
    },
  });

  it('keeps an earlier answer only where each typed word runs unbroken', () => {
    const scattered = channel('1', 'Macro campus events');
    const whole = channel('2', 'Acme launch');
    const answered = [scattered, whole];

    expect(pendingServiceItems(answered, 'ac', 'ac')).toEqual(answered);
    expect(pendingServiceItems(answered, 'acme', 'ac')).toEqual([whole]);
  });
});

describe('withMatchedMembers', () => {
  const viewer = 'macro|viewer@example.com';
  const support: EntityItem = {
    id: 'support',
    kind: 'entity',
    bucket: 'channel',
    searchText: 'Support x north',
    sortTimestamp: 0,
    timestamps: {},
    data: {
      id: 'support',
      type: 'channel',
      name: 'Support x north',
      ownerId: viewer,
      channelType: 'private',
      participantIds: [viewer, 'macro|ana@copper.example'],
      outsideMembers: [
        {
          name: 'Ana Customer',
          email: 'ana@copper.example',
          domain: 'copper.example',
        },
      ],
    },
  };
  const dm: EntityItem = {
    ...support,
    id: 'dm',
    bucket: 'dm',
    data: {
      ...support.data,
      id: 'dm',
      name: 'Ana Customer',
      channelType: 'direct_message',
    } as EntityItem['data'],
  };

  it('names the member a word found a channel through, and keeps the row while it stays', () => {
    const shown: ShownMembers = new WeakMap();
    const first = withMatchedMembers([support, dm], 'ana', viewer, shown);
    const again = withMatchedMembers([support, dm], 'anac', viewer, shown);

    expect(first.map((item) => item.matchedMember)).toEqual([
      'Ana Customer',
      undefined,
    ]);
    expect(again[0]).toBe(first[0]);
    expect(
      withMatchedMembers([support], 'copper', viewer, shown)[0].matchedMember
    ).toBe('ana@copper.example');
  });

  it('leaves the rows alone when the name holds every word', () => {
    const fresh = (): ShownMembers => new WeakMap();
    const items = [support, dm];
    expect(withMatchedMembers(items, 'support', viewer, fresh())).toBe(items);
    expect(withMatchedMembers(items, '', viewer, fresh())).toBe(items);
  });
});
