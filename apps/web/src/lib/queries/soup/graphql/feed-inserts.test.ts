import { TRACE_PARENT_CONTEXT_KEY } from '@app/lib/urql-solid/trace-parent-exchange';
import { Telemetry, type TraceContext } from '@macro-inc/observability';
import { CombinedError } from '@urql/core';
import { afterEach, describe, expect, it, onTestFinished, vi } from 'vitest';

const { query, cacheHost, projection } = vi.hoisted(() => ({
  query: vi.fn(),
  cacheHost: { current: undefined as unknown },
  projection: { supported: true },
}));

vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: () => ({ query }),
  getGraphqlSoupCacheHost: () => cacheHost.current,
}));
vi.mock('@service-storage/graphql-soup-transport', () => ({
  graphqlSoupProjectionSupported: () => projection.supported,
}));

import { registerActiveGraphqlSoupQuery } from './active-queries';
import {
  canInsertIntoSoupFeeds,
  createFeedInsertList,
  feedInsertKeys,
  insertIntoMissingSoupFeeds,
  resetSoupFeedInserts,
  type SoupFeedSort,
} from './feed-inserts';

type CachedRecord = {
  __typename: string;
  id: string;
  name: string;
  notifications?: { id: string }[];
};
type RecordedSpan = { attrs: Record<string, unknown>; errors: unknown[] };

const DOC_ID = '11111111-1111-4111-8111-111111111111';
const KEY = `GraphqlSoupDocument:${DOC_ID}`;
const RECORD: CachedRecord = {
  __typename: 'GraphqlSoupDocument',
  id: DOC_ID,
  name: 'Plan',
};
const INITIATIVE_ID = '22222222-2222-4222-8222-222222222222';
const INITIATIVE: CachedRecord = {
  __typename: 'GraphqlSoupInitiative',
  id: INITIATIVE_ID,
  name: 'Launch',
};

function answerById(items: CachedRecord[] = [RECORD]) {
  query.mockImplementation((_document, variables) => ({
    toPromise: async () => ({
      data: { user: { soup: { items } } },
      variables,
    }),
  }));
}

/** The device cache, holding `records`. */
function deviceCache(records: CachedRecord[] = []) {
  const readRecordsByKeys = vi.fn(async ({ keys }: { keys: string[] }) => ({
    revision: '1',
    records: records.flatMap((record) => {
      const recordKey = `${record.__typename}:${record.id}`;
      return keys.includes(recordKey) ? [{ recordKey, record }] : [];
    }),
  }));
  cacheHost.current = { liveQueries: true, readRecordsByKeys };
  return readRecordsByKeys;
}

function recordSpans(): RecordedSpan[] {
  const spans: RecordedSpan[] = [];
  const span = vi.spyOn(Telemetry, 'span').mockImplementation(((
    _name: string,
    operation: (span: unknown) => Promise<unknown>
  ) => {
    const recorded: RecordedSpan = { attrs: {}, errors: [] };
    spans.push(recorded);
    return operation({
      setAttr: (key: string, value: unknown) => {
        recorded.attrs[key] = value;
      },
      error: (error: unknown) => recorded.errors.push(error),
    });
  }) as never);
  onTestFinished(() => span.mockRestore());
  return spans;
}

/** The GraphQL sort of a list in each feed, or of a list in none. */
const FEED_SORT = {
  notified_at: 'NOTIFIED_AT',
  touched_by_me: 'TOUCHED_BY_ME',
  updated_at: 'UPDATED_AT',
} as const;

/** A mounted flat list, registered as `useSoupItemsQuery` registers one. */
function mountFeed(
  sortMethod: keyof typeof FEED_SORT,
  holds: (key: string) => boolean,
  takesInserts: (key: string) => Promise<boolean | 'unanswered'> = async () =>
    true
) {
  const target = createFeedInsertList()('input');
  const refresh = vi.fn(async () => {});
  onTestFinished(
    registerActiveGraphqlSoupQuery({
      isEnabled: () => true,
      refresh,
      input: () => ({ initial: { sortMethod: FEED_SORT[sortMethod] } }),
      holds,
      insertTarget: () => target,
      takesInserts,
    })
  );
  return {
    refresh,
    keys: (feed: SoupFeedSort) => feedInsertKeys(feed, target),
  };
}

