// A by-ID read that went direct, meeting the cache that answers after it:
// owner replacement, cache-owned field writes, older hosts and refreshes.
import { fireAndForget } from '@core/util/fireAndForget';
import {
  type Span,
  Telemetry,
  type TraceContext,
} from '@macro-inc/observability';
import {
  type Client,
  CombinedError,
  type GraphQLRequest,
  type Operation,
  type OperationContext,
  type OperationResult,
} from '@urql/core';
import type { DocumentNode } from 'graphql';
import { createEffect, createRoot, createSignal } from 'solid-js';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { makeSubject, onEnd, pipe } from 'wonka';
import {
  type EntityFilterCacheArgs,
  type LiveQueryUpdate,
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

import { queryClient } from '@queries/client';
import type { CacheHost } from '../../../graphql-cache/host/types';
import { TRACE_PARENT_CONTEXT_KEY } from '../../../urql-solid/trace-parent-exchange';
import {
  queryAccountSessionPending,
  resetQueryAccountSession,
} from '../../auth/account-scope';
import { authKeys } from '../../auth/keys';
import { CACHE_READ_DEADLINE_MS, cacheReadSummary } from '../../cache-read';
import { CATCH_UP_DEADLINE_MS } from './create-by-id-read';
import { createSoupLiveQuery } from './create-soup-live-query';
import { buildGraphqlEntitiesSoupInput } from './entity-input';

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
    const run = vi.fn(<T>(work: () => T) => work());
    const directSpan = {
      setAttr: (name: string, value: unknown) => {
        attributes[name] = value;
      },
      event: () => {},
      run,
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
      const trace: TraceContext = request.context[TRACE_PARENT_CONTEXT_KEY];
      trace.run(() => 'sent');
      expect(run).toHaveBeenCalledOnce();
      expect(ended).toEqual([]);
      request.nextFromNetwork(
        graphqlSoupPage({ items: [newer], next_cursor: null })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(ended).toEqual([
        expect.objectContaining({
          'cache_read.surface': 'soup-by-id',
          'cache_read.direct_outcome': 'landed',
          'cache_read.waited_ms': CACHE_READ_DEADLINE_MS,
          'cache_read.elapsed_ms': CACHE_READ_DEADLINE_MS,
        }),
      ]);
      // A refresh after the read ended starts its own trace.
      expect(trace.run(() => 'refreshed')).toBe('refreshed');
      expect(run).toHaveBeenCalledOnce();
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

describe('a landed direct read whose records the cache lacks', () => {
  const directKey = 'GraphqlSoupChannel:direct-only';
  // The cache holds exactly `keys`; a baseline record it lacks is no match.
  const holding = (keys: readonly string[], revision = REVISION_0) => ({
    kind: 'live-query',
    revision: parseCacheRevision(revision),
    reset: true,
    keys: [...keys],
    upserts: keys.map((recordKey) => ({
      recordKey,
      record: recordKey === cacheKey ? cached : directOnly,
    })),
    patches: [],
    removed: [],
    retainedKeys: [],
    optimistic: false,
  });
  const changeCache = async (read: ReturnType<typeof mountById>) => {
    for (const cb of [...read.revisions]) cb(REVISION_1);
    await vi.advanceTimersByTimeAsync(0);
  };
  const changeOwner = async (read: ReturnType<typeof mountById>) => {
    for (const changed of [...read.generations])
      if (read.generations.has(changed)) changed();
    await vi.advanceTimersByTimeAsync(0);
  };
  async function landWithCacheHolding(held: {
    keys: readonly string[];
    revision?: string;
  }) {
    const first = deferred<void>();
    const read = mountById(async () => {
      await first.promise;
      return holding(held.keys, held.revision);
    });
    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
    read.network.executions[0].nextFromNetwork(
      graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
    );
    first.resolve();
    await vi.advanceTimersByTimeAsync(0);
    return read;
  }

  it('reads them through the cache once, in the direct read trace, until the cache keeps them', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const recorded = vi.spyOn(cacheReadSummary, 'record');
    const held: { keys: readonly string[]; revision?: string } = {
      keys: [cacheKey],
    };
    const read = await landWithCacheHolding(held);
    try {
      expect(read.query.data()?.map(({ id }) => id)).toEqual([
        'cached',
        'direct-only',
      ]);
      // Its writes don't reach a record the cache lacks.
      expect(read.query.cacheMaintained()).toBe(false);
      expect(read.wrapped.executions).toHaveLength(1);
      const [catchUp] = read.wrapped.executions;
      expect(catchUp.variables).toMatchObject({
        input: {
          initial: {
            limit: 2,
            filters: buildGraphqlEntitiesSoupInput([
              { entityType: 'CHANNEL', entityId: 'direct-only' },
            ])?.initial?.filters,
          },
        },
      });
      expect(catchUp.context.requestPolicy).toBe('network-only');
      expect(catchUp.context[TRACE_PARENT_CONTEXT_KEY]).toBeDefined();
      expect(recorded).toHaveBeenCalledWith('soup-by-id', {
        kind: 'catch-up',
        event: 'started',
      });

      // The cache answering again before the read lands reads nothing more.
      await changeCache(read);
      expect(read.wrapped.executions).toHaveLength(1);

      catchUp.next(graphqlSoupPage({ items: [directOnly], next_cursor: null }));
      held.keys = [cacheKey, directKey];
      held.revision = REVISION_1;
      await changeCache(read);
      expect(recorded).toHaveBeenCalledWith('soup-by-id', {
        kind: 'catch-up',
        event: 'landed',
      });
      expect(read.query.cacheMaintained()).toBe(true);
      expect(read.query.data()?.map(({ id }) => id)).toEqual([
        'cached',
        'direct-only',
      ]);
      expect(read.wrapped.executions).toHaveLength(1);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('drops its catch-up without a failure when the cache resets or the read ends', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const recorded = vi.spyOn(cacheReadSummary, 'record');
    const read = await landWithCacheHolding({ keys: [cacheKey] });
    let disposed = false;
    try {
      const [first] = read.wrapped.executions;
      await changeOwner(read);
      expect(first.ended).toBe(true);
      // The new owner still lacks the record: a new round reads it.
      expect(read.wrapped.executions).toHaveLength(2);
      const second = read.wrapped.executions[1];
      expect(second.ended).toBe(false);
      read.dispose();
      disposed = true;
      expect(second.ended).toBe(true);
      await vi.advanceTimersByTimeAsync(0);
      expect(recorded).not.toHaveBeenCalledWith('soup-by-id', {
        kind: 'catch-up',
        event: 'failed',
      });
    } finally {
      if (!disposed) read.dispose();
      vi.useRealTimers();
    }
  });

  it('asks once a round for a record whose catch-up failed, and stays unmaintained', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const recorded = vi.spyOn(cacheReadSummary, 'record');
    const read = await landWithCacheHolding({ keys: [cacheKey] });
    try {
      read.wrapped.executions[0].fail(
        new CombinedError({ networkError: new Error('offline') })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(recorded).toHaveBeenCalledWith('soup-by-id', {
        kind: 'catch-up',
        event: 'failed',
      });
      await changeCache(read);
      expect(read.wrapped.executions).toHaveLength(1);
      expect(read.query.cacheMaintained()).toBe(false);
      expect(read.query.data()?.map(({ id }) => id)).toEqual([
        'cached',
        'direct-only',
      ]);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('keeps them on an older host that answers without live queries', async () => {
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
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
      );
      first.resolve();
      await vi.advanceTimersByTimeAsync(0);
      expect(read.query.data()?.map(({ id }) => id)).toEqual([
        'cached',
        'direct-only',
      ]);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('reads a record the cache holds no row for, and shows its direct copy until then', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const first = deferred<void>();
    // `direct-only` is in the cache's keys as a baseline record it can't
    // select, so the cache has no row for it.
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
      expect(read.query.cacheMaintained()).toBe(false);
      expect(read.wrapped.executions).toHaveLength(1);
      expect(read.wrapped.executions[0].variables).toMatchObject({
        input: {
          initial: {
            filters: buildGraphqlEntitiesSoupInput([
              { entityType: 'CHANNEL', entityId: 'direct-only' },
            ])?.initial?.filters,
          },
        },
      });
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('drops a record the cache showed and then removed', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const held: { keys: readonly string[]; revision?: string } = {
      keys: [cacheKey, directKey],
    };
    const first = deferred<void>();
    const read = mountById(async () => {
      await first.promise;
      return holding(held.keys, held.revision);
    });
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
      );
      first.resolve();
      await vi.advanceTimersByTimeAsync(0);
      expect(read.query.cacheMaintained()).toBe(true);
      // Deleted, or no longer a match: the direct copy is not lacking.
      held.keys = [cacheKey];
      held.revision = REVISION_1;
      await changeCache(read);
      expect(read.query.data()?.map(({ id }) => id)).toEqual(['cached']);
      expect(read.query.cacheMaintained()).toBe(true);
      expect(read.wrapped.executions).toHaveLength(0);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('drops a record its catch-up finds the server no longer has, in every later round', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const read = await landWithCacheHolding({ keys: [cacheKey] });
    try {
      // Deleted after the direct read, or no longer the viewer's.
      read.wrapped.executions[0].next(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(read.query.data()?.map(({ id }) => id)).toEqual(['cached']);
      expect(read.query.cacheMaintained()).toBe(true);
      await changeOwner(read);
      expect(read.query.data()?.map(({ id }) => id)).toEqual(['cached']);
      expect(read.wrapped.executions).toHaveLength(1);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('keeps a record a catch-up stopped before, at its page limit', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const read = await landWithCacheHolding({ keys: [cacheKey] });
    try {
      // A server whose pages hold fewer records than asked for.
      read.wrapped.executions[0].next(
        graphqlSoupPage({ items: [], next_cursor: 'more' })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(read.wrapped.executions).toHaveLength(1);
      expect(read.query.data()?.map(({ id }) => id)).toEqual([
        'cached',
        'direct-only',
      ]);
      expect(read.query.cacheMaintained()).toBe(false);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('reads them only once the tab shows again', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const visibility = vi
      .spyOn(document, 'visibilityState', 'get')
      .mockReturnValue('visible');
    const show = (state: DocumentVisibilityState) => {
      visibility.mockReturnValue(state);
      document.dispatchEvent(new Event('visibilitychange'));
    };
    const first = deferred<void>();
    const read = mountById(async () => {
      await first.promise;
      return holding([cacheKey]);
    });
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      show('hidden');
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
      );
      first.resolve();
      await vi.advanceTimersByTimeAsync(0);
      // Every open tab shares one cache engine.
      expect(read.wrapped.executions).toHaveLength(0);
      show('visible');
      await vi.advanceTimersByTimeAsync(0);
      expect(read.wrapped.executions).toHaveLength(1);
    } finally {
      read.dispose();
      visibility.mockRestore();
      vi.useRealTimers();
    }
  });

  it('waits for the new owner to answer before reading them again', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    let answer = deferred<void>();
    const first = answer;
    const read = mountById(async () => {
      await answer.promise;
      return holding([cacheKey]);
    });
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
      );
      first.resolve();
      await vi.advanceTimersByTimeAsync(0);
      expect(read.wrapped.executions).toHaveLength(1);
      answer = deferred<void>();
      await changeOwner(read);
      expect(read.query.cacheStatus()).toBe('loading');
      // The retiring owner's answer says nothing of the new one.
      expect(read.wrapped.executions).toHaveLength(1);
      expect(read.query.cacheMaintained()).toBe(false);
      expect(read.query.data()?.map(({ id }) => id)).toEqual([
        'cached',
        'direct-only',
      ]);
      answer.resolve();
      await vi.advanceTimersByTimeAsync(0);
      expect(read.wrapped.executions).toHaveLength(2);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('fails a catch-up the cache did not write', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const recorded = vi.spyOn(cacheReadSummary, 'record');
    recorded.mockClear();
    const read = await landWithCacheHolding({ keys: [cacheKey] });
    try {
      read.wrapped.executions[0].next(
        graphqlSoupPage({ items: [directOnly], next_cursor: null }),
        { source: 'live-network', persistence: Promise.resolve(undefined) }
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(recorded).toHaveBeenCalledWith('soup-by-id', {
        kind: 'catch-up',
        event: 'failed',
      });
      expect(recorded).not.toHaveBeenCalledWith('soup-by-id', {
        kind: 'catch-up',
        event: 'landed',
      });
      expect(read.query.cacheMaintained()).toBe(false);
    } finally {
      read.dispose();
      recorded.mockRestore();
      vi.useRealTimers();
    }
  });

  it('fails a catch-up that outlasts its deadline', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const recorded = vi.spyOn(cacheReadSummary, 'record');
    recorded.mockClear();
    const read = await landWithCacheHolding({ keys: [cacheKey] });
    try {
      const [catchUp] = read.wrapped.executions;
      await vi.advanceTimersByTimeAsync(CATCH_UP_DEADLINE_MS - 1);
      expect(catchUp.ended).toBe(false);
      await vi.advanceTimersByTimeAsync(1);
      expect(catchUp.ended).toBe(true);
      expect(recorded).toHaveBeenCalledWith('soup-by-id', {
        kind: 'catch-up',
        event: 'failed',
      });
      expect(read.query.cacheMaintained()).toBe(false);
    } finally {
      read.dispose();
      recorded.mockRestore();
      vi.useRealTimers();
    }
  });
});

describe('a by-ID read whose cache owner changes under it', () => {
  it('reads through the cache path once the cache and then the direct read fail', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const first = deferred<void>();
    const read = mountById(async (args) => {
      await first.promise;
      return liveAnswer(args);
    });
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      first.reject(new Error('cache owner request timed out'));
      await vi.advanceTimersByTimeAsync(0);
      // The direct read in flight outranks the cache's failure.
      expect(read.wrapped.executions).toHaveLength(0);
      read.network.executions[0].fail(
        new CombinedError({ networkError: new Error('direct read failed') })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(read.wrapped.executions).toHaveLength(1);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('keeps a record the replacement cache lacks', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const first = deferred<void>();
    const read = mountById(async (args) => {
      await first.promise;
      // The engine counts a record it does not hold as a non-match.
      return { ...liveAnswer(args), keys: [cacheKey], retainedKeys: [] };
    });
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
      );
      for (const changed of [...read.generations])
        if (read.generations.has(changed)) changed();
      first.resolve();
      await vi.advanceTimersByTimeAsync(0);
      expect(read.query.data()?.map(({ id }) => id)).toEqual([
        'cached',
        'direct-only',
      ]);
      expect(
        read.query.data()?.find(({ id }) => id === 'cached')
      ).toMatchObject({ channelName: 'server name' });
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  const everyRecord = () => ({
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
  });
  const fullyCached = () => mountById(async () => everyRecord());
  const changeOwner = async (read: ReturnType<typeof mountById>) => {
    for (const changed of [...read.generations])
      if (read.generations.has(changed)) changed();
    await vi.advanceTimersByTimeAsync(0);
  };

  it('asks for nothing again when the replacement cache holds what the old chain read', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    let replaced = false;
    let answered = false;
    const read = mountById(async () => {
      if (replaced) return everyRecord();
      // The old owner answers once, holding none of the records, then
      // refuses reads while it hands off.
      if (answered) throw new Error('owner handoff blocked');
      answered = true;
      return { ...everyRecord(), keys: [], upserts: [] };
    });
    try {
      await vi.advanceTimersByTimeAsync(0);
      expect(read.wrapped.executions).toHaveLength(1);
      read.wrapped.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [cached, directOnly], next_cursor: null })
      );
      await vi.advanceTimersByTimeAsync(0);
      replaced = true;
      await changeOwner(read);
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS * 5);
      // The reset reached this read before the cache dropped its old answer,
      // which said nothing of the new generation.
      expect(read.wrapped.executions).toHaveLength(1);
      expect(read.network.executions).toHaveLength(0);
      expect(read.query.data()?.map(({ id }) => id)).toEqual([
        'cached',
        'direct-only',
      ]);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('reads again in the new generation when an owner change cancels an explicit refresh', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const read = fullyCached();
    try {
      await vi.advanceTimersByTimeAsync(0);
      let settled = false;
      fireAndForget(
        (async () => {
          await read.query.refresh();
          settled = true;
        })(),
        'test'
      );
      const [refresh] = read.wrapped.executions;
      expect(refresh.ended).toBe(false);
      await changeOwner(read);
      expect(refresh.ended).toBe(true);
      expect(read.query.data()?.map(({ id }) => id)).toEqual([
        'cached',
        'direct-only',
      ]);
      // A caller waiting for the server (a deletion guard) still waits.
      expect(settled).toBe(false);
      const retry = read.wrapped.executions.at(-1);
      expect(retry).not.toBe(refresh);
      expect(retry?.ended).toBe(false);
      retry?.next(
        graphqlSoupPage({ items: [cached, directOnly], next_cursor: null })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(settled).toBe(true);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('reads again in the new generation when an owner change cancels a refresh of a mounted chain', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    // The cache lacks `direct-only`, so a chain reads it.
    const read = mountById(async (args) => ({
      ...liveAnswer(args),
      keys: [cacheKey],
      retainedKeys: [],
    }));
    try {
      await vi.advanceTimersByTimeAsync(0);
      read.wrapped.executions[0].next(
        graphqlSoupPage({ items: [directOnly], next_cursor: null })
      );
      await vi.advanceTimersByTimeAsync(0);
      let settled = false;
      fireAndForget(
        (async () => {
          await read.query.refresh();
          settled = true;
        })(),
        'test'
      );
      const refresh = read.wrapped.executions.at(-1);
      expect(refresh?.ended).toBe(false);
      await changeOwner(read);
      expect(refresh?.ended).toBe(true);
      // A caller waiting for the server (a deletion guard) still waits.
      expect(settled).toBe(false);
      const retry = read.wrapped.executions.at(-1);
      expect(retry).not.toBe(refresh);
      expect(retry?.ended).toBe(false);
      retry?.next(graphqlSoupPage({ items: [directOnly], next_cursor: null }));
      await vi.advanceTimersByTimeAsync(0);
      expect(settled).toBe(true);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('fails an explicit refresh that owner changes keep cancelling', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const read = fullyCached();
    try {
      await vi.advanceTimersByTimeAsync(0);
      const failed = expect(read.query.refresh()).rejects.toThrow(
        'kept being replaced'
      );
      for (let change = 0; change < 3; change += 1) await changeOwner(read);
      await failed;
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });
});

describe('a by-ID read while the cache has not resolved its input', () => {
  const entityFilterMock = vi.fn();
  beforeEach(() => {
    queryClient.clear();
    vi.clearAllMocks();
    mapSoupPageToEntityListMock.mockImplementation((page) => page.items);
    getGraphqlSoupCacheHostMock.mockReturnValue(undefined);
  });

  const cached = {
    __typename: 'GraphqlSoupChannel' as const,
    id: 'cached',
    createdAt: '2026-01-01T00:00:00Z',
    updatedAt: '2026-01-01T00:00:00Z',
  };
  // The cache holds one channel and keeps the server rows it was sent.
  const cachedAnswer = (baseline: string[]): LiveQueryUpdate => ({
    kind: 'live-query',
    revision: parseCacheRevision(REVISION_0),
    reset: true,
    keys: [...new Set(['GraphqlSoupChannel:cached', ...baseline])],
    upserts: [{ recordKey: 'GraphqlSoupChannel:cached', record: cached }],
    patches: [],
    removed: [],
    retainedKeys: baseline,
    optimistic: false,
  });
  const channelIds = ['cached', 'first', 'second'];
  const serverPage = graphqlSoupPage({
    items: channelIds.map((id) => ({ ...cached, id })),
    next_cursor: null,
  });

  /** Mounts the channels-by-ID read over a cache host whose answer waits. */
  function mountChannelsById() {
    const cachedClient = makeFakeClient();
    const network = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(cachedClient.client);
    getGraphqlSoupNetworkClientMock.mockReturnValue(network.client);
    const answer = deferred<void>();
    entityFilterMock.mockImplementation(async (args) => {
      if (args.liveQuery?.release) return { kind: 'unsupported' };
      await answer.promise;
      return cachedAnswer(args.baseline.map(({ key }: { key: string }) => key));
    });
    getGraphqlSoupCacheHostMock.mockReturnValue({
      liveQueries: true,
      currentRevision: async () => REVISION_0,
      entityFilter: entityFilterMock,
      onCacheChanged: () => () => {},
      onCacheGenerationChanged: () => () => {},
    });
    const { query, dispose } = createRoot((dispose) => ({
      query: createSoupLiveQuery(
        () => ({ sortMethod: 'CREATED_AT', limit: 3 }),
        () => ({
          projection: 'channel-list',
          cacheFirstEntities: channelIds.map((entityId) => ({
            entityType: 'CHANNEL' as const,
            entityId,
          })),
        })
      ),
      dispose,
    }));
    return { query, dispose, answer, cachedClient, network };
  }

  const directRequest = {
    input: {
      initial: { sortMethod: 'CREATED_AT', limit: 3, expand: true },
    },
  };

  it('reads the server directly after a second of visible time, beside the cache', async () => {
    vi.useFakeTimers({
      toFake: ['setTimeout', 'clearTimeout', 'performance'],
    });
    const recorded = vi.spyOn(cacheReadSummary, 'record');
    const read = mountChannelsById();
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS - 1);
      expect(read.network.executions).toHaveLength(0);
      expect(read.cachedClient.executions).toHaveLength(0);
      await vi.advanceTimersByTimeAsync(1);
      expect(read.network.executions).toHaveLength(1);
      const [direct] = read.network.executions;
      // The whole request, which already selects the channels by ID; the
      // fetch-only client bypasses the cache worker and admits nothing.
      expect(direct.variables).toEqual(directRequest);
      expect(direct.context.requestPolicy).toBe('network-only');
      expect(recorded).toHaveBeenCalledWith('soup-by-id', {
        kind: 'direct',
        event: 'started',
      });

      direct.nextFromNetwork(serverPage);
      expect(read.query.data()?.map(({ id }) => id)).toEqual(channelIds);
      expect(recorded).toHaveBeenCalledWith('soup-by-id', {
        kind: 'ready',
        source: 'direct',
        waitedMs: CACHE_READ_DEADLINE_MS,
        elapsedMs: CACHE_READ_DEADLINE_MS,
      });

      // The cache answering later neither restarts the read nor drops rows.
      // It holds no row for `first` and `second`, so it reads them itself.
      read.answer.resolve();
      await vi.advanceTimersByTimeAsync(10_000);
      expect(read.network.executions).toHaveLength(1);
      expect(direct.ended).toBe(false);
      expect(read.query.data()?.map(({ id }) => id)).toEqual(channelIds);
      expect(read.cachedClient.executions).toHaveLength(1);
      const catchUp = JSON.stringify(read.cachedClient.executions[0].variables);
      expect(catchUp).toContain('"channelId":"first"');
      expect(catchUp).toContain('"channelId":"second"');
      expect(catchUp).not.toContain('"channelId":"cached"');
    } finally {
      read.dispose();
      recorded.mockRestore();
      vi.useRealTimers();
    }
  });

  it('drops the direct read when the cache answers first', async () => {
    vi.useFakeTimers({
      toFake: ['setTimeout', 'clearTimeout', 'performance'],
    });
    const recorded = vi.spyOn(cacheReadSummary, 'record');
    const read = mountChannelsById();
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      const [direct] = read.network.executions;
      read.answer.resolve();
      await vi.advanceTimersByTimeAsync(0);
      expect(read.cachedClient.executions).toHaveLength(1);
      expect(direct.ended).toBe(true);
      expect(recorded).toHaveBeenCalledWith('soup-by-id', {
        kind: 'direct',
        event: 'cache-won',
      });
      expect(recorded).toHaveBeenCalledWith('soup-by-id', {
        kind: 'ready',
        source: 'cache',
        waitedMs: CACHE_READ_DEADLINE_MS,
        elapsedMs: CACHE_READ_DEADLINE_MS,
      });
      // Only the records the cache lacks go to the server.
      const lookup = JSON.stringify(read.cachedClient.executions[0].variables);
      expect(lookup).toContain('"channelId":"first"');
      expect(lookup).not.toContain('"channelId":"cached"');
    } finally {
      read.dispose();
      recorded.mockRestore();
      vi.useRealTimers();
    }
  });

  it('waits for the cache when the direct read fails, without showing its error', async () => {
    vi.useFakeTimers({
      toFake: ['setTimeout', 'clearTimeout', 'performance'],
    });
    const reported = vi.spyOn(Telemetry, 'error');
    const recorded = vi.spyOn(cacheReadSummary, 'record');
    const read = mountChannelsById();
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].fail(
        new CombinedError({ networkError: new Error('offline') })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(recorded).toHaveBeenCalledWith('soup-by-id', {
        kind: 'direct',
        event: 'failed',
      });
      expect(read.query.error()).toBeUndefined();
      // One direct read per scope: the cache's own bound takes over.
      await vi.advanceTimersByTimeAsync(10_000);
      expect(read.network.executions).toHaveLength(1);
      read.answer.resolve();
      await vi.advanceTimersByTimeAsync(0);
      expect(read.cachedClient.executions).toHaveLength(1);
      expect(read.query.error()).toBeUndefined();
      expect(reported).not.toHaveBeenCalled();
    } finally {
      read.dispose();
      reported.mockRestore();
      recorded.mockRestore();
      vi.useRealTimers();
    }
  });

  it('does not count time the page spends hidden', async () => {
    vi.useFakeTimers({
      toFake: ['setTimeout', 'clearTimeout', 'performance'],
    });
    const recorded = vi.spyOn(cacheReadSummary, 'record');
    const visibility = vi
      .spyOn(document, 'visibilityState', 'get')
      .mockReturnValue('hidden');
    const read = mountChannelsById();
    try {
      await vi.advanceTimersByTimeAsync(60_000);
      expect(read.network.executions).toHaveLength(0);
      visibility.mockReturnValue('visible');
      document.dispatchEvent(new Event('visibilitychange'));
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS - 1);
      expect(read.network.executions).toHaveLength(0);
      await vi.advanceTimersByTimeAsync(1);
      expect(read.network.executions).toHaveLength(1);
      read.network.executions[0].nextFromNetwork(serverPage);
      // The wait counts the visible second; the time to the answer, all of it.
      expect(recorded).toHaveBeenCalledWith('soup-by-id', {
        kind: 'ready',
        source: 'direct',
        waitedMs: CACHE_READ_DEADLINE_MS,
        elapsedMs: 60_000 + CACHE_READ_DEADLINE_MS,
      });
    } finally {
      read.dispose();
      recorded.mockRestore();
      visibility.mockRestore();
      vi.useRealTimers();
    }
  });

  it('ends a direct read when the login changes, and waits for the new one', async () => {
    vi.useFakeTimers({
      toFake: ['setTimeout', 'clearTimeout', 'performance'],
    });
    const recorded = vi.spyOn(cacheReadSummary, 'record');
    const read = mountChannelsById();
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      const [direct] = read.network.executions;
      const reset = resetQueryAccountSession();
      expect(direct.ended).toBe(true);
      expect(recorded).toHaveBeenCalledWith('soup-by-id', {
        kind: 'direct',
        event: 'account-changed',
      });
      // Nothing reads directly until the new login is confirmed.
      await vi.advanceTimersByTimeAsync(10_000);
      expect(read.network.executions).toHaveLength(1);
      await reset;
      await queryClient.fetchQuery({
        queryKey: authKeys.userInfo.queryKey,
        queryFn: async () => ({ id: 'user', authenticated: true }),
      });
      expect(queryAccountSessionPending()).toBe(false);
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      expect(read.network.executions).toHaveLength(2);
    } finally {
      read.dispose();
      recorded.mockRestore();
      vi.useRealTimers();
    }
  });

  it('lets a reactive consumer ask for the next page as the direct first page lands', async () => {
    vi.useFakeTimers({
      toFake: ['setTimeout', 'clearTimeout', 'performance'],
    });
    const read = mountChannelsById();
    // A list that pages while it has more, as the channel batches do.
    const stop = createRoot((dispose) => {
      createEffect(() => {
        if (
          read.query.isFetching() ||
          read.query.data() === undefined ||
          !read.query.hasNextPage()
        )
          return;
        fireAndForget(read.query.fetchNextPage(), 'test');
      });
      return dispose;
    });
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({
          items: [{ ...cached, id: 'first' }],
          next_cursor: 'more',
        })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(read.network.executions).toHaveLength(2);
      expect(read.network.executions[1].variables).toEqual({
        input: {
          continuation: {
            cursor: 'more',
            expand: true,
            emailView: undefined,
            sortDirection: undefined,
          },
        },
      });
    } finally {
      stop();
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('keeps the newer server record when the cache answers after the direct read', async () => {
    vi.useFakeTimers({
      toFake: ['setTimeout', 'clearTimeout', 'performance'],
    });
    const read = mountChannelsById();
    const shownUpdatedAt = () => {
      const [item] = read.query.data() ?? [];
      return item && 'updatedAt' in item ? item.updatedAt : undefined;
    };
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      const newer = '2026-01-02T00:00:00Z';
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({
          items: [{ ...cached, updatedAt: newer }],
          next_cursor: null,
        })
      );
      expect(shownUpdatedAt()).toBe(newer);
      // The direct page never reached the cache, which still holds the
      // older copy.
      read.answer.resolve();
      await vi.advanceTimersByTimeAsync(0);
      expect(read.query.data()?.map(({ id }) => id)).toEqual(['cached']);
      expect(shownUpdatedAt()).toBe(newer);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('keeps the direct read running when the cache fails instead of answering', async () => {
    vi.useFakeTimers({
      toFake: ['setTimeout', 'clearTimeout', 'performance'],
    });
    const recorded = vi.spyOn(cacheReadSummary, 'record');
    const read = mountChannelsById();
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.answer.reject(new Error('cache owner exited'));
      await vi.advanceTimersByTimeAsync(0);
      const [direct] = read.network.executions;
      expect(direct.ended).toBe(false);
      expect(read.cachedClient.executions).toHaveLength(0);
      expect(recorded).not.toHaveBeenCalledWith('soup-by-id', {
        kind: 'direct',
        event: 'cache-won',
      });
      direct.nextFromNetwork(serverPage);
      expect(read.query.data()?.map(({ id }) => id)).toEqual(channelIds);
      expect(recorded).toHaveBeenCalledWith('soup-by-id', {
        kind: 'ready',
        source: 'direct',
        waitedMs: CACHE_READ_DEADLINE_MS,
        elapsedMs: CACHE_READ_DEADLINE_MS,
      });
    } finally {
      read.dispose();
      recorded.mockRestore();
      vi.useRealTimers();
    }
  });
});
