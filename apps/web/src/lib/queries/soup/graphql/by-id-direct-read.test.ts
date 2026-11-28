// A by-ID read that went direct, meeting the cache that answers after it:
// owner replacement, cache-owned field writes, older hosts and refreshes.
import { fireAndForget } from '@core/util/fireAndForget';
import { type Span, Telemetry } from '@macro-inc/observability';
import type {
  Client,
  CombinedError,
  GraphQLRequest,
  Operation,
  OperationContext,
  OperationResult,
} from '@urql/core';
import type { DocumentNode } from 'graphql';
import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import { makeSubject, onEnd, pipe } from 'wonka';
import {
  type EntityFilterCacheArgs,
  parseCacheRevision,
} from '../../../graphql-cache/protocol';

const getGraphqlSoupClientMock = vi.hoisted(() => vi.fn());
const getGraphqlSoupNetworkClientMock = vi.hoisted(() => vi.fn());
const getGraphqlSoupCacheHostMock = vi.hoisted(() => vi.fn());
const readRecordsByKeysMock = vi.hoisted(() => vi.fn());
const REVISION_0 = '0';
const REVISION_1 = '1';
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

import type { CacheHost } from '../../../graphql-cache/host/types';
import { TRACE_PARENT_CONTEXT_KEY } from '../../../urql-solid/trace-parent-exchange';
import { CACHE_READ_DEADLINE_MS } from '../../cache-read';
import { createSoupLiveQuery } from './create-soup-live-query';

type FakeExecution = {
  document: DocumentNode;
  context: Partial<OperationContext>;
  variables: Record<string, unknown>;
  /** The observer unsubscribed: the request was dropped or replaced. */
  ended: boolean;
  fail(error: CombinedError): void;
  /** A page from the fetch-only client, which carries no cache metadata. */
  nextFromNetwork(data: unknown): void;
  next(
    data: unknown,
    metadata?: {
      source: 'live-network' | 'normalized-cache-hit' | 'affected-cache-reread';
      revision?: string;
      persistence?: Promise<string | undefined>;
    },
    error?: CombinedError
  ): void;
};

type SoupPageFixture = {
  items: unknown[];
  next_cursor: string | null;
};

function graphqlSoupPage(page: SoupPageFixture) {
  return {
    user: {
      soup: {
        items: page.items.map((item) => ({
          __typename: 'GraphqlSoupDocument',
          createdAt: '2026-01-01T00:00:00Z',
          updatedAt: '2026-01-01T00:00:00Z',
          ...(item as object),
        })),
        nextCursor: page.next_cursor,
      },
    },
  };
}

function makeFakeClient(onExecute?: (execution: FakeExecution) => void): {
  client: Client;
  executions: FakeExecution[];
} {
  const executions: FakeExecution[] = [];
  const execute = (
    _request: GraphQLRequest<unknown, Record<string, unknown>>,
    context: Partial<OperationContext>
  ) => {
    const subject =
      makeSubject<OperationResult<unknown, Record<string, unknown>>>();
    const operation = {
      kind: 'query',
      context,
    } as Operation<unknown, Record<string, unknown>>;
    const execution: FakeExecution = {
      document: _request.query,
      context,
      variables: _request.variables,
      ended: false,
      fail: (error) =>
        subject.next({ operation, error, stale: false, hasNext: false }),
      nextFromNetwork: (data) =>
        subject.next({
          operation,
          data,
          stale: false,
          hasNext: false,
        } as OperationResult<unknown, Record<string, unknown>>),
      next: (
        data,
        metadata = { source: 'live-network', revision: REVISION_1 },
        error
      ) =>
        subject.next({
          operation,
          data,
          error,
          extensions: { __macroNormalizedCache: metadata },
          stale: false,
          hasNext: false,
        } as OperationResult<unknown, Record<string, unknown>>),
    };
    executions.push(execution);
    onExecute?.(execution);
    return pipe(
      subject.source,
      onEnd(() => {
        execution.ended = true;
      })
    );
  };

  return {
    executions,
    client: {
      executeQuery: execute,
    } as unknown as Client,
  };
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: Error) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

