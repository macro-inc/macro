// A landed direct read meeting the cache that answers after it: the catch-up
// read, records the cache or the server removed, owner replacement and
// refreshes.
import { fireAndForget } from '@core/util/fireAndForget';
import { type Span, Telemetry } from '@macro-inc/observability';
import {
  CombinedError,
  createClient,
  type Exchange,
  type Operation,
  type OperationResult,
} from '@urql/core';
import { describe, expect, it, vi } from 'vitest';
import { filter, makeSubject, merge, pipe, tap } from 'wonka';
import { parseCacheRevision } from '../../../graphql-cache/protocol';

const getGraphqlSoupClientMock = vi.hoisted(() => vi.fn());
const getGraphqlSoupNetworkClientMock = vi.hoisted(() => vi.fn());
const getGraphqlSoupCacheHostMock = vi.hoisted(() => vi.fn());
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

import { ChannelListSoupDocument } from '../../../service-clients/service-storage/graphql/generated/graphql';
import { TRACE_PARENT_CONTEXT_KEY } from '../../../urql-solid/trace-parent-exchange';
import { CACHE_READ_DEADLINE_MS, cacheReadSummary } from '../../cache-read';
import {
  cached,
  cacheKey,
  changeCache,
  changeOwner,
  deferred,
  directKey,
  directOnly,
  graphqlSoupPage,
  holding,
  landWithCacheHolding,
  liveAnswer,
  makeFakeClient,
  mountById,
  newer,
  REVISION_0,
  REVISION_1,
} from './by-id-read.test-helpers';
import { CATCH_UP_DEADLINE_MS } from './create-by-id-read';
import { buildGraphqlEntitiesSoupInput } from './entity-input';
import { readPagesThroughCache } from './read-through-cache';

