import { describe, expect, it } from 'vitest';
import { entitySearchBuckets } from './entity-search';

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
