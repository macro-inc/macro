// A by-ID read that reads the server directly while the cache has not
// answered: when it starts, what ends it, and the trace it sends.
import { fireAndForget } from '@core/util/fireAndForget';
import {
  type Span,
  Telemetry,
  type TraceContext,
} from '@macro-inc/observability';
import { CombinedError, type OperationResult } from '@urql/core';
import { createEffect, createRoot } from 'solid-js';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
  type EntityFilterCacheArgs,
  type LiveQueryUpdate,
  parseCacheRevision,
} from '../../../graphql-cache/protocol';

const getGraphqlSoupClientMock = vi.hoisted(() => vi.fn());
const getGraphqlSoupNetworkClientMock = vi.hoisted(() => vi.fn());
const getGraphqlSoupCacheHostMock = vi.hoisted(() => vi.fn());
const readRecordsByKeysMock = vi.hoisted(() => vi.fn());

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
}));

vi.mock('@queries/client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return { queryClient: new QueryClient() };
});

import { queryClient } from '@queries/client';
import { TRACE_PARENT_CONTEXT_KEY } from '../../../urql-solid/trace-parent-exchange';
import {
  queryAccountSessionPending,
  resetQueryAccountSession,
} from '../../auth/account-scope';
import { authKeys } from '../../auth/keys';
import {
  CACHE_READ_DEADLINE_MS,
  cacheReadSummary,
  DIRECT_READ_DEADLINE_MS,
} from '../../cache-read';
import {
  cached,
  cacheKey,
  deferred,
  directOnly,
  graphqlSoupPage,
  liveAnswer,
  makeFakeClient,
  mountById,
  newer,
  REVISION_0,
  REVISION_1,
} from './by-id-read.test-helpers';
import { isChannelListRow } from './channel-list-row';
import { createSoupLiveQuery } from './create-soup-live-query';
import { buildGraphqlNonEmailEntitySoupInput } from './entity-input';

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

  it('shows an unread edge the cache writes after its answer replaced the direct read', async () => {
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
      // The cache's answer replaced the direct page: its copy, an
      // engine-shaped channel-list row, shows.
      const shown = read.query.data()?.find((row) => row.id === 'cached');
      expect(shown && isChannelListRow(shown)).toBe(true);
      expect(shown).toMatchObject({
        name: 'old cache',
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

describe('a by-ID read while the cache has not resolved its input', () => {
  const entityFilterMock = vi.fn();
  beforeEach(() => {
    queryClient.clear();
    vi.clearAllMocks();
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
  function mountChannelsById(emailView?: 'ALL') {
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
        () => ({ sortMethod: 'CREATED_AT', limit: 3, emailView }),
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

  it('reads the server directly after a second of visible time, until the cache answers', async () => {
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

      // The cache's answer replaces the direct page without reading the
      // server directly again. It holds no row for `first` and `second`, so
      // it reads them itself, and they show again once that read answers.
      read.answer.resolve();
      await vi.advanceTimersByTimeAsync(0);
      expect(recorded).toHaveBeenCalledWith('soup-by-id', {
        kind: 'direct',
        event: 'replaced',
      });
      expect(read.network.executions).toHaveLength(1);
      expect(direct.ended).toBe(true);
      expect(read.query.data()?.map(({ id }) => id)).toEqual(['cached']);
      expect(read.cachedClient.executions).toHaveLength(1);
      const [missing] = read.cachedClient.executions;
      const lookup = JSON.stringify(missing.variables);
      expect(lookup).toContain('"channelId":"first"');
      expect(lookup).toContain('"channelId":"second"');
      expect(lookup).not.toContain('"channelId":"cached"');
      missing.next(
        graphqlSoupPage({
          items: ['first', 'second'].map((id) => ({ ...cached, id })),
          next_cursor: null,
        })
      );
      await vi.advanceTimersByTimeAsync(10_000);
      expect(read.query.data()?.map(({ id }) => id)).toEqual(channelIds);
      expect(read.network.executions).toHaveLength(1);
    } finally {
      read.dispose();
      recorded.mockRestore();
      vi.useRealTimers();
    }
  });

  it('reads through the cache at once when its Mail view starts no maintained query', async () => {
    vi.useFakeTimers({
      toFake: ['setTimeout', 'clearTimeout', 'performance'],
    });
    const recorded = vi.spyOn(cacheReadSummary, 'record');
    // A cached Mail view evaluates on the Mail path, which never answers the
    // maintained query a by-ID read waits on.
    const read = mountChannelsById('ALL');
    try {
      await vi.advanceTimersByTimeAsync(0);
      expect(read.cachedClient.executions).toHaveLength(1);
      read.cachedClient.executions[0].next(serverPage);
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS * 2);
      expect(read.query.data()?.map(({ id }) => id)).toEqual(channelIds);
      expect(read.network.executions).toHaveLength(0);
      expect(recorded).not.toHaveBeenCalledWith('soup-by-id', {
        kind: 'direct',
        event: 'started',
      });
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

  it('counts no dropped direct read for a login change after it landed', async () => {
    vi.useFakeTimers({
      toFake: ['setTimeout', 'clearTimeout', 'performance'],
    });
    const recorded = vi.spyOn(cacheReadSummary, 'record');
    const read = mountChannelsById();
    let reset: Promise<unknown> | undefined;
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(serverPage);
      await vi.advanceTimersByTimeAsync(0);
      expect(recorded).toHaveBeenCalledWith(
        'soup-by-id',
        expect.objectContaining({ kind: 'ready', source: 'direct' })
      );
      reset = resetQueryAccountSession();
      // Its outcome was the answer; the login change drops nothing in flight.
      expect(recorded).not.toHaveBeenCalledWith('soup-by-id', {
        kind: 'direct',
        event: 'account-changed',
      });
    } finally {
      // The next test starts signed in.
      if (reset) {
        await reset;
        await queryClient.fetchQuery({
          queryKey: authKeys.userInfo.queryKey,
          queryFn: async () => ({ id: 'user', authenticated: true }),
        });
      }
      read.dispose();
      recorded.mockRestore();
      vi.useRealTimers();
    }
  });

  it('shows none of the old login’s direct pages while the new login reads them again', async () => {
    vi.useFakeTimers({
      toFake: ['setTimeout', 'clearTimeout', 'performance'],
    });
    const read = mountChannelsById();
    let reset: Promise<unknown> | undefined;
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(serverPage);
      await vi.advanceTimersByTimeAsync(0);
      expect(read.query.data()?.map(({ id }) => id)).toEqual(channelIds);
      reset = resetQueryAccountSession();
      await vi.advanceTimersByTimeAsync(0);
      // The pages belong to the old login, from the moment it ends.
      expect(read.query.data() ?? []).toEqual([]);
      await reset;
      reset = undefined;
      await queryClient.fetchQuery({
        queryKey: authKeys.userInfo.queryKey,
        queryFn: async () => ({ id: 'user', authenticated: true }),
      });
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      // The new login reads the same input directly: the old login's pages
      // must not come back while it reads.
      expect(read.network.executions).toHaveLength(2);
      expect(read.query.data() ?? []).toEqual([]);
      read.network.executions[1].nextFromNetwork(
        graphqlSoupPage({
          items: [{ ...cached, id: 'first' }],
          next_cursor: null,
        })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(read.query.data()?.map(({ id }) => id)).toEqual(['first']);
    } finally {
      if (reset) {
        await reset;
        await queryClient.fetchQuery({
          queryKey: authKeys.userInfo.queryKey,
          queryFn: async () => ({ id: 'user', authenticated: true }),
        });
      }
      read.dispose();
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

  it('shows the cache’s copy once the cache answers after the direct read', async () => {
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
      // The direct page never reached the cache, which still holds the older
      // copy. Its answer replaces the page whole: the two never mix, and the
      // cache shows the newer copy once it hears of it.
      read.answer.resolve();
      await vi.advanceTimersByTimeAsync(0);
      expect(read.query.data()?.map(({ id }) => id)).toEqual(['cached']);
      expect(shownUpdatedAt()).toBe(cached.updatedAt);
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

  it('fails a direct read whose request never answers, and ends its span', async () => {
    vi.useFakeTimers({
      toFake: ['setTimeout', 'clearTimeout', 'performance'],
    });
    const recorded = vi.spyOn(cacheReadSummary, 'record');
    const outcomes: unknown[] = [];
    const directSpan = {
      setAttr: (name: string, value: unknown) => {
        if (name === 'cache_read.direct_outcome') outcomes.push(value);
      },
      event: () => {},
      run: <T>(work: () => T) => work(),
      end: () => outcomes.push('ended'),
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
    const read = mountChannelsById();
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.answer.reject(new Error('cache owner exited'));
      await vi.advanceTimersByTimeAsync(DIRECT_READ_DEADLINE_MS - 1);
      const [direct] = read.network.executions;
      expect(direct.ended).toBe(false);
      expect(outcomes).toEqual([]);
      await vi.advanceTimersByTimeAsync(1);
      expect(direct.ended).toBe(true);
      expect(outcomes).toEqual(['timed-out', 'ended']);
      expect(recorded).toHaveBeenCalledWith('soup-by-id', {
        kind: 'direct',
        event: 'timed-out',
      });
      // The cache failed first, so every record is read through its path.
      expect(read.cachedClient.executions).toHaveLength(1);
      expect(read.query.cacheStatus()).toBe('error');
    } finally {
      read.dispose();
      spans.mockRestore();
      recorded.mockRestore();
      vi.useRealTimers();
    }
  });
});

// The cost of the PR record lookup at its call sites: favorites mount one
// read per PR favorite (the command palette two), so N and 2N are reads.
describe('PR record reads over an engine with no foreign-entity index', () => {
  beforeEach(() => {
    queryClient.clear();
    vi.clearAllMocks();
  });

  /** Mounts `count` PR record reads over one engine. */
  function mountPrReads(count: number) {
    const cachedClient = makeFakeClient();
    const network = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(cachedClient.client);
    getGraphqlSoupNetworkClientMock.mockReturnValue(network.client);
    const changes = new Set<(revision: string) => void>();
    // The engine compiles no foreign-entity partition, so it refuses both
    // the maintained query and the local evaluation of this lookup.
    const entityFilter = vi.fn(async (_args: EntityFilterCacheArgs) => ({
      kind: 'unsupported',
    }));
    getGraphqlSoupCacheHostMock.mockReturnValue({
      liveQueries: true,
      currentRevision: async () => REVISION_0,
      entityFilter,
      onCacheChanged: (changed: (revision: string) => void) => {
        changes.add(changed);
        return () => changes.delete(changed);
      },
      onCacheGenerationChanged: () => () => {},
    });
    const ids = Array.from(
      { length: count },
      (_, index) => `00000000-0000-4000-8000-${String(index).padStart(12, '0')}`
    );
    const { queries, dispose } = createRoot((dispose) => ({
      queries: ids.map((id) =>
        createSoupLiveQuery(
          () =>
            buildGraphqlNonEmailEntitySoupInput('FOREIGN_ENTITY', id)?.initial,
          () => ({
            cacheFirstEntities: [
              { entityType: 'FOREIGN_ENTITY' as const, entityId: id },
            ],
          })
        )
      ),
      dispose,
    }));
    const engineCalls = () => ({
      maintained: entityFilter.mock.calls.filter(
        ([args]) => args.liveQuery !== undefined && !args.liveQuery.release
      ).length,
      evaluations: entityFilter.mock.calls.filter(
        ([args]) => args.liveQuery === undefined
      ).length,
    });
    const changeCache = async (revision: string) => {
      for (const changed of [...changes]) changed(revision);
      await vi.advanceTimersByTimeAsync(0);
    };
    return {
      ids,
      queries,
      dispose,
      cachedClient,
      network,
      engineCalls,
      changeCache,
    };
  }

  const prRow = (id: string, updatedAt: string) => ({
    __typename: 'GraphqlSoupForeignEntity',
    id,
    createdAt: '2026-01-01T00:00:00Z',
    updatedAt,
  });

  it.each([5, 10])(
    'reads %i PR records through the cache at once, at most one engine call each per write',
    async (count) => {
      vi.useFakeTimers({
        toFake: ['setTimeout', 'clearTimeout', 'performance'],
      });
      const read = mountPrReads(count);
      try {
        // One request each through the cache's client, without waiting out the
        // deadline or reading the server directly.
        await vi.advanceTimersByTimeAsync(0);
        expect(read.cachedClient.executions).toHaveLength(count);
        read.cachedClient.executions.forEach((execution, index) =>
          execution.next(
            graphqlSoupPage({
              items: [prRow(read.ids[index], '2026-01-01T00:00:00Z')],
              next_cursor: null,
            })
          )
        );
        await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS * 2);
        expect(read.queries.map((query) => query.data()?.length)).toEqual(
          Array(count).fill(1)
        );
        expect(read.network.executions).toHaveLength(0);
        // A refused maintained query is asked again only when its server
        // baseline changes: at mount and after the answer.
        const loaded = read.engineCalls();
        expect(loaded.maintained).toBeLessThanOrEqual(2 * count);
        expect(loaded.evaluations).toBeLessThanOrEqual(count);

        // A write no PR read shows.
        await read.changeCache('2');
        const unrelated = read.engineCalls();
        expect(unrelated.maintained).toBe(loaded.maintained);
        expect(unrelated.evaluations - loaded.evaluations).toBeLessThanOrEqual(
          count
        );
        expect(read.cachedClient.executions).toHaveLength(count);
        expect(read.network.executions).toHaveLength(0);

        // One PR record changes: the cache re-reads its page in place.
        read.cachedClient.executions[0].next(
          graphqlSoupPage({
            items: [prRow(read.ids[0], '2026-01-02T00:00:00Z')],
            next_cursor: null,
          }),
          { source: 'affected-cache-reread', revision: '3' }
        );
        await read.changeCache('3');
        const updated = read.engineCalls();
        expect(read.queries[0].data()).toMatchObject([
          { updatedAt: '2026-01-02T00:00:00Z' },
        ]);
        expect(updated.maintained - unrelated.maintained).toBeLessThanOrEqual(
          1
        );
        expect(updated.evaluations - unrelated.evaluations).toBeLessThanOrEqual(
          count
        );
        expect(read.cachedClient.executions).toHaveLength(count);
        expect(read.network.executions).toHaveLength(0);
      } finally {
        read.dispose();
        vi.useRealTimers();
      }
    }
  );
});