describe('a landed direct read whose records the cache lacks', () => {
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

  it('shows a removed record again while the compatibility path’s cache selects its row', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const first = deferred<void>();
    let stage: 'both' | 'removed' | 'live-fails' | 'removed-again' = 'both';
    const rows = [
      { recordKey: cacheKey, record: cached },
      { recordKey: directKey, record: directOnly },
    ];
    readRecordsByKeysMock.mockImplementation(async () => ({
      revision: REVISION_0,
      records: stage === 'removed-again' ? rows.slice(0, 1) : rows,
    }));
    const read = mountById(async (args) => {
      await first.promise;
      if (stage === 'both') return holding([cacheKey, directKey]);
      if (stage === 'removed') return holding([cacheKey], REVISION_1);
      // The new owner's live query fails, so the page evaluates through the
      // compatibility path, where the cache holds the record's row again.
      if (args.liveQuery) throw new Error('live query failed');
      return {
        kind: 'reconciled',
        revision: REVISION_0,
        keys: stage === 'removed-again' ? [cacheKey] : [cacheKey, directKey],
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
      stage = 'removed';
      await changeCache(read);
      expect(read.query.data()?.map(({ id }) => id)).toEqual(['cached']);
      stage = 'live-fails';
      await changeOwner(read);
      // The failed live read, then the page's own evaluation.
      await vi.advanceTimersByTimeAsync(0);
      expect(read.query.data()?.map(({ id }) => id)).toEqual([
        'cached',
        'direct-only',
      ]);
      // That path has no answer to compare the next with, so the removal
      // stays on record: a cache that drops the row again hides the direct
      // copy again.
      stage = 'removed-again';
      await changeCache(read);
      await vi.advanceTimersByTimeAsync(0);
      expect(read.query.data()?.map(({ id }) => id)).toEqual(['cached']);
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
      // A new owner decides it again: the catch-up asks the server once, and
      // the record stays out meanwhile.
      await changeOwner(read);
      expect(read.query.data()?.map(({ id }) => id)).toEqual(['cached']);
      expect(read.wrapped.executions).toHaveLength(2);
      expect(read.query.cacheMaintained()).toBe(false);
      read.wrapped.executions[1].next(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(read.query.data()?.map(({ id }) => id)).toEqual(['cached']);
      expect(read.query.cacheMaintained()).toBe(true);
      // Once per round.
      await changeCache(read);
      expect(read.wrapped.executions).toHaveLength(2);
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
  it('asks again for a record whose row the cache can no longer show', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    let stub = false;
    const first = deferred<void>();
    const read = mountById(async (args) => {
      await first.promise;
      // The cache keeps the key but no longer has a row it can select.
      return stub
        ? { ...liveAnswer(args), revision: parseCacheRevision(REVISION_1) }
        : holding([cacheKey, directKey]);
    });
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
      );
      first.resolve();
      await vi.advanceTimersByTimeAsync(0);
      expect(read.query.cacheMaintained()).toBe(true);
      expect(read.wrapped.executions).toHaveLength(0);
      stub = true;
      await changeCache(read);
      expect(read.query.data()?.map(({ id }) => id)).toEqual([
        'cached',
        'direct-only',
      ]);
      expect(read.query.cacheMaintained()).toBe(false);
      expect(read.wrapped.executions).toHaveLength(1);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('hides a record its catch-up finds gone while the cache keeps its key', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const first = deferred<void>();
    // The cache keeps the server's keys it has no record for.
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
      read.wrapped.executions[0].next(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(read.query.data()?.map(({ id }) => id)).toEqual(['cached']);
      expect(read.query.cacheMaintained()).toBe(true);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('keeps a record the cache removed out through an owner handoff', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const held = { keys: [cacheKey, directKey], revision: REVISION_0 };
    let handoff: ReturnType<typeof deferred<void>> | undefined;
    const first = deferred<void>();
    const read = mountById(async () => {
      await first.promise;
      await handoff?.promise;
      return holding(held.keys, held.revision);
    });
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
      );
      first.resolve();
      await vi.advanceTimersByTimeAsync(0);
      held.keys = [cacheKey];
      held.revision = REVISION_1;
      await changeCache(read);
      expect(read.query.data()?.map(({ id }) => id)).toEqual(['cached']);
      handoff = deferred<void>();
      await changeOwner(read);
      // Until the new owner answers, the server's pages are all there is.
      expect(read.query.data()?.map(({ id }) => id)).toEqual(['cached']);
      handoff.resolve();
      await vi.advanceTimersByTimeAsync(0);
      // The new owner may never have heard of the removal: the server decides,
      // and the record stays out until it does.
      expect(read.query.data()?.map(({ id }) => id)).toEqual(['cached']);
      expect(read.wrapped.executions).toHaveLength(1);
      expect(read.query.cacheMaintained()).toBe(false);
      read.wrapped.executions[0].next(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(read.query.data()?.map(({ id }) => id)).toEqual(['cached']);
      expect(read.query.cacheMaintained()).toBe(true);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('shows a record again once a refresh reads it from the server', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const read = await landWithCacheHolding({ keys: [cacheKey] });
    try {
      read.wrapped.executions[0].next(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(read.query.data()?.map(({ id }) => id)).toEqual(['cached']);
      const refresh = read.query.refresh();
      read.network.executions
        .at(-1)
        ?.nextFromNetwork(
          graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
        );
      await refresh;
      await vi.advanceTimersByTimeAsync(0);
      expect(read.query.data()?.map(({ id }) => id)).toEqual([
        'cached',
        'direct-only',
      ]);
      // The new pages are a new round: the cache reads the record again.
      expect(read.wrapped.executions).toHaveLength(2);
      expect(read.query.cacheMaintained()).toBe(false);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('asks once for the records when refreshes join one request', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const read = await landWithCacheHolding({ keys: [cacheKey] });
    try {
      expect(read.wrapped.executions).toHaveLength(1);
      const first = read.query.refresh();
      const joined = read.query.refresh();
      expect(read.network.executions).toHaveLength(2);
      read.network.executions[1].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
      );
      await Promise.all([first, joined]);
      await vi.advanceTimersByTimeAsync(0);
      // One answer is one new round, whoever asked for it.
      expect(read.wrapped.executions).toHaveLength(2);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('drops a catch-up that a reset retires after its last write', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const recorded = vi.spyOn(cacheReadSummary, 'record');
    recorded.mockClear();
    const read = await landWithCacheHolding({ keys: [cacheKey] });
    try {
      const written = deferred<string | undefined>();
      read.wrapped.executions[0].next(
        graphqlSoupPage({ items: [], next_cursor: null }),
        { source: 'live-network', persistence: written.promise }
      );
      await vi.advanceTimersByTimeAsync(0);
      written.resolve(REVISION_1);
      queueMicrotask(() => {
        for (const changed of [...read.generations])
          if (read.generations.has(changed)) changed();
      });
      await vi.advanceTimersByTimeAsync(0);
      expect(recorded).not.toHaveBeenCalledWith('soup-by-id', {
        kind: 'catch-up',
        event: 'landed',
      });
      // Its omission is not evidence: the new round reads the record again.
      expect(read.query.data()?.map(({ id }) => id)).toEqual([
        'cached',
        'direct-only',
      ]);
      expect(read.wrapped.executions).toHaveLength(2);
    } finally {
      read.dispose();
      recorded.mockRestore();
      vi.useRealTimers();
    }
  });

  it("records why a catch-up failed without the server's message", async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const failure: { attrs: Record<string, unknown>; errors: string[] } = {
      attrs: {},
      errors: [],
    };
    const catchUpSpan = {
      setAttr: (name: string, value: unknown) => {
        failure.attrs[name] = value;
      },
      event: () => {},
      run: <T>(work: () => T) => work(),
      error: (error: Error) => failure.errors.push(error.message),
      end: () => {},
    } as unknown as Span;
    const directSpan = {
      setAttr: () => {},
      event: () => {},
      run: <T>(work: () => T) => work(),
      span: () => catchUpSpan,
      end: () => {},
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
    const read = await landWithCacheHolding({ keys: [cacheKey] });
    try {
      read.wrapped.executions[0].fail(
        new CombinedError({ graphQLErrors: ['no access to Private plans'] })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(failure.attrs['cache_read.catch_up_failure']).toBe('request');
      expect(failure.errors).toEqual(['Soup catch-up read failed: request']);
    } finally {
      read.dispose();
      spans.mockRestore();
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

describe('a catch-up read through the cache', () => {
  const read = (controller = new AbortController()) =>
    readPagesThroughCache({
      document: ChannelListSoupDocument,
      input: { initial: { limit: 1 } },
      pages: 2,
      signal: controller.signal,
      trace: { run: (work) => work() },
    });

  it('fails with the error a client throws as it starts the request', async () => {
    const failure = new Error('the client could not start the request');
    getGraphqlSoupClientMock.mockReturnValue({
      executeQuery() {
        throw failure;
      },
    });
    const result = await read();
    expect(result.isErr() && result.error).toEqual({
      kind: 'request',
      error: failure,
    });
  });

  it('fails with the error an exchange throws as the answer is subscribed to', async () => {
    const failure = new Error('an exchange failed on subscribing');
    getGraphqlSoupClientMock.mockReturnValue({
      executeQuery() {
        // A wonka source that throws as it starts.
        return () => {
          throw failure;
        };
      },
    });
    const result = await read();
    expect(result.isErr() && result.error).toEqual({
      kind: 'request',
      error: failure,
    });
  });

  it('sends nothing once aborted before it starts', async () => {
    const client = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(client.client);
    const controller = new AbortController();
    controller.abort(new Error('account changed'));
    const result = await read(controller);
    expect(result.isErr() && result.error).toEqual({ kind: 'aborted' });
    expect(client.executions).toHaveLength(0);
  });

  it('sends no next page once aborted after a write acknowledgement', async () => {
    const dispatched: Operation[] = [];
    const answers = makeSubject<OperationResult>();
    // Records each operation and answers only what the test sends.
    const exchange: Exchange = () => (operations) =>
      merge([
        pipe(
          operations,
          tap((operation) => dispatched.push(operation)),
          filter((_operation): _operation is never => false)
        ),
        answers.source,
      ]);
    getGraphqlSoupClientMock.mockReturnValue(
      createClient({
        url: 'https://example.test/graphql',
        exchanges: [exchange],
      })
    );
    const written = deferred<string>();
    const controller = new AbortController();
    const reading = readPagesThroughCache({
      document: ChannelListSoupDocument,
      input: { initial: { limit: 1 } },
      pages: 2,
      signal: controller.signal,
      trace: { run: (work) => work() },
    });
    answers.next({
      operation: dispatched[0],
      data: graphqlSoupPage({ items: [cached], next_cursor: 'next' }),
      stale: false,
      hasNext: false,
      extensions: {
        __macroNormalizedCache: {
          source: 'live-network',
          persistence: written.promise,
        },
      },
    });
    await Promise.resolve();
    written.resolve(REVISION_1);
    queueMicrotask(() => controller.abort(new Error('account changed')));
    const result = await reading;
    expect(result.isErr() && result.error).toEqual({ kind: 'aborted' });
    expect(dispatched.filter(({ kind }) => kind === 'query')).toHaveLength(1);
  });
});
