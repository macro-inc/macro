import { rankCommandSearchItems } from '@app/features/command/rank-command-search-items';
import {
  filterQuickAccessItems,
  searchQuickAccessItems,
} from '@core/context/quickAccess/entity-search';
import type { EntityItem } from '@core/context/quickAccess/types';
import type { EmailEntity } from '@entity';
import type { CacheHost, SearchDocumentWire } from '@graphql-cache/index';
import { INITIAL_CACHE_REVISION } from '@graphql-cache/index';
import { describe, expect, it, vi } from 'vitest';
import { type EmailViewer, materializeCachedEmailItems } from './quick-access';

const hit: SearchDocumentWire = {
  profile: 'quick-access-v1',
  recordKey: 'GraphqlSoupEmailThread:thread',
  bucket: 'email',
  searchText:
    'weekly update | alex | alex@example.com | teo earlier | teo@sender.test',
  timestampMs: 100,
  sourceHash: 'hash',
};
const thread = {
  __typename: 'GraphqlSoupEmailThread',
  id: 'thread',
  name: 'Weekly update',
  ownerId: 'owner',
  createdAt: '2026-01-01T00:00:00Z',
  updatedAt: '2026-01-02T00:00:00Z',
  viewedAt: null,
  senderName: 'Alex',
  senderEmail: 'alex@example.com',
  senders: [{ name: 'Teo Earlier', email: 'teo@sender.test' }],
  isRead: true,
  isDraft: false,
  isImportant: false,
  inboxVisible: true,
  linkId: 'inbox',
};
// The cache's Mail Shared page over the asked-for threads.
const sharedPage = (keys: string[]) => ({
  kind: 'mail-page' as const,
  revision: INITIAL_CACHE_REVISION,
  keys,
  sortTimestamps: keys.map(() => '2026-01-02T00:00:00Z'),
  nextCursor: null,
  optimistic: false,
});
// The links read has answered with these inboxes.
const inboxes = (...linkIds: string[]): EmailViewer => ({
  userId: 'viewer',
  linkIds,
});
// A cache that holds no record of the viewer's inboxes.
const noCachedInboxes = () =>
  vi.fn<CacheHost['readQuery']>().mockResolvedValue({ kind: 'miss' });
const withoutShares = (read: CacheHost['readRecordsByKeys']) => ({
  readRecordsByKeys: read,
  readQuery: noCachedInboxes(),
  entityFilter: vi
    .fn<CacheHost['entityFilter']>()
    .mockResolvedValue(sharedPage([])),
});

/** Every thread the materializer lists once its share read has answered. */
async function listed(
  ...args: Parameters<typeof materializeCachedEmailItems>
): Promise<EntityItem<EmailEntity>[]> {
  const { items, withShared } = await materializeCachedEmailItems(...args);
  return withShared ? await withShared : items;
}

