import type { EntityItem } from '@core/context/quickAccess/types';
import { describe, expect, it } from 'vitest';
import { entitySearchBuckets, pendingServiceItems } from './entity-search';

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
