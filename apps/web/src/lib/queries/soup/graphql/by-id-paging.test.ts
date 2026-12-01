// A by-ID Soup list's next page while its chain is replaced: a cache reset,
// a changed request, or one with no GraphQL translation skips the page with
// no error, and the new chain pages from its own first page.
import { Telemetry } from '@macro-inc/observability';
import type { OperationResult } from '@urql/core';
import { batch, createRoot, createSignal } from 'solid-js';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { parseCacheRevision } from '../../../graphql-cache/protocol';

const getGraphqlSoupClientMock = vi.hoisted(() => vi.fn());
const getGraphqlSoupNetworkClientMock = vi.hoisted(() => vi.fn());
const getGraphqlSoupCacheHostMock = vi.hoisted(() => vi.fn());
const entityFilterMock = vi.hoisted(() => vi.fn());
const readRecordsByKeysMock = vi.hoisted(() => vi.fn());
const mapGraphqlSoupItemMock = vi.hoisted(() => vi.fn((item) => item));
const mapSoupPageToEntityListMock = vi.hoisted(() =>
  vi.fn(
    (page, _options?: { showSupportedForeignEntities?: boolean }) => page.items
  )
);
const makeGraphqlSoupInputMock = vi.hoisted(() => vi.fn());

vi.mock('../../../graphql-cache/exchange/record-selection', () => ({
  selectRecords: vi.fn((document) => ({ document })),
  readRecordsByKeys: readRecordsByKeysMock,
}));

vi.mock('../../../graphql-cache/exchange/normalized-cache-exchange', () => ({
  normalizedCacheResultMetadata: (result: OperationResult) =>
    result.extensions?.__macroNormalizedCache,
}));

vi.mock('@service-storage/graphql-soup', () => ({
  emailThreadSortTs: (record: {
    latestInboundMessageTs?: string;
    updatedAt: string;
  }) => record.latestInboundMessageTs ?? record.updatedAt,
  getGraphqlSoupClient: getGraphqlSoupClientMock,
  getGraphqlSoupNetworkClient: getGraphqlSoupNetworkClientMock,
  getGraphqlSoupCacheHost: getGraphqlSoupCacheHostMock,
  hasGraphqlCacheHost: () => getGraphqlSoupCacheHostMock() !== undefined,
  graphqlSoupProjectionSupported: () => true,
  mapGraphqlSoupItem: mapGraphqlSoupItemMock,
}));

vi.mock('./ast', () => ({
  makeGraphqlSoupInput: makeGraphqlSoupInputMock,
}));

vi.mock('../transform-utils', () => ({
  mapApiSoupItemToEntity: vi.fn((item) => item),
  mapSoupPageToEntityList: mapSoupPageToEntityListMock,
}));

vi.mock('@queries/client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return { queryClient: new QueryClient() };
});

import { queryClient } from '@queries/client';
import { cacheReadSummary } from '../../cache-read';
import {
  deferred,
  type FakeExecution,
  graphqlSoupPage,
  makeFakeClient,
  REVISION_0,
} from './by-id-read.test-helpers';
import { createSoupLiveQuery } from './create-soup-live-query';

/** The changes a paging test makes to a live list between its pages. */
type PagedList = {
  resetCache: () => void;
  setLimit: (limit: number | undefined) => void;
};

/** A fake client whose `request(n)` resolves once its nth request is sent. */
function makeAwaitedClient() {
  const sent = new Map<number, ReturnType<typeof deferred<FakeExecution>>>();
  const nth = (index: number) => {
    let request = sent.get(index);
    if (!request) {
      request = deferred<FakeExecution>();
      sent.set(index, request);
    }
    return request;
  };
  const fake = makeFakeClient((execution) =>
    nth(fake.executions.length - 1).resolve(execution)
  );
  return { ...fake, request: (index: number) => nth(index).promise };
}

beforeEach(() => {
  queryClient.clear();
  vi.clearAllMocks();
  mapSoupPageToEntityListMock.mockImplementation((page) => page.items);
  getGraphqlSoupCacheHostMock.mockReturnValue(undefined);
  makeGraphqlSoupInputMock.mockReturnValue({
    initial: { limit: 50, sortMethod: 'UPDATED_AT' },
  });
});