describe('cached email Quick Access', () => {
  it('materializes one thread and retains sender-only matches during frontend ranking and pending search', async () => {
    const read = vi.fn<CacheHost['readRecordsByKeys']>().mockResolvedValue({
      revision: INITIAL_CACHE_REVISION,
      records: [{ recordKey: hit.recordKey, record: thread }],
    });
    const items = await listed(
      withoutShares(read),
      [hit, hit],
      inboxes('inbox')
    );
    expect(items).toHaveLength(1);
    expect(items[0].data.name).toBe('Weekly update');
    for (const query of ['t', 'te', 'teo', 'teo@sender.test', 'weekly']) {
      expect(filterQuickAccessItems(items, query)).toEqual(items);
      expect(searchQuickAccessItems(items, query)).toEqual(items);
      expect(
        rankCommandSearchItems(items, query, {
          preserveAdditionalEntityMatches: true,
        })
      ).toEqual(items);
    }
    expect(filterQuickAccessItems(items, 'quartz')).toEqual([]);
    expect(items[0].data).not.toHaveProperty('snippet');
  });
  it('reads fresh records and respects missing/inaccessible cached records', async () => {
    const read = vi
      .fn<CacheHost['readRecordsByKeys']>()
      .mockResolvedValueOnce({
        revision: INITIAL_CACHE_REVISION,
        records: [
          { recordKey: hit.recordKey, record: { ...thread, name: null } },
        ],
      })
      .mockResolvedValueOnce({
        revision: INITIAL_CACHE_REVISION,
        records: [
          { recordKey: hit.recordKey, record: { ...thread, name: 'Renamed' } },
        ],
      })
      .mockResolvedValueOnce({ revision: INITIAL_CACHE_REVISION, records: [] });
    expect(
      (await listed(withoutShares(read), [hit], inboxes('inbox')))[0].data.name
    ).toBe('');
    expect(
      (await listed(withoutShares(read), [hit], inboxes('inbox')))[0].data.name
    ).toBe('Renamed');
    expect(await listed(withoutShares(read), [hit], inboxes('inbox'))).toEqual(
      []
    );
  });
  it("lists a CRM page's cached teammate thread only when it is in one of the viewer's inboxes", async () => {
    const teammateHit: SearchDocumentWire = {
      profile: 'quick-access-v1',
      recordKey: 'GraphqlSoupEmailThread:teammate-thread',
      bucket: 'email',
      searchText: 'renewal quote | buyer | buyer@acme.example',
      timestampMs: 200,
      sourceHash: 'teammate-hash',
    };
    const read = vi.fn<CacheHost['readRecordsByKeys']>().mockResolvedValue({
      revision: INITIAL_CACHE_REVISION,
      records: [
        { recordKey: hit.recordKey, record: thread },
        {
          recordKey: 'GraphqlSoupEmailThread:teammate-thread',
          record: {
            __typename: 'GraphqlSoupEmailThread',
            id: 'teammate-thread',
            name: 'Renewal quote',
            ownerId: 'teammate',
            createdAt: '2026-01-01T00:00:00Z',
            updatedAt: '2026-01-03T00:00:00Z',
            viewedAt: null,
            senderName: 'Buyer',
            senderEmail: 'buyer@acme.example',
            senders: [{ name: 'Buyer', email: 'buyer@acme.example' }],
            isRead: true,
            isDraft: false,
            isImportant: false,
            inboxVisible: true,
            linkId: 'teammate-inbox',
          },
        },
      ],
    });
    const own = await listed(
      withoutShares(read),
      [hit, teammateHit],
      inboxes('inbox')
    );
    expect(own.map((item) => item.id)).toEqual(['thread']);
    const both = await listed(
      withoutShares(read),
      [hit, teammateHit],
      inboxes('inbox', 'teammate-inbox')
    );
    expect(both.map((item) => item.id)).toEqual(['thread', 'teammate-thread']);
    read.mockClear();
    // The viewer has no inbox: no cached thread is theirs.
    expect(
      await listed(withoutShares(read), [hit, teammateHit], inboxes())
    ).toEqual([]);
    expect(read).not.toHaveBeenCalled();
  });
});

describe('cached email before the links read answers', () => {
  const teammateHit: SearchDocumentWire = {
    ...hit,
    recordKey: 'GraphqlSoupEmailThread:teammate-thread',
    searchText: 'renewal quote | buyer | buyer@acme.example',
    sourceHash: 'teammate-hash',
  };
  const records = () =>
    vi.fn<CacheHost['readRecordsByKeys']>().mockResolvedValue({
      revision: INITIAL_CACHE_REVISION,
      records: [
        { recordKey: hit.recordKey, record: thread },
        {
          recordKey: teammateHit.recordKey,
          record: {
            ...thread,
            id: 'teammate-thread',
            ownerId: 'teammate',
            linkId: 'teammate-inbox',
          },
        },
      ],
    });
  // What the cache holds for the Mail accounts read's `user`.
  const cachedUser = (id: string, inboxIds: string[]) =>
    vi.fn<CacheHost['readQuery']>().mockResolvedValue({
      kind: 'hit',
      data: {
        user: { id, emailLinks: inboxIds.map((link) => ({ id: link })) },
      },
    });
  const pending: EmailViewer = { userId: 'viewer', linkIds: undefined };

  it("lists the viewer's threads from the inboxes the cache holds for them, and no teammate's", async () => {
    const readQuery = cachedUser('viewer', ['inbox']);
    const shares = vi
      .fn<CacheHost['entityFilter']>()
      .mockResolvedValue(sharedPage([]));
    const { items, withShared } = await materializeCachedEmailItems(
      { readRecordsByKeys: records(), entityFilter: shares, readQuery },
      [hit, teammateHit],
      pending
    );
    expect(items.map((item) => item.id)).toEqual(['thread']);
    expect((await withShared)?.map((item) => item.id)).toEqual(['thread']);
    expect(readQuery).toHaveBeenCalledOnce();
    expect(readQuery.mock.calls[0][0].query).toContain('emailLinks');
  });

  it("lists nothing from another account's inboxes, a cache without them, or a failed read", async () => {
    for (const readQuery of [
      cachedUser('previous-viewer', ['inbox', 'teammate-inbox']),
      noCachedInboxes(),
      vi
        .fn<CacheHost['readQuery']>()
        .mockResolvedValue({ kind: 'hit', data: { user: null } }),
      vi.fn<CacheHost['readQuery']>().mockRejectedValue(new Error('gone')),
    ]) {
      const shares = vi
        .fn<CacheHost['entityFilter']>()
        .mockResolvedValue(sharedPage([]));
      expect(
        await listed(
          { readRecordsByKeys: records(), entityFilter: shares, readQuery },
          [hit, teammateHit],
          pending
        )
      ).toEqual([]);
      expect(readQuery).toHaveBeenCalledOnce();
      expect(shares).not.toHaveBeenCalled();
    }
  });

  it('reads nothing without a signed-in account, and trusts an answered links read alone', async () => {
    const read = records();
    const readQuery = cachedUser('viewer', ['inbox', 'teammate-inbox']);
    const host = { ...withoutShares(read), readQuery };
    expect(
      await listed(host, [hit, teammateHit], {
        userId: undefined,
        linkIds: undefined,
      })
    ).toEqual([]);
    expect(read).not.toHaveBeenCalled();
    const own = await listed(host, [hit, teammateHit], inboxes('inbox'));
    expect(own.map((item) => item.id)).toEqual(['thread']);
    expect(readQuery).not.toHaveBeenCalled();
  });
});

