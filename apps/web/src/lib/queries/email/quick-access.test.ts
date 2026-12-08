import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { rankCommandSearchItems } from '@app/features/command/rank-command-search-items';
import {
  filterQuickAccessItems,
  searchQuickAccessItems,
} from '@core/context/quickAccess/entity-search';
import type { EntityItem } from '@core/context/quickAccess/types';
import type { EmailEntity } from '@entity';
import type { CacheHost, SearchDocumentWire } from '@graphql-cache/index';
import { INITIAL_CACHE_REVISION } from '@graphql-cache/index';
import { MailAccountsDocument } from '@service-storage/graphql/generated/graphql';
import { stringifyDocument } from '@urql/core';
import { describe, expect, it, vi } from 'vitest';
import {
  createViewerInboxes,
  type EmailViewer,
  materializeCachedEmailItems,
  type ViewerInboxes,
} from './quick-access';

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
const inboxes = (...linkIds: string[]): ViewerInboxes => linkIds;
const withoutShares = (read: CacheHost['readRecordsByKeys']) => ({
  readRecordsByKeys: read,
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
  // What the cache holds on `GraphqlUser:viewer`, as Mail accounts wrote it.
  const userRecord = (id: string, inboxIds: string[]) => ({
    revision: INITIAL_CACHE_REVISION,
    records: [
      {
        recordKey: 'GraphqlUser:viewer',
        record: { id, emailLinks: inboxIds.map((link) => ({ id: link })) },
      },
    ],
  });
  const cachedUser = (id: string, inboxIds: string[]) =>
    vi
      .fn<CacheHost['readRecordsByKeys']>()
      .mockResolvedValue(userRecord(id, inboxIds));
  const signedIn: EmailViewer = { userId: 'viewer', linkIds: undefined };

  it("lists the viewer's threads once the cache's record of their inboxes answers, and no teammate's", async () => {
    const user = cachedUser('viewer', ['inbox']);
    const shares = vi
      .fn<CacheHost['entityFilter']>()
      .mockResolvedValue(sharedPage([]));
    const viewerInboxes = createViewerInboxes({ readRecordsByKeys: user });
    const { items, withShared, pendingIds } = await materializeCachedEmailItems(
      { readRecordsByKeys: records(), entityFilter: shares },
      [hit, teammateHit],
      viewerInboxes(signedIn, 0, { priority: 'typed-search' })
    );
    // Nothing lists before that read answers, and either thread may then.
    expect(items).toEqual([]);
    expect(pendingIds).toEqual(['thread', 'teammate-thread']);
    expect((await withShared)?.map((item) => item.id)).toEqual(['thread']);
    // The record the Mail views' owned scope reads, at the typed search's
    // rank.
    expect(user).toHaveBeenCalledExactlyOnceWith({
      document: expect.stringContaining('emailLinks'),
      fragmentName: 'QuickAccessViewerInboxesFields',
      keys: ['GraphqlUser:viewer'],
      priority: 'typed-search',
    });
    expect(shares).toHaveBeenCalledOnce();
  });

  it('reads the record once per user and cache revision, keeps its answer, and reads again after a failure', async () => {
    const user = vi
      .fn<CacheHost['readRecordsByKeys']>()
      .mockRejectedValueOnce(new Error('gone'))
      .mockResolvedValue(userRecord('viewer', ['inbox']));
    const viewerInboxes = createViewerInboxes({ readRecordsByKeys: user });

    const failing = viewerInboxes(signedIn, 0);
    expect(viewerInboxes(signedIn, 0)).toBe(failing);
    expect(await failing).toEqual([]);
    expect(user).toHaveBeenCalledOnce();

    const retried = viewerInboxes(signedIn, 0);
    expect(user).toHaveBeenCalledTimes(2);
    expect(await retried).toEqual(['inbox']);
    // Answered, the same revision lists at once.
    expect(viewerInboxes(signedIn, 0)).toEqual(['inbox']);
    expect(user).toHaveBeenCalledTimes(2);

    // A cache change, or another account, reads it again.
    expect(await viewerInboxes(signedIn, 1)).toEqual(['inbox']);
    expect(user).toHaveBeenCalledTimes(3);
    expect(
      await viewerInboxes({ userId: 'other', linkIds: undefined }, 1)
    ).toEqual([]);
    expect(user).toHaveBeenCalledTimes(4);
    expect(user.mock.calls[3][0].keys).toEqual(['GraphqlUser:other']);
  });

  it("ranks the read with a typed search only, and doesn't let one rank answer for the other", async () => {
    const user = cachedUser('viewer', ['inbox']);
    const viewerInboxes = createViewerInboxes({ readRecordsByKeys: user });
    const typed = { priority: 'typed-search' } as const;

    // A browse with no query reads at the default rank, behind queued writes.
    expect(await viewerInboxes(signedIn, 0)).toEqual(['inbox']);
    expect(user).toHaveBeenCalledOnce();
    expect(user.mock.calls[0][0]).not.toHaveProperty('priority');

    // A typed search in the same revision reads at its own rank, and the next
    // query typed in it shares that read.
    const first = viewerInboxes(signedIn, 0, typed);
    expect(viewerInboxes(signedIn, 0, typed)).toBe(first);
    expect(await first).toEqual(['inbox']);
    expect(user).toHaveBeenCalledTimes(2);
    expect(user.mock.calls[1][0].priority).toBe('typed-search');
  });

  it('reads the record again after it finds no inboxes, since MailAccounts may write it within the revision', async () => {
    const user = vi
      .fn<CacheHost['readRecordsByKeys']>()
      .mockResolvedValueOnce({ revision: INITIAL_CACHE_REVISION, records: [] })
      .mockResolvedValueOnce(userRecord('previous-viewer', ['inbox']))
      .mockResolvedValueOnce(userRecord('viewer', []))
      .mockResolvedValue(userRecord('viewer', ['inbox']));
    const viewerInboxes = createViewerInboxes({ readRecordsByKeys: user });

    // No record, another account's, and one without inboxes all list
    // nothing, and none of them answers the next query of the revision.
    for (const reads of [1, 2, 3]) {
      expect(await viewerInboxes(signedIn, 0)).toEqual([]);
      expect(user).toHaveBeenCalledTimes(reads);
    }
    expect(await viewerInboxes(signedIn, 0)).toEqual(['inbox']);
    expect(viewerInboxes(signedIn, 0)).toEqual(['inbox']);
    expect(user).toHaveBeenCalledTimes(4);
  });

  it("lists nothing from another account's record, a cache without one, or a failed read", async () => {
    for (const user of [
      cachedUser('previous-viewer', ['inbox', 'teammate-inbox']),
      vi.fn<CacheHost['readRecordsByKeys']>().mockResolvedValue({
        revision: INITIAL_CACHE_REVISION,
        records: [],
      }),
      vi
        .fn<CacheHost['readRecordsByKeys']>()
        .mockRejectedValue(new Error('gone')),
    ]) {
      const shares = vi
        .fn<CacheHost['entityFilter']>()
        .mockResolvedValue(sharedPage([]));
      expect(
        await listed(
          { readRecordsByKeys: records(), entityFilter: shares },
          [hit, teammateHit],
          createViewerInboxes({ readRecordsByKeys: user })(signedIn, 0)
        )
      ).toEqual([]);
      expect(user).toHaveBeenCalledOnce();
      expect(shares).not.toHaveBeenCalled();
    }
  });

  it('reads nothing without a signed-in account, and trusts an answered links read alone', async () => {
    const user = cachedUser('viewer', ['inbox', 'teammate-inbox']);
    const viewerInboxes = createViewerInboxes({ readRecordsByKeys: user });
    const signedOut = viewerInboxes(
      { userId: undefined, linkIds: undefined },
      0
    );
    expect(signedOut).toEqual([]);
    const read = records();
    expect(
      await listed(withoutShares(read), [hit, teammateHit], signedOut)
    ).toEqual([]);
    expect(read).not.toHaveBeenCalled();

    const answered = viewerInboxes({ userId: 'viewer', linkIds: ['inbox'] }, 0);
    expect(answered).toEqual(['inbox']);
    const own = await listed(withoutShares(read), [hit, teammateHit], answered);
    expect(own.map((item) => item.id)).toEqual(['thread']);
    expect(user).not.toHaveBeenCalled();
  });
});