describe('a next page asked for without an input', () => {
  const cached = {
    __typename: 'GraphqlSoupChannel' as const,
    id: 'cached',
    createdAt: '2026-01-01T00:00:00Z',
    updatedAt: '2026-01-01T00:00:00Z',
  };
  it.each([
    {
      name: 'the cache was reset',
      skip: 'waiting',
      restarts: true,
      change: (list: PagedList) => list.resetCache(),
    },
    {
      name: 'the cache was reset as the request changed',
      skip: 'waiting',
      restarts: true,
      change: (list: PagedList) => {
        list.resetCache();
        list.setLimit(3);
      },
    },
    {
      name: 'the cache was reset as the request lost its GraphQL translation',
      skip: 'unbuildable',
      restarts: false,
      change: (list: PagedList) => {
        list.resetCache();
        list.setLimit(undefined);
      },
    },
    {
      name: 'the request changed',
      skip: 'waiting',
      restarts: true,
      change: (list: PagedList) => list.setLimit(3),
    },
    {
      name: 'the request lost its GraphQL translation',
      skip: 'unbuildable',
      restarts: false,
      change: (list: PagedList) => list.setLimit(undefined),
    },
  ])(
    'is skipped as $skip, with no error, when $name',
    async ({ skip, restarts, change }) => {
      const reported = vi.spyOn(Telemetry, 'error');
      const recorded = vi.spyOn(cacheReadSummary, 'record');
      const fake = makeAwaitedClient();
      getGraphqlSoupClientMock.mockReturnValue(fake.client);
      const generations = new Set<() => void>();
      entityFilterMock.mockResolvedValue({
        kind: 'live-query',
        revision: parseCacheRevision(REVISION_0),
        reset: true,
        keys: ['GraphqlSoupChannel:cached'],
        upserts: [{ recordKey: 'GraphqlSoupChannel:cached', record: cached }],
        patches: [],
        removed: [],
        retainedKeys: [],
        optimistic: false,
      });
      getGraphqlSoupCacheHostMock.mockReturnValue({
        liveQueries: true,
        currentRevision: async () => REVISION_0,
        entityFilter: entityFilterMock,
        onCacheChanged: () => () => {},
        onCacheGenerationChanged: (callback: () => void) => {
          generations.add(callback);
          return () => generations.delete(callback);
        },
      });
      const [limit, setLimit] = createSignal<number | undefined>(2);
      const { query, dispose } = createRoot((dispose) => ({
        query: createSoupLiveQuery(
          () => {
            const pageLimit = limit();
            return pageLimit === undefined
              ? undefined
              : { sortMethod: 'CREATED_AT', limit: pageLimit };
          },
          () => ({
            projection: 'channel-list',
            cacheFirstEntities: [
              { entityType: 'CHANNEL', entityId: 'cached' },
              { entityType: 'CHANNEL', entityId: 'first' },
              { entityType: 'CHANNEL', entityId: 'second' },
            ],
          })
        ),
        dispose,
      }));
      try {
        const first = await fake.request(0);
        expect(fake.executions).toHaveLength(1);
        first.next(
          graphqlSoupPage({
            items: [{ ...cached, id: 'first' }],
            next_cursor: 'page-2',
          })
        );
        expect(query.hasNextPage()).toBe(true);

        // One batch, so the list asks for the next page before the change
        // can start a new page chain: the case that failed before.
        let asked: Promise<void> | undefined;
        batch(() => {
          change({
            resetCache: () => {
              for (const changed of generations) changed();
            },
            setLimit,
          });
          asked = query.fetchNextPage();
        });
        await asked;

        expect(recorded).toHaveBeenCalledWith('soup-by-id', {
          kind: 'skipped',
          reason: skip,
        });
        expect(query.isFetchingNextPage()).toBe(false);
        // No next page went out; a new chain starts from its own first page.
        if (restarts) await fake.request(1);
        expect(fake.executions).toHaveLength(restarts ? 2 : 1);
        for (const { variables } of fake.executions)
          expect(variables).toEqual({
            input: { initial: expect.anything() },
          });
        expect(reported).not.toHaveBeenCalled();
      } finally {
        dispose();
        reported.mockRestore();
        recorded.mockRestore();
      }
    }
  );

  it('pages the new chain once it has its own first page', async () => {
    const reported = vi.spyOn(Telemetry, 'error');
    const recorded = vi.spyOn(cacheReadSummary, 'record');
    const fake = makeAwaitedClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    const generations = new Set<() => void>();
    entityFilterMock.mockResolvedValue({
      kind: 'live-query',
      revision: parseCacheRevision(REVISION_0),
      reset: true,
      keys: [],
      upserts: [],
      patches: [],
      removed: [],
      retainedKeys: [],
      optimistic: false,
    });
    getGraphqlSoupCacheHostMock.mockReturnValue({
      liveQueries: true,
      currentRevision: async () => REVISION_0,
      entityFilter: entityFilterMock,
      onCacheChanged: () => () => {},
      onCacheGenerationChanged: (callback: () => void) => {
        generations.add(callback);
        return () => generations.delete(callback);
      },
    });
    const [limit, setLimit] = createSignal(2);
    const { query, dispose } = createRoot((dispose) => ({
      query: createSoupLiveQuery(
        () => ({ sortMethod: 'CREATED_AT', limit: limit() }),
        () => ({
          projection: 'channel-list',
          cacheFirstEntities: [
            { entityType: 'CHANNEL', entityId: 'first' },
            { entityType: 'CHANNEL', entityId: 'second' },
          ],
        })
      ),
      dispose,
    }));
    try {
      (await fake.request(0)).next(
        graphqlSoupPage({
          items: [{ ...cached, id: 'first' }],
          next_cursor: 'page-2',
        })
      );
      // The owner hands off as the request changes, before the new chain's
      // first page lands.
      batch(() => {
        for (const changed of generations) changed();
        setLimit(3);
      });
      const newFirst = await fake.request(1);
      // The old chain's cursor is gone with its pages.
      await query.fetchNextPage();
      expect(recorded).toHaveBeenCalledWith('soup-by-id', {
        kind: 'skipped',
        reason: 'no-next-page',
      });
      expect(fake.executions).toHaveLength(2);
      newFirst.next(
        graphqlSoupPage({
          items: [{ ...cached, id: 'first' }],
          next_cursor: 'page-2b',
        })
      );
      const more = query.fetchNextPage();
      expect(fake.executions[2].variables).toEqual({
        input: {
          continuation: {
            cursor: 'page-2b',
            expand: true,
            emailView: undefined,
            sortDirection: undefined,
          },
        },
      });
      fake.executions[2].next(
        graphqlSoupPage({
          items: [{ ...cached, id: 'second' }],
          next_cursor: null,
        })
      );
      await more;
      expect(query.data()?.map(({ id }) => id)).toEqual(['first', 'second']);
      expect(reported).not.toHaveBeenCalled();
    } finally {
      dispose();
      reported.mockRestore();
      recorded.mockRestore();
    }
  });

  it('starts a new cache generation from its own first page, not the old cursor', async () => {
    const fake = makeAwaitedClient();
    getGraphqlSoupClientMock.mockReturnValue(fake.client);
    const generations = new Set<() => void>();
    // The cache holds neither channel, before and after the handoff, so
    // both generations ask the server for the same records.
    entityFilterMock.mockResolvedValue({
      kind: 'live-query',
      revision: parseCacheRevision(REVISION_0),
      reset: true,
      keys: [],
      upserts: [],
      patches: [],
      removed: [],
      retainedKeys: [],
      optimistic: false,
    });
    getGraphqlSoupCacheHostMock.mockReturnValue({
      liveQueries: true,
      currentRevision: async () => REVISION_0,
      entityFilter: entityFilterMock,
      onCacheChanged: () => () => {},
      onCacheGenerationChanged: (callback: () => void) => {
        generations.add(callback);
        return () => generations.delete(callback);
      },
    });
    const { query, dispose } = createRoot((dispose) => ({
      query: createSoupLiveQuery(
        () => ({ sortMethod: 'CREATED_AT', limit: 2 }),
        () => ({
          projection: 'channel-list',
          cacheFirstEntities: [
            { entityType: 'CHANNEL', entityId: 'first' },
            { entityType: 'CHANNEL', entityId: 'second' },
          ],
        })
      ),
      dispose,
    }));
    try {
      const first = await fake.request(0);
      first.next(
        graphqlSoupPage({
          items: [{ ...cached, id: 'first' }],
          next_cursor: 'old-cursor',
        })
      );
      for (const changed of generations) changed();
      // Only the first page is read again: the old chain's cursor is not
      // re-sent, and no next page continues it.
      const again = await fake.request(1);
      expect(again.variables).toEqual(first.variables);
      await query.fetchNextPage();
      expect(fake.executions).toHaveLength(2);
      again.next(
        graphqlSoupPage({
          items: [{ ...cached, id: 'first' }],
          next_cursor: 'new-cursor',
        })
      );
      const more = query.fetchNextPage();
      expect(fake.executions.map(({ variables }) => variables)).toEqual([
        first.variables,
        first.variables,
        {
          input: {
            continuation: {
              cursor: 'new-cursor',
              expand: true,
              emailView: undefined,
              sortDirection: undefined,
            },
          },
        },
      ]);
      fake.executions[2].next(
        graphqlSoupPage({
          items: [{ ...cached, id: 'second' }],
          next_cursor: null,
        })
      );
      await more;
      expect(query.data()?.map(({ id }) => id)).toEqual(['first', 'second']);
    } finally {
      dispose();
    }
  });
});