describe('cached threads shared with the viewer', () => {
  const sharedHit: SearchDocumentWire = {
    profile: 'quick-access-v1',
    recordKey: 'GraphqlSoupEmailThread:shared-thread',
    bucket: 'email',
    searchText: 'weekly forecast | owner | owner@example.com',
    timestampMs: 300,
    sourceHash: 'shared-hash',
  };
  // Shared with the viewer: it lives in its owner's inbox, not the viewer's.
  const sharedThread = {
    ...thread,
    id: 'shared-thread',
    name: 'Weekly forecast',
    ownerId: 'owner',
    senderName: 'Owner',
    senderEmail: 'owner@example.com',
    linkId: 'owner-inbox',
  };
  const records = {
    revision: INITIAL_CACHE_REVISION,
    records: [
      { recordKey: hit.recordKey, record: thread },
      { recordKey: sharedHit.recordKey, record: sharedThread },
    ],
  };

  it("lists a thread shared from another member's inbox, checking only that thread's share", async () => {
    const read = vi
      .fn<CacheHost['readRecordsByKeys']>()
      .mockResolvedValue(records);
    const shares = vi
      .fn<CacheHost['entityFilter']>()
      .mockResolvedValue(sharedPage([sharedHit.recordKey]));
    const items = await listed(
      {
        readRecordsByKeys: read,
        entityFilter: shares,
        readQuery: noCachedInboxes(),
      },
      [hit, sharedHit],
      inboxes('inbox')
    );
    expect(items.map((item) => item.id)).toEqual(['thread', 'shared-thread']);
    expect(items[1].data).toMatchObject({
      name: 'Weekly forecast',
      ownerId: 'owner',
      linkId: 'owner-inbox',
    });
    // The Mail Shared view's own rule, narrowed to the one thread outside
    // the viewer's inboxes (beside the nil id, which keeps the cache on its
    // index lookup).
    expect(shares).toHaveBeenCalledTimes(1);
    expect(shares.mock.calls[0][0]).toMatchObject({
      limit: 1,
      mail: { view: 'ALL' },
      filters: {
        emailFilter: {
          tree: {
            and: {
              left: { literal: { shared: 'ONLY' } },
              right: {
                or: {
                  left: { literal: { threadId: 'shared-thread' } },
                  right: {
                    literal: {
                      threadId: '00000000-0000-0000-0000-000000000000',
                    },
                  },
                },
              },
            },
          },
        },
      },
    });
  });

  it("lists the viewer's own threads before the share read answers, and the shared ones after", async () => {
    const read = vi
      .fn<CacheHost['readRecordsByKeys']>()
      .mockResolvedValue(records);
    const answer =
      Promise.withResolvers<Awaited<ReturnType<CacheHost['entityFilter']>>>();
    const shares = vi
      .fn<CacheHost['entityFilter']>()
      .mockReturnValue(answer.promise);
    const signal = new AbortController().signal;
    const { items, withShared, pendingIds } = await materializeCachedEmailItems(
      {
        readRecordsByKeys: read,
        entityFilter: shares,
        readQuery: noCachedInboxes(),
      },
      [sharedHit, hit],
      inboxes('inbox'),
      { priority: 'typed-search', signal }
    );
    expect(items.map((item) => item.id)).toEqual(['thread']);
    // Only the share read can list it; until then it may stay on screen.
    expect(pendingIds).toEqual(['shared-thread']);
    expect(shares).toHaveBeenCalledWith(expect.anything(), {
      priority: 'typed-search',
      signal,
    });

    answer.resolve(sharedPage([sharedHit.recordKey]));
    expect((await withShared)?.map((item) => item.id)).toEqual([
      'shared-thread',
      'thread',
    ]);
  });

  it('sends no share read for a superseded evaluation, and lists nothing from an answer that comes after it', async () => {
    const read = vi
      .fn<CacheHost['readRecordsByKeys']>()
      .mockResolvedValue(records);
    const shares = vi
      .fn<CacheHost['entityFilter']>()
      .mockResolvedValue(sharedPage([sharedHit.recordKey]));
    const host = {
      readRecordsByKeys: read,
      entityFilter: shares,
      readQuery: noCachedInboxes(),
    };

    const superseded = await materializeCachedEmailItems(
      host,
      [hit, sharedHit],
      inboxes('inbox'),
      { signal: AbortSignal.abort() }
    );
    expect(superseded.items.map((item) => item.id)).toEqual(['thread']);
    expect(superseded.withShared).toBeUndefined();
    expect(shares).not.toHaveBeenCalled();

    const later = new AbortController();
    shares.mockImplementationOnce(async () => {
      later.abort();
      return sharedPage([sharedHit.recordKey]);
    });
    const { withShared } = await materializeCachedEmailItems(
      host,
      [hit, sharedHit],
      inboxes('inbox'),
      { signal: later.signal }
    );
    expect((await withShared)?.map((item) => item.id)).toEqual(['thread']);
  });

  it("keeps a teammate's CRM thread out when the cache holds no share of it", async () => {
    const read = vi
      .fn<CacheHost['readRecordsByKeys']>()
      .mockResolvedValue(records);
    const shares = vi
      .fn<CacheHost['entityFilter']>()
      .mockResolvedValue(sharedPage([]));
    const items = await listed(
      {
        readRecordsByKeys: read,
        entityFilter: shares,
        readQuery: noCachedInboxes(),
      },
      [hit, sharedHit],
      inboxes('inbox')
    );
    expect(items.map((item) => item.id)).toEqual(['thread']);
  });

  // Only the web half of a revoked share: each evaluation asks the cache
  // again and lists what it answers then, so a swapped answer drops the
  // thread. When the cache stops admitting it (its record rewritten without
  // the share, or invalidated by the Shared backfill) is the Rust test
  // `shared_threads` in soup_filter_cache_adapter's mail tests.
  it('asks the cache for shares on every evaluation and lists only what it admits then', async () => {
    const read = vi
      .fn<CacheHost['readRecordsByKeys']>()
      .mockResolvedValue(records);
    const shares = vi
      .fn<CacheHost['entityFilter']>()
      .mockResolvedValueOnce(sharedPage([sharedHit.recordKey]))
      .mockResolvedValueOnce(sharedPage([]));
    const host = {
      readRecordsByKeys: read,
      entityFilter: shares,
      readQuery: noCachedInboxes(),
    };
    const before = await listed(host, [hit, sharedHit], inboxes('inbox'));
    expect(before.map((item) => item.id)).toEqual(['thread', 'shared-thread']);
    const after = await listed(host, [hit, sharedHit], inboxes('inbox'));
    expect(after.map((item) => item.id)).toEqual(['thread']);
  });

  it('keeps threads outside the viewer inboxes out when the share read fails or cannot answer', async () => {
    const read = vi
      .fn<CacheHost['readRecordsByKeys']>()
      .mockResolvedValue(records);
    const shares = vi
      .fn<CacheHost['entityFilter']>()
      .mockRejectedValueOnce(new Error('engine closed'))
      .mockResolvedValueOnce({
        kind: 'incomplete',
        revision: INITIAL_CACHE_REVISION,
      })
      .mockResolvedValueOnce({ kind: 'unsupported' });
    const host = {
      readRecordsByKeys: read,
      entityFilter: shares,
      readQuery: noCachedInboxes(),
    };
    for (let evaluation = 0; evaluation < 3; evaluation += 1) {
      const items = await listed(host, [hit, sharedHit], inboxes('inbox'));
      expect(items.map((item) => item.id)).toEqual(['thread']);
    }
    expect(shares).toHaveBeenCalledTimes(3);
  });

  it("reads shares once per evaluation however many hits, and never for the viewer's own threads", async () => {
    const teammateHits: SearchDocumentWire[] = Array.from(
      { length: 600 },
      (_, index) => ({
        ...sharedHit,
        recordKey: `GraphqlSoupEmailThread:teammate-${index}`,
        sourceHash: `teammate-${index}`,
      })
    );
    const read = vi.fn<CacheHost['readRecordsByKeys']>().mockResolvedValue({
      revision: INITIAL_CACHE_REVISION,
      records: [
        { recordKey: hit.recordKey, record: thread },
        ...teammateHits.map((teammateHit, index) => ({
          recordKey: teammateHit.recordKey,
          record: {
            ...sharedThread,
            id: `teammate-${index}`,
            linkId: 'teammate-inbox',
          },
        })),
      ],
    });
    const shares = vi
      .fn<CacheHost['entityFilter']>()
      .mockResolvedValue(
        sharedPage([
          'GraphqlSoupEmailThread:teammate-3',
          'GraphqlSoupEmailThread:teammate-7',
        ])
      );
    const host = {
      readRecordsByKeys: read,
      entityFilter: shares,
      readQuery: noCachedInboxes(),
    };

    const many = await listed(host, [hit, ...teammateHits], inboxes('inbox'));
    expect(many.map((item) => item.id)).toEqual([
      'thread',
      'teammate-3',
      'teammate-7',
    ]);
    expect(shares).toHaveBeenCalledTimes(1);
    // One page of the cache's Mail index holds at most 499 rows; the first
    // 499 hits are checked and the rest stay out.
    expect(shares.mock.calls[0][0].limit).toBe(499);
    expect(
      JSON.stringify(shares.mock.calls[0][0].filters.emailFilter).match(
        /"threadId"/g
      )
    ).toHaveLength(499);

    shares.mockClear();
    await listed(host, [hit, teammateHits[0]], inboxes('inbox'));
    expect(shares).toHaveBeenCalledTimes(1);

    shares.mockClear();
    const own = await listed(host, [hit], inboxes('inbox'));
    expect(own.map((item) => item.id)).toEqual(['thread']);
    expect(shares).not.toHaveBeenCalled();
  });

  it('checks the best-ranked hits when more lie outside the viewer inboxes than one page holds', async () => {
    const teammateHits: SearchDocumentWire[] = Array.from(
      { length: 600 },
      (_, index) => ({
        ...sharedHit,
        recordKey: `GraphqlSoupEmailThread:teammate-${index}`,
        sourceHash: `teammate-${index}`,
      })
    );
    // The record read answers in its own order, not the search's.
    const read = vi.fn<CacheHost['readRecordsByKeys']>().mockResolvedValue({
      revision: INITIAL_CACHE_REVISION,
      records: teammateHits
        .map((teammateHit, index) => ({
          recordKey: teammateHit.recordKey,
          record: {
            ...sharedThread,
            id: `teammate-${index}`,
            linkId: 'teammate-inbox',
          },
        }))
        .reverse(),
    });
    const shares = vi
      .fn<CacheHost['entityFilter']>()
      .mockResolvedValue(
        sharedPage([
          'GraphqlSoupEmailThread:teammate-498',
          'GraphqlSoupEmailThread:teammate-0',
        ])
      );

    const items = await listed(
      {
        readRecordsByKeys: read,
        entityFilter: shares,
        readQuery: noCachedInboxes(),
      },
      teammateHits,
      inboxes('inbox')
    );

    const checked = JSON.stringify(
      shares.mock.calls[0][0].filters.emailFilter
    ).match(/teammate-\d+/g);
    expect(checked).toEqual(
      Array.from({ length: 499 }, (_, index) => `teammate-${index}`)
    );
    expect(items.map((item) => item.id)).toEqual([
      'teammate-0',
      'teammate-498',
    ]);
  });
});