const cached = {
  __typename: 'GraphqlSoupChannel',
  id: 'cached',
  channelName: 'old cache',
  createdAt: '2026-01-01T00:00:00Z',
  updatedAt: '2026-01-01T00:00:00Z',
};
const newer = {
  ...cached,
  channelName: 'server name',
  updatedAt: '2026-01-02T00:00:00Z',
};
const cacheKey = 'GraphqlSoupChannel:cached';
const directOnly = { ...newer, id: 'direct-only' };
function mountById(filter: (args: EntityFilterCacheArgs) => Promise<unknown>) {
  const network = makeFakeClient();
  const wrapped = makeFakeClient();
  const generations = new Set<() => void>();
  const revisions = new Set<(revision: string) => void>();
  getGraphqlSoupNetworkClientMock.mockReturnValue(network.client);
  getGraphqlSoupClientMock.mockReturnValue(wrapped.client);
  const host = {
    liveQueries: true,
    currentRevision: async () => REVISION_0,
    entityFilter: (args: EntityFilterCacheArgs) =>
      args.liveQuery?.release
        ? Promise.resolve({ kind: 'unsupported' })
        : filter(args),
    onCacheChanged: (cb: (rev: string) => void) => {
      revisions.add(cb);
      return () => revisions.delete(cb);
    },
    onCacheGenerationChanged: (cb: () => void) => {
      generations.add(cb);
      return () => generations.delete(cb);
    },
  };
  const [activeHost, setHost] = createSignal<
    Pick<CacheHost, 'liveQueries'> | undefined
  >(host);
  getGraphqlSoupCacheHostMock.mockImplementation(activeHost);
  const mounted = createRoot((dispose) => ({
    dispose,
    query: createSoupLiveQuery(
      () => ({ sortMethod: 'CREATED_AT', limit: 2 }),
      () => ({
        projection: 'channel-list',
        cacheFirstEntities: [
          { entityType: 'CHANNEL', entityId: 'cached' },
          { entityType: 'CHANNEL', entityId: 'direct-only' },
        ],
      })
    ),
  }));
  return {
    ...mounted,
    network,
    wrapped,
    generations,
    revisions,
    dropHost: () => setHost(undefined),
  };
}
function liveAnswer(
  args: EntityFilterCacheArgs,
  record = cached,
  revision = REVISION_0
) {
  const baseline = (args.baseline ?? []).map(({ key }: { key: string }) => key);
  return {
    kind: 'live-query',
    revision: parseCacheRevision(revision),
    reset: true,
    keys: [...new Set([cacheKey, ...baseline])],
    upserts: [{ recordKey: cacheKey, record }],
    patches: [],
    removed: [],
    retainedKeys: baseline,
    optimistic: false,
  };
}
describe('a by-ID read that went direct', () => {
  it('sends its requests in its own trace and leaves them out of mutation revalidation', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const read = mountById(() => new Promise(() => {}));
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      const [request] = read.network.executions;
      expect(request.context.skipNetworkRevalidation).toBe(true);
      expect(request.context[TRACE_PARENT_CONTEXT_KEY]).toBeDefined();
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('ends its span with its outcome once it lands', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const attributes: Record<string, unknown> = {};
    const ended: Record<string, unknown>[] = [];
    const directSpan = {
      setAttr: (name: string, value: unknown) => {
        attributes[name] = value;
      },
      event: () => {},
      run: <T>(work: () => T) => work(),
      end: () => ended.push({ ...attributes }),
    } as unknown as Span;
    const span = Telemetry.span.bind(Telemetry);
    const spans = vi
      .spyOn(Telemetry, 'span')
      .mockImplementation(((name: string, ...rest: never[]) =>
        name === 'cache_read.direct'
          ? directSpan
          : (span as (...args: unknown[]) => unknown)(
              name,
              ...rest
            )) as typeof Telemetry.span);
    const read = mountById(() => new Promise(() => {}));
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      const [request] = read.network.executions;
      expect(request.context[TRACE_PARENT_CONTEXT_KEY]).toBe(directSpan);
      expect(ended).toEqual([]);
      request.nextFromNetwork(
        graphqlSoupPage({ items: [newer], next_cursor: null })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(ended).toEqual([
        expect.objectContaining({
          'cache_read.surface': 'soup-by-id',
          'cache_read.direct_outcome': 'landed',
        }),
      ]);
    } finally {
      read.dispose();
      spans.mockRestore();
      vi.useRealTimers();
    }
  });

  it('keeps the direct request alive when its host disappears', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const first = deferred<void>();
    const read = mountById(async (args) => {
      await first.promise;
      return liveAnswer(args);
    });
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.dropHost();
      await vi.advanceTimersByTimeAsync(0);
      const [request] = read.network.executions;
      expect(request.ended).toBe(false);
      expect(read.wrapped.executions).toHaveLength(0);
      request.nextFromNetwork(
        graphqlSoupPage({ items: [newer], next_cursor: null })
      );
      expect(read.query.data()?.[0]).toMatchObject({
        channelName: 'server name',
      });
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('keeps its records through an owner replacement whose cache is older', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const first = deferred<void>();
    const read = mountById(async (args) => {
      await first.promise;
      return liveAnswer(args);
    });
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
      );
      first.resolve();
      await vi.advanceTimersByTimeAsync(0);
      expect(read.query.data()?.map(({ id }) => id)).toEqual([
        'cached',
        'direct-only',
      ]);
      for (const cb of [...read.generations])
        if (read.generations.has(cb)) cb();
      await vi.advanceTimersByTimeAsync(0);
      expect(
        read.query.data()?.find(({ id }) => id === 'cached')
      ).toMatchObject({ channelName: 'server name' });
      expect(read.query.hasPageData()).toBe(true);
      expect(read.query.data()?.map(({ id }) => id)).toEqual([
        'cached',
        'direct-only',
      ]);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('shows an unread edge the cache writes after the direct read landed', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const first = deferred<void>();
    let notify = false;
    const read = mountById(async (args) => {
      await first.promise;
      return notify
        ? {
            ...liveAnswer(args, cached, REVISION_1),
            reset: false,
            keys: undefined,
            upserts: [],
            patches: [
              {
                recordKey: cacheKey,
                fields: [
                  {
                    path: ['unreadNotifications'],
                    value: [{ id: 'new-notification' }],
                  },
                ],
              },
            ],
          }
        : liveAnswer(args);
    });
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({
          items: [{ ...newer, unreadNotifications: [] }],
          next_cursor: null,
        })
      );
      first.resolve();
      await vi.advanceTimersByTimeAsync(0);
      notify = true;
      for (const cb of [...read.revisions]) cb(REVISION_1);
      await vi.advanceTimersByTimeAsync(0);
      expect(
        read.query.data()?.find((row) => row.id === 'cached')
      ).toMatchObject({
        channelName: 'server name',
        unreadNotifications: [{ id: 'new-notification' }],
      });
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('keeps newer server fields when an older host answers without live queries', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const first = deferred<void>();
    readRecordsByKeysMock.mockResolvedValue({
      revision: REVISION_0,
      records: [{ recordKey: cacheKey, record: cached }],
    });
    const read = mountById(async (args) => {
      await first.promise;
      if (args.liveQuery) throw new Error('unknown field liveQuery');
      return {
        kind: 'reconciled',
        revision: REVISION_0,
        keys: [cacheKey],
        retainedKeys: [],
        optimistic: false,
      };
    });
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [newer], next_cursor: null })
      );
      first.resolve();
      await vi.advanceTimersByTimeAsync(0);
      expect(
        read.query.data()?.find((row) => row.id === 'cached')
      ).toMatchObject({ channelName: 'server name' });
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('starts a missing-ID chain from its first page after a reset', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const read = mountById(async () => ({
      kind: 'live-query',
      revision: parseCacheRevision(REVISION_0),
      reset: true,
      keys: [],
      upserts: [],
      patches: [],
      removed: [],
      retainedKeys: [],
      optimistic: false,
    }));
    try {
      await vi.advanceTimersByTimeAsync(0);
      const first = read.wrapped.executions[0];
      first.nextFromNetwork(
        graphqlSoupPage({ items: [cached], next_cursor: 'old-cursor' })
      );
      const paging = read.query.fetchNextPage();
      read.wrapped.executions[1].nextFromNetwork(
        graphqlSoupPage({ items: [directOnly], next_cursor: null })
      );
      await paging;
      for (const cb of [...read.generations])
        if (read.generations.has(cb)) cb();
      await vi.advanceTimersByTimeAsync(0);
      expect(
        read.wrapped.executions.slice(2).map(({ variables }) => variables)
      ).toEqual([first.variables]);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('starts from the first page when refreshed on both sides of an owner replacement', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const second = deferred<void>();
    let afterHandoff = false;
    const read = mountById(async () => {
      if (afterHandoff) await second.promise;
      return {
        kind: 'live-query',
        revision: parseCacheRevision(REVISION_0),
        reset: true,
        keys: [cacheKey, 'GraphqlSoupChannel:direct-only'],
        upserts: [
          { recordKey: cacheKey, record: cached },
          { recordKey: 'GraphqlSoupChannel:direct-only', record: directOnly },
        ],
        patches: [],
        removed: [],
        retainedKeys: [],
        optimistic: false,
      };
    });
    try {
      await vi.advanceTimersByTimeAsync(0);
      const refreshing = read.query.refresh();
      read.wrapped.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [cached], next_cursor: 'old-cursor' })
      );
      await refreshing;
      const paging = read.query.fetchNextPage();
      read.wrapped.executions[1].nextFromNetwork(
        graphqlSoupPage({ items: [directOnly], next_cursor: null })
      );
      await paging;
      afterHandoff = true;
      for (const cb of [...read.generations])
        if (read.generations.has(cb)) cb();
      const attemptsBefore = read.wrapped.executions.length;
      const refresh = read.query.refresh();
      fireAndForget(refresh, 'test');
      expect(
        read.wrapped.executions
          .slice(attemptsBefore)
          .map(({ variables }) => variables)
      ).toEqual([
        {
          input: {
            initial: { sortMethod: 'CREATED_AT', limit: 2, expand: true },
          },
        },
      ]);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });
});