describe('the documents the cache test reads', () => {
  // `viewer_inboxes` in soup_filter_cache_adapter's Mail tests writes this
  // MailAccounts document into the real engine and reads the viewer's record
  // with this selection; a change to either updates the hand-kept file.
  it('are the MailAccounts query and the selection the inbox read sends', async () => {
    const fixture = JSON.parse(
      readFileSync(
        resolve(
          dirname(fileURLToPath(import.meta.url)),
          '../../../../../../crates/local_cache/soup_filter_cache_adapter/fixtures',
          'web-viewer-inboxes.json'
        ),
        'utf8'
      )
    );
    expect(fixture.mailAccounts).toEqual({
      document: stringifyDocument(MailAccountsDocument),
      operationName: 'MailAccounts',
    });
    const read = vi
      .fn<CacheHost['readRecordsByKeys']>()
      .mockResolvedValue({ revision: INITIAL_CACHE_REVISION, records: [] });
    await createViewerInboxes({ readRecordsByKeys: read })(
      { userId: 'viewer', linkIds: undefined },
      0,
      { priority: 'typed-search' }
    );
    expect(read).toHaveBeenCalledExactlyOnceWith({
      ...fixture.viewerInboxes,
      keys: ['GraphqlUser:viewer'],
      priority: 'typed-search',
    });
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

  it('checks the first hits in engine search order when more lie outside the viewer inboxes than one page holds', async () => {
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
