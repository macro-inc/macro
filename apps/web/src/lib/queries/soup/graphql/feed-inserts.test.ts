import { afterEach, describe, expect, it, onTestFinished, vi } from 'vitest';

const { query, cacheHost } = vi.hoisted(() => ({
  query: vi.fn(),
  cacheHost: { current: undefined as unknown },
}));

vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: () => ({ query }),
  getGraphqlSoupCacheHost: () => cacheHost.current,
}));

import { registerActiveGraphqlSoupQuery } from './active-queries';
import {
  clearSoupFeedInserts,
  feedInsertRecords,
  insertIntoMissingSoupFeeds,
} from './feed-inserts';

const DOC_ID = '11111111-1111-4111-8111-111111111111';
const KEY = `GraphqlSoupDocument:${DOC_ID}`;
const RECORD = { __typename: 'GraphqlSoupDocument', id: DOC_ID, name: 'Plan' };

function answerById() {
  query.mockImplementation((_document, variables) => ({
    toPromise: async () => ({
      data: { user: { soup: { items: [RECORD] } } },
      variables,
    }),
  }));
}

function mountFeed(sortMethod: string, holds: (key: string) => boolean) {
  const refresh = vi.fn(async () => {});
  onTestFinished(
    registerActiveGraphqlSoupQuery({
      isEnabled: () => true,
      refresh,
      body: () => ({ params: { sort_method: sortMethod } }),
      holds,
    })
  );
  return refresh;
}

afterEach(() => {
  clearSoupFeedInserts();
  query.mockReset();
  cacheHost.current = undefined;
});

describe('insertIntoMissingSoupFeeds', () => {
  it.each([1, 2, 4])(
    'reads an uncached entity once by id for %i mounted feeds and refetches none',
    async (feeds) => {
      answerById();
      const refreshes = Array.from({ length: feeds }, () =>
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
      expect(feedInsertRecords('notified_at')).toEqual([RECORD]);
      expect(feedInsertRecords('touched_by_me')).toEqual([]);
      for (const refresh of refreshes) expect(refresh).not.toHaveBeenCalled();
    }
  );

  it('reads nothing when no mounted feed misses the entity', async () => {
    answerById();
    mountFeed('notified_at', (key) => key === KEY);
    mountFeed('updated_at', () => false);

    await insertIntoMissingSoupFeeds('document', DOC_ID, 'notified_at');
    await insertIntoMissingSoupFeeds('document', DOC_ID, 'touched_by_me');

    expect(query).not.toHaveBeenCalled();
    expect(feedInsertRecords('notified_at')).toEqual([]);
  });

  it('takes the row from the device cache when it holds one', async () => {
    answerById();
    const readRecordsByKeys = vi.fn(async () => ({
      revision: 1,
      records: [{ recordKey: KEY, record: RECORD }],
    }));
    cacheHost.current = { readRecordsByKeys };
    mountFeed('touched_by_me', () => false);

    await insertIntoMissingSoupFeeds('document', DOC_ID, 'touched_by_me');

    expect(readRecordsByKeys).toHaveBeenCalledWith(
      expect.objectContaining({ keys: [KEY] })
    );
    expect(query).not.toHaveBeenCalled();
    expect(feedInsertRecords('touched_by_me')).toEqual([RECORD]);
  });

  it('takes a repeat notification row from the first insert, not the network', async () => {
    answerById();
    mountFeed('notified_at', () => false);

    await insertIntoMissingSoupFeeds('document', DOC_ID, 'notified_at');
    await insertIntoMissingSoupFeeds('document', DOC_ID, 'notified_at');

    expect(query).toHaveBeenCalledTimes(1);
    expect(feedInsertRecords('notified_at')).toEqual([RECORD]);
  });

  it('skips entity kinds with no by-id Soup input', async () => {
    answerById();
    mountFeed('notified_at', () => false);

    await insertIntoMissingSoupFeeds('channelThread', DOC_ID, 'notified_at');

    expect(query).not.toHaveBeenCalled();
  });
});