afterEach(() => {
  resetSoupFeedInserts();
  query.mockReset();
  cacheHost.current = undefined;
  projection.supported = true;
});

describe('insertIntoMissingSoupFeeds', () => {
  it.each([1, 2, 4])(
    'reads an uncached entity once by id for %i mounted feeds and refetches none',
    async (count) => {
      deviceCache();
      answerById();
      const feeds = Array.from({ length: count }, () =>
        mountFeed('notified_at', () => false)
      );

      await Promise.all([
        insertIntoMissingSoupFeeds('document', DOC_ID, 'notified_at'),
        insertIntoMissingSoupFeeds('document', DOC_ID, 'notified_at'),
      ]);

      expect(query).toHaveBeenCalledTimes(1);
      const input = query.mock.calls[0][1].input.initial;
      expect(input.limit).toBe(1);
      expect(input.filters.documentFilter).toEqual({ literal: { id: DOC_ID } });
      for (const feed of feeds) {
        expect(feed.keys('notified_at')).toEqual([KEY]);
        expect(feed.keys('touched_by_me')).toEqual([]);
        expect(feed.refresh).not.toHaveBeenCalled();
      }
    }
  );

  it('reads nothing when no mounted feed misses the entity', async () => {
    const readRecordsByKeys = deviceCache();
    answerById();
    mountFeed('notified_at', (key) => key === KEY);
    mountFeed('updated_at', () => false);

    await insertIntoMissingSoupFeeds('document', DOC_ID, 'notified_at');
    await insertIntoMissingSoupFeeds('document', DOC_ID, 'touched_by_me');

    expect(readRecordsByKeys).not.toHaveBeenCalled();
    expect(query).not.toHaveBeenCalled();
  });

  it('reads nothing when no list missing the entity could show it', async () => {
    const readRecordsByKeys = deviceCache();
    answerById();
    const takes = vi.fn(async () => false);
    const feed = mountFeed('notified_at', () => false, takes);

    await insertIntoMissingSoupFeeds('document', DOC_ID, 'notified_at');

    expect(takes).toHaveBeenCalledWith(KEY);
    expect(readRecordsByKeys).not.toHaveBeenCalled();
    expect(query).not.toHaveBeenCalled();
    expect(feed.keys('notified_at')).toEqual([]);
  });

  it('takes the row from the device cache when it holds one', async () => {
    const spans = recordSpans();
    const readRecordsByKeys = deviceCache([RECORD]);
    answerById();
    const feed = mountFeed('touched_by_me', () => false);

    await insertIntoMissingSoupFeeds('document', DOC_ID, 'touched_by_me');

    expect(readRecordsByKeys).toHaveBeenCalledWith(
      expect.objectContaining({ keys: [KEY] })
    );
    expect(query).not.toHaveBeenCalled();
    expect(feed.keys('touched_by_me')).toEqual([KEY]);
    expect(spans).toEqual([
      {
        attrs: expect.objectContaining({
          'soup.read_source': 'cache',
          'soup.found': true,
          'soup.targets': 1,
        }),
        errors: [],
      },
    ]);
  });

  it('takes a repeat notification row from the first insert, not a read', async () => {
    const readRecordsByKeys = deviceCache();
    answerById();
    const feed = mountFeed('notified_at', () => false);

    await insertIntoMissingSoupFeeds('document', DOC_ID, 'notified_at');
    await insertIntoMissingSoupFeeds('document', DOC_ID, 'notified_at');

    expect(readRecordsByKeys).toHaveBeenCalledTimes(1);
    expect(query).toHaveBeenCalledTimes(1);
    expect(feed.keys('notified_at')).toEqual([KEY]);
  });

  it('skips entity kinds with no by-id Soup input', async () => {
    const readRecordsByKeys = deviceCache();
    answerById();
    mountFeed('notified_at', () => false);

    await insertIntoMissingSoupFeeds('channelThread', DOC_ID, 'notified_at');

    expect(readRecordsByKeys).not.toHaveBeenCalled();
    expect(query).not.toHaveBeenCalled();
  });

  it('inserts a project the viewer created into touched feeds', async () => {
    deviceCache();
    answerById([INITIATIVE]);
    const feed = mountFeed('touched_by_me', () => false);

    await insertIntoMissingSoupFeeds(
      'initiative',
      INITIATIVE_ID,
      'touched_by_me'
    );

    expect(query).toHaveBeenCalledTimes(1);
    expect(
      query.mock.calls[0][1].input.initial.filters.initiativeFilter
    ).toEqual({ literal: { id: INITIATIVE_ID } });
    expect(feed.keys('touched_by_me')).toEqual([
      `GraphqlSoupInitiative:${INITIATIVE_ID}`,
    ]);
  });

  it('reads a notified row by id when its cached copy predates the notification', async () => {
    // A new channel is pushed before its invite notification exists, so the
    // cached row lists no notification, and a notified list that shows a row
    // by its notifications would hide it until something else rewrote it.
    const spans = recordSpans();
    deviceCache([{ ...RECORD, notifications: [] }]);
    answerById();
    const feed = mountFeed('notified_at', () => false);

    await insertIntoMissingSoupFeeds('document', DOC_ID, 'notified_at', {
      notificationId: 'notification-1',
    });

    expect(query).toHaveBeenCalledOnce();
    expect(feed.keys('notified_at')).toEqual([KEY]);
    expect(spans[0].attrs).toEqual(
      expect.objectContaining({
        'soup.cache_stale': true,
        'soup.read_source': 'network',
        'soup.found': true,
      })
    );
  });

  it('checks the row again for a repeat that brings a new notification', async () => {
    // The first notification may be done by now: a repeat shows the row only
    // if it lists the new one, so it is not taken from the first insert.
    const readRecordsByKeys = deviceCache([
      { ...RECORD, notifications: [{ id: 'notification-1' }] },
    ]);
    answerById();
    const feed = mountFeed('notified_at', () => false);

    await insertIntoMissingSoupFeeds('document', DOC_ID, 'notified_at', {
      notificationId: 'notification-1',
    });
    await insertIntoMissingSoupFeeds('document', DOC_ID, 'notified_at', {
      notificationId: 'notification-2',
    });

    expect(readRecordsByKeys).toHaveBeenCalledTimes(2);
    expect(query).toHaveBeenCalledOnce();
    expect(feed.keys('notified_at')).toEqual([KEY]);
  });

  it('checks each concurrent notification against the row on its own', async () => {
    // The row no longer lists the first notification, and the server's
    // answer lacks the row; the second notification is still listed.
    deviceCache([{ ...RECORD, notifications: [{ id: 'notification-2' }] }]);
    answerById([]);
    const feed = mountFeed('notified_at', () => false);

    await Promise.all([
      insertIntoMissingSoupFeeds('document', DOC_ID, 'notified_at', {
        notificationId: 'notification-1',
      }),
      insertIntoMissingSoupFeeds('document', DOC_ID, 'notified_at', {
        notificationId: 'notification-2',
      }),
    ]);

    expect(feed.keys('notified_at')).toEqual([KEY]);
  });

  it('keeps a stale cached row when the by-id read fails', async () => {
    // Lists that do not show rows by their notifications still take it.
    const spans = recordSpans();
    deviceCache([{ ...RECORD, notifications: [] }]);
    query.mockImplementation(() => ({
      toPromise: async () => ({
        data: undefined,
        error: new CombinedError({ networkError: new Error('offline') }),
      }),
    }));
    const feed = mountFeed('notified_at', () => false);

    await insertIntoMissingSoupFeeds('document', DOC_ID, 'notified_at', {
      notificationId: 'notification-1',
    });

    expect(feed.keys('notified_at')).toEqual([KEY]);
    expect(spans[0].attrs).toEqual(
      expect.objectContaining({
        'soup.cache_stale': true,
        'soup.read_source': 'network_error',
        'soup.found': true,
      })
    );
  });

  it('says when the server answers the row without its notification', async () => {
    const spans = recordSpans();
    deviceCache();
    answerById([{ ...RECORD, notifications: [] }]);
    mountFeed('notified_at', () => false);

    await insertIntoMissingSoupFeeds('document', DOC_ID, 'notified_at', {
      notificationId: 'notification-1',
    });

    expect(spans[0].attrs).toEqual(
      expect.objectContaining({
        'soup.read_source': 'network',
        'soup.lists_notification': false,
      })
    );
  });

  it('takes a cached notified row that lists the notification', async () => {
    deviceCache([{ ...RECORD, notifications: [{ id: 'notification-1' }] }]);
    answerById();
    const feed = mountFeed('notified_at', () => false);

    await insertIntoMissingSoupFeeds('document', DOC_ID, 'notified_at', {
      notificationId: 'notification-1',
    });

    expect(query).not.toHaveBeenCalled();
    expect(feed.keys('notified_at')).toEqual([KEY]);
  });

  it('reads a notified row by id from the server when the device cache fails', async () => {
    // A busy or starting engine can time a read out; no write reads a
    // notified feed again, so only the by-id read can bring the row.
    const spans = recordSpans();
    const failure = new Error('owner gone');
    cacheHost.current = {
      liveQueries: true,
      readRecordsByKeys: vi.fn(async () => {
        throw failure;
      }),
    };
    answerById();
    const feed = mountFeed('notified_at', () => false);

    await insertIntoMissingSoupFeeds('document', DOC_ID, 'notified_at');

    expect(query).toHaveBeenCalledOnce();
    expect(feed.keys('notified_at')).toEqual([KEY]);
    expect(feed.refresh).not.toHaveBeenCalled();
    expect(spans).toEqual([
      {
        attrs: expect.objectContaining({
          'soup.cache_failed': true,
          'soup.read_source': 'network',
          'soup.found': true,
        }),
        // The by-id read recovered the row, so the insert did not fail.
        errors: [],
      },
    ]);
  });

  it('reads nothing more for a notified row while the cache is paused', async () => {
    const spans = recordSpans();
    cacheHost.current = {
      liveQueries: true,
      paused: true,
      readRecordsByKeys: vi.fn(async () => {
        throw new Error('cache paused');
      }),
    };
    answerById();
    const feed = mountFeed('notified_at', () => false);

    await insertIntoMissingSoupFeeds('document', DOC_ID, 'notified_at');

    expect(query).not.toHaveBeenCalled();
    expect(feed.keys('notified_at')).toEqual([]);
    expect(spans[0].attrs).toEqual(
      expect.objectContaining({
        'soup.cache_failed': true,
        'soup.read_source': 'cache_error',
      })
    );
    expect(spans[0].errors).toHaveLength(1);
  });

  it.each(['notified_at', 'touched_by_me'] as const)(
    'inserts into a %s list when the cache could not say whether it takes the row',
    async (sort) => {
      // The cache failed or timed out answering for the list's filters: the
      // list's own live read of the row decides whether it shows.
      const spans = recordSpans();
      deviceCache([RECORD]);
      const feed = mountFeed(
        sort,
        () => false,
        async () => 'unanswered'
      );

      await insertIntoMissingSoupFeeds('document', DOC_ID, sort, {
        refresh: sort === 'touched_by_me',
      });

      expect(feed.keys(sort)).toEqual([KEY]);
      // A writer that read every list before inserts still reads one the
      // cache could not answer for, which may not show the row; a notified
      // feed is never read again.
      expect(feed.refresh).toHaveBeenCalledTimes(
        sort === 'touched_by_me' ? 1 : 0
      );
      expect(spans[0].attrs).toEqual(
        expect.objectContaining({
          'soup.targets': 1,
          'soup.unanswered': 1,
          'soup.untaken': 0,
          'soup.read_source': 'cache',
        })
      );
    }
  );

  it.each([
    ['fails', 'network_error', 1],
    ['finds no entity', 'network', 0],
  ] as const)(
    'inserts nothing and refetches no feed when the by-id read %s',
    async (outcome, source, errors) => {
      const spans = recordSpans();
      deviceCache();
      if (outcome === 'fails') {
        query.mockImplementation(() => ({
          toPromise: async () => ({
            error: new CombinedError({ networkError: new Error('offline') }),
          }),
        }));
      } else {
        answerById([]);
      }
      const feed = mountFeed('notified_at', () => false);

      await insertIntoMissingSoupFeeds('document', DOC_ID, 'notified_at');

      expect(feed.keys('notified_at')).toEqual([]);
      expect(feed.refresh).not.toHaveBeenCalled();
      expect(spans).toHaveLength(1);
      expect(spans[0].attrs).toEqual(
        expect.objectContaining({
          'soup.read_source': source,
          'soup.found': false,
        })
      );
      expect(spans[0].errors).toHaveLength(errors);
    }
  );

  it('reads again only the touched lists an own-touch insert cannot reach', async () => {
    const spans = recordSpans();
    deviceCache([RECORD]);
    answerById();
    const taking = mountFeed('touched_by_me', () => false);
    const untaken = mountFeed(
      'touched_by_me',
      () => false,
      async () => false
    );
    const holding = mountFeed('touched_by_me', (key) => key === KEY);
    const notified = mountFeed(
      'notified_at',
      () => false,
      async () => false
    );

    await insertIntoMissingSoupFeeds('document', DOC_ID, 'touched_by_me', {
      refresh: true,
    });

    expect(taking.keys('touched_by_me')).toEqual([KEY]);
    expect(taking.refresh).not.toHaveBeenCalled();
    expect(untaken.refresh).toHaveBeenCalledOnce();
    expect(holding.refresh).not.toHaveBeenCalled();
    expect(notified.refresh).not.toHaveBeenCalled();
    expect(spans[0].attrs).toEqual(
      expect.objectContaining({
        'soup.targets': 1,
        'soup.untaken': 1,
        'soup.refreshed': 1,
      })
    );
  });

  it('reads the touched lists again when no list could take the insert', async () => {
    const readRecordsByKeys = deviceCache([RECORD]);
    const untaken = mountFeed(
      'touched_by_me',
      () => false,
      async () => false
    );

    await insertIntoMissingSoupFeeds('document', DOC_ID, 'touched_by_me', {
      refresh: true,
    });

    expect(readRecordsByKeys).not.toHaveBeenCalled();
    expect(untaken.refresh).toHaveBeenCalledOnce();
  });

  it.each([
    ['the device cache fails', 'cache_error'],
    ['the by-id read fails', 'network_error'],
    ['the by-id read finds no entity', 'network'],
  ] as const)(
    'reads the lists it would insert into again when %s',
    async (outcome, source) => {
      const spans = recordSpans();
      if (outcome === 'the device cache fails') {
        cacheHost.current = {
          liveQueries: true,
          readRecordsByKeys: vi.fn(async () => {
            throw new Error('owner gone');
          }),
        };
      } else deviceCache();
      if (outcome === 'the by-id read fails') {
        query.mockImplementation(() => ({
          toPromise: async () => ({
            error: new CombinedError({ networkError: new Error('offline') }),
          }),
        }));
      } else answerById([]);
      const feed = mountFeed('touched_by_me', () => false);

      await insertIntoMissingSoupFeeds('document', DOC_ID, 'touched_by_me', {
        refresh: true,
      });

      expect(feed.keys('touched_by_me')).toEqual([]);
      expect(feed.refresh).toHaveBeenCalledOnce();
      expect(spans[0].attrs).toEqual(
        expect.objectContaining({
          'soup.read_source': source,
          'soup.refreshed': 1,
        })
      );
    }
  );

  it('runs the insert in the trace of the write that caused it', async () => {
    deviceCache([RECORD]);
    mountFeed('touched_by_me', () => false);
    const run = vi.fn();
    const context: TraceContext = {
      run: (operation) => {
        run();
        return operation();
      },
    };

    await insertIntoMissingSoupFeeds('document', DOC_ID, 'touched_by_me', {
      context,
    });

    expect(run).toHaveBeenCalledOnce();
  });

  it('reads the row by id inside the insert span', async () => {
    // The cache read awaited first, so the ambient trace context is gone by
    // the time the by-id request leaves; the span is handed to it instead.
    let insertSpan: unknown;
    const span = vi.spyOn(Telemetry, 'span').mockImplementation(((
      _name: string,
      operation: (span: unknown) => Promise<unknown>
    ) => {
      insertSpan = { setAttr: () => undefined, error: () => undefined };
      return operation(insertSpan);
    }) as never);
    onTestFinished(() => span.mockRestore());
    deviceCache();
    answerById();
    mountFeed('notified_at', () => false);

    await insertIntoMissingSoupFeeds('document', DOC_ID, 'notified_at');

    expect(query).toHaveBeenCalledOnce();
    expect(query.mock.calls[0][2]).toEqual(
      expect.objectContaining({ [TRACE_PARENT_CONTEXT_KEY]: insertSpan })
    );
  });

  it.each([
    ['no cache host', undefined],
    ['a host without live queries', { liveQueries: false }],
  ])('inserts nothing with %s', async (_label, host) => {
    cacheHost.current = host;
    answerById();
    const feed = mountFeed('notified_at', () => false);

    await insertIntoMissingSoupFeeds('document', DOC_ID, 'notified_at');

    expect(query).not.toHaveBeenCalled();
    expect(feed.keys('notified_at')).toEqual([]);
  });

  it('reads nothing while the server cannot answer the cache projection', async () => {
    const readRecordsByKeys = deviceCache();
    projection.supported = false;
    answerById();
    const feed = mountFeed('notified_at', () => false);

    await insertIntoMissingSoupFeeds('document', DOC_ID, 'notified_at');

    expect(readRecordsByKeys).not.toHaveBeenCalled();
    expect(query).not.toHaveBeenCalled();
    expect(feed.keys('notified_at')).toEqual([]);
  });

  it('adds nothing for a read that a session reset overtook', async () => {
    const spans = recordSpans();
    deviceCache();
    let answer: () => void = () => {};
    query.mockImplementationOnce(() => ({
      toPromise: () =>
        new Promise((resolve) => {
          answer = () =>
            resolve({ data: { user: { soup: { items: [RECORD] } } } });
        }),
    }));
    const feed = mountFeed('notified_at', () => false);

    const overtaken = insertIntoMissingSoupFeeds(
      'document',
      DOC_ID,
      'notified_at'
    );
    await vi.waitFor(() => expect(query).toHaveBeenCalledTimes(1));
    resetSoupFeedInserts();
    answer();
    await overtaken;

    expect(feed.keys('notified_at')).toEqual([]);
    expect(spans[0].attrs['soup.discarded']).toBe(true);

    // The new session reads the entity again rather than joining that read.
    answerById();
    await insertIntoMissingSoupFeeds('document', DOC_ID, 'notified_at');
    expect(query).toHaveBeenCalledTimes(2);
    expect(feed.keys('notified_at')).toEqual([KEY]);
  });
});

describe('canInsertIntoSoupFeeds', () => {
  it.each([
    'document',
    'chat',
    'project',
    'emailThread',
    'channel',
    'call',
    'calendarEvent',
    'initiative',
    'crmCompany',
    'databaseRow',
  ] as const)('inserts an own %s write with a cache host', (tag) => {
    cacheHost.current = { liveQueries: true };
    expect(canInsertIntoSoupFeeds(tag)).toBe(true);
  });

  it.each([
    'channelThread',
    'agentSession',
    'foreignEntity',
    'crmContact',
    'harness',
    'team',
  ] as const)('reads feeds again for an own %s write', (tag) => {
    cacheHost.current = { liveQueries: true };
    expect(canInsertIntoSoupFeeds(tag)).toBe(false);
  });

  it.each([
    ['no cache host', undefined],
    ['a host without live queries', { liveQueries: false }],
  ])('reads feeds again with %s', (_label, host) => {
    cacheHost.current = host;
    expect(canInsertIntoSoupFeeds('document')).toBe(false);
  });

  it('reads feeds again while the server cannot answer the cache projection', () => {
    cacheHost.current = { liveQueries: true };
    projection.supported = false;
    expect(canInsertIntoSoupFeeds('document')).toBe(false);
  });
});
