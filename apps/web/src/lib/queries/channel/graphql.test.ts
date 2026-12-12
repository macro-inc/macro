import { type CacheHost, INITIAL_CACHE_REVISION } from '@graphql-cache/index';
import { expect, it, vi } from 'vitest';
import { readCachedChannelOutsideMembers } from './graphql';

it("reads a scrolled search's channels in batches the cache accepts, ahead of the lists on screen", async () => {
  const ana = { name: 'Ana', email: 'ana@example.com', domain: 'example.com' };
  // Every other channel's record holds the server's list.
  const readRecordsByKeys = vi.fn<CacheHost['readRecordsByKeys']>(
    async ({ keys }) => ({
      revision: INITIAL_CACHE_REVISION,
      records: keys
        .filter((_key, index) => index % 2 === 0)
        .map((recordKey) => ({ recordKey, record: { outsideMembers: [ana] } })),
    })
  );
  const channelIds = Array.from({ length: 1_201 }, (_id, index) => `c${index}`);

  const members = await readCachedChannelOutsideMembers(
    { readRecordsByKeys },
    channelIds
  );

  expect(
    readRecordsByKeys.mock.calls.map(([args]) => [
      args.keys.length,
      args.priority,
    ])
  ).toEqual([
    [500, 'typed-search'],
    [500, 'typed-search'],
    [201, 'typed-search'],
  ]);
  expect(readRecordsByKeys.mock.calls[0][0].keys[0]).toBe(
    'GraphqlSoupChannel:c0'
  );
  expect(members.size).toBe(601);
  expect(members.get('c0')).toEqual([ana]);
  expect(members.has('c1')).toBe(false);
});
