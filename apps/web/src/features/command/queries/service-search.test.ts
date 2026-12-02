import type { EntityData } from '@entity';
import { describe, expect, it, vi } from 'vitest';
import { serviceResultBucket, serviceResultItem } from './service-search';

vi.mock('@queries/soup/search', () => ({ useSearchSoupQuery: vi.fn() }));

const base = { ownerId: 'owner', name: 'Launch plan' };

describe('serviceResultItem', () => {
  it('lists each result under the bucket Quick Access lists it in', () => {
    const cases: [EntityData, string | undefined][] = [
      [
        { ...base, id: 'c1', type: 'channel', channelType: 'public' },
        'channel',
      ],
      [
        { ...base, id: 'c2', type: 'channel', channelType: 'direct_message' },
        'dm',
      ],
      [
        {
          ...base,
          id: 't1',
          type: 'document',
          fileType: 'md',
          subType: { type: 'task' },
        },
        'task',
      ],
      [{ ...base, id: 'n1', type: 'document', fileType: 'md' }, 'note'],
      [{ ...base, id: 'd1', type: 'document', fileType: 'pdf' }, 'document'],
      [{ ...base, id: 'h1', type: 'chat' }, 'chat'],
    ] as [EntityData, string | undefined][];
    for (const [entity, bucket] of cases) {
      expect(serviceResultBucket(entity), entity.id).toBe(bucket);
    }
  });

  it('sorts a result by when it was viewed, else updated, and searches its name', () => {
    const item = serviceResultItem({
      ...base,
      id: 'c1',
      type: 'channel',
      channelType: 'public',
      updatedAt: '2026-12-01T10:00:00Z',
    } as EntityData);
    expect(item).toMatchObject({
      kind: 'entity',
      id: 'c1',
      bucket: 'channel',
      searchText: 'Launch plan',
      sortTimestamp: Date.parse('2026-12-01T10:00:00Z'),
    });
  });

  it('leaves out a kind Cmd+K does not list', () => {
    expect(
      serviceResultItem({
        ...base,
        id: 'm1',
        type: 'channel_message',
      } as EntityData)
    ).toBeUndefined();
  });
});
