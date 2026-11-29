// An explicit refresh of a by-ID read: how it settles when its reader ends,
// stops or leaves its scope while it waits, and how a direct read's refresh
// reads after one already out.
import { fireAndForget } from '@core/util/fireAndForget';
import {
  CombinedError,
  createClient,
  createRequest,
  type Exchange,
  makeResult,
  type Operation,
  type OperationResult,
} from '@urql/core';
import { createEffect, createRoot, createSignal } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import { empty, makeSubject, mergeMap, pipe, type Subject } from 'wonka';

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

import { networkRevalidationExchange } from '../../../graphql-cache/exchange/network-revalidation-exchange';
import type { CacheHost } from '../../../graphql-cache/host/types';
import { INITIAL_CACHE_REVISION } from '../../../graphql-cache/protocol';
import { CACHE_READ_DEADLINE_MS } from '../../cache-read';
import { registerActiveGraphqlSoupQuery } from './active-queries';
import {
  cached,
  cacheKey,
  deferred,
  directKey,
  directOnly,
  graphqlSoupPage,
  holding,
  mountById,
  newer,
} from './by-id-read.test-helpers';
import { createGraphqlSoupDeletion } from './optimistic-deletions';

const ids = (read: ReturnType<typeof mountById>) =>
  read.query.data()?.map(({ id }) => id);
/**
 * A network client under the revalidation exchange (or `exchanges`) whose
 * every send waits for the test's answer; urql hands a key's answers to all
 * its readers.
 */
const heldNetwork = (
  exchanges: Exchange[] = [networkRevalidationExchange()]
) => {
  const sends: Array<{
    operation: Operation;
    answer: Subject<OperationResult>;
  }> = [];
  const client = createClient({
    url: 'http://test/graphql',
    exchanges: [
      ...exchanges,
      () => (operations$) =>
        pipe(
          operations$,
          mergeMap((operation) => {
            if (operation.kind === 'teardown') return empty;
            const answer = makeSubject<OperationResult>();
            sends.push({ operation, answer });
            return answer.source;
          })
        ),
    ],
  });
  const answer = (index: number, result: Partial<OperationResult>) =>
    sends[index].answer.next({
      operation: sends[index].operation,
      stale: false,
      hasNext: false,
      ...result,
    });
  return {
    sends,
    client,
    answer,
    respond: (index: number, data: unknown) => answer(index, { data }),
    /** Another reader of the key sent `index`th reads it again. */
    readAgain: (index: number) => {
      const { operation } = sends[index];
      return client
        .executeQuery(createRequest(operation.query, operation.variables), {
          ...operation.context,
          requestPolicy: 'network-only',
        })
        .subscribe(() => {});
    },
  };
};
/** What a refresh has resolved with so far. */
const settledWith = <T>(refreshing: Promise<T>) => {
  const state: { value?: T } = {};
  const watch = async () => {
    state.value = await refreshing;
  };
  fireAndForget(watch(), 'by-id-refresh-test');
  return state;
};

describe('an explicit refresh whose reader ends or stops while it waits', () => {
  // How the refresh settled: the read's end releases its caller with no
  // error, as a finished refresh does.
  const outcomeOf = (refreshing: Promise<unknown>) => {
    const state: { outcome: 'pending' | 'fulfilled' | 'rejected' } = {
      outcome: 'pending',
    };
    const watch = async () => {
      try {
        await refreshing;
        state.outcome = 'fulfilled';
      } catch {
        state.outcome = 'rejected';
      }
    };
    fireAndForget(watch(), 'by-id-refresh-test');
    return state;
  };

  it('settles when a fully cached read ends', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const read = mountById(async () => holding([cacheKey, directKey]));
    try {
      await vi.advanceTimersByTimeAsync(0);
      const state = outcomeOf(read.query.refresh());
      expect(read.wrapped.executions).toHaveLength(1);
      read.dispose();
      await vi.advanceTimersByTimeAsync(0);
      expect(state.outcome).toBe('fulfilled');
      expect(read.wrapped.executions[0]?.ended).toBe(true);
    } finally {
      vi.useRealTimers();
    }
  });

  it('settles when a fully cached read is disabled before its answer', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const [enabled, setEnabled] = createSignal(true);
    const read = mountById(async () => holding([cacheKey, directKey]), {
      enabled,
    });
    try {
      await vi.advanceTimersByTimeAsync(0);
      const state = outcomeOf(read.query.refresh());
      expect(read.wrapped.executions).toHaveLength(1);
      setEnabled(false);
      await vi.advanceTimersByTimeAsync(0);
      expect(state.outcome).toBe('fulfilled');
      expect(read.wrapped.executions[0]?.ended).toBe(true);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('waits for the server when a fully cached reader stops and resumes at once', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const [enabled, setEnabled] = createSignal(true);
    const read = mountById(async () => holding([cacheKey, directKey]), {
      enabled,
    });
    const untrackReader = registerActiveGraphqlSoupQuery({
      isEnabled: read.query.isEnabled,
      refresh: read.query.refresh,
    });
    const deletion = createGraphqlSoupDeletion([directKey]);
    try {
      await vi.advanceTimersByTimeAsync(0);
      expect(read.wrapped.executions).toHaveLength(0);
      // The delete committed: the guard holds until the reader's server read.
      deletion.settle([directKey]);
      expect(read.wrapped.executions).toHaveLength(1);
      setEnabled(false);
      expect(read.wrapped.executions[0].ended).toBe(true);
      setEnabled(true);
      await vi.advanceTimersByTimeAsync(0);
      expect(read.wrapped.executions).toHaveLength(2);
      expect(read.wrapped.executions[1].ended).toBe(false);
      expect(deletion.keys()).toEqual([directKey]);
      read.wrapped.executions[1].next(
        graphqlSoupPage({ items: [newer], next_cursor: null })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(deletion.keys()).toEqual([]);
    } finally {
      untrackReader();
      read.dispose();
      deletion.release();
      vi.useRealTimers();
    }
  });

  it('keeps the deletion guard if a fully cached reader resumes a moment later', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const [enabled, setEnabled] = createSignal(true);
    const read = mountById(async () => holding([cacheKey, directKey]), {
      enabled,
    });
    const untrackReader = registerActiveGraphqlSoupQuery({
      isEnabled: read.query.isEnabled,
      refresh: read.query.refresh,
    });
    const deletion = createGraphqlSoupDeletion([directKey]);
    try {
      await vi.advanceTimersByTimeAsync(0);
      deletion.settle([directKey]);
      expect(read.wrapped.executions).toHaveLength(1);
      setEnabled(false);
      expect(read.wrapped.executions[0].ended).toBe(true);
      queueMicrotask(() => setEnabled(true));
      await vi.advanceTimersByTimeAsync(0);
      expect(read.query.isEnabled()).toBe(true);
      expect(deletion.keys()).toEqual([directKey]);
      // The guard reads again; the server's answer releases it.
      for (const execution of read.wrapped.executions)
        if (!execution.ended)
          execution.next(
            graphqlSoupPage({ items: [newer], next_cursor: null })
          );
      await vi.advanceTimersByTimeAsync(1_000);
      for (const execution of read.wrapped.executions)
        if (!execution.ended)
          execution.next(
            graphqlSoupPage({ items: [newer], next_cursor: null })
          );
      await vi.advanceTimersByTimeAsync(0);
      expect(deletion.keys()).toEqual([]);
    } finally {
      untrackReader();
      read.dispose();
      deletion.release();
      vi.useRealTimers();
    }
  });

  it('keeps the deletion guard while a direct reader that stopped and resumed reads again', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const [enabled, setEnabled] = createSignal(true);
    const read = mountById(() => new Promise(() => {}), { enabled });
    const untrackReader = registerActiveGraphqlSoupQuery({
      isEnabled: read.query.isEnabled,
      refresh: read.query.refresh,
    });
    const deletion = createGraphqlSoupDeletion([directKey]);
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
      );
      // The cache has not answered: the direct pages show.
      await vi.advanceTimersByTimeAsync(0);
      deletion.settle([directKey]);
      expect(read.network.executions).toHaveLength(2);
      setEnabled(false);
      setEnabled(true);
      await vi.advanceTimersByTimeAsync(0);
      expect(read.network.executions[1].ended).toBe(true);
      expect(read.network.executions[2].ended).toBe(false);
      expect(deletion.keys()).toEqual([directKey]);
      read.network.executions[2].nextFromNetwork(
        graphqlSoupPage({ items: [newer], next_cursor: null })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(deletion.keys()).toEqual([]);
    } finally {
      untrackReader();
      read.dispose();
      deletion.release();
      vi.useRealTimers();
    }
  });

  it('keeps the deletion guard when a direct refresh’s request ends without the server’s answer', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const read = mountById(() => new Promise(() => {}));
    const untrackReader = registerActiveGraphqlSoupQuery({
      isEnabled: read.query.isEnabled,
      refresh: read.query.refresh,
    });
    const deletion = createGraphqlSoupDeletion([directKey]);
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
      );
      // The cache has not answered: the direct pages show.
      await vi.advanceTimersByTimeAsync(0);
      deletion.settle([directKey]);
      expect(read.network.executions).toHaveLength(2);
      // Asked while the guard's refresh is out: it reads after that one.
      const refresh = read.query.refresh();
      // The request ends with no result: the read keeps its old pages.
      read.network.executions[1].complete();
      await vi.advanceTimersByTimeAsync(0);
      expect(read.network.executions).toHaveLength(3);
      read.network.executions[2].complete();
      await expect(refresh).resolves.toBe('unanswered');
      await vi.advanceTimersByTimeAsync(0);
      expect(read.query.isEnabled()).toBe(true);
      expect(deletion.keys()).toEqual([directKey]);
    } finally {
      untrackReader();
      read.dispose();
      deletion.release();
      vi.useRealTimers();
    }
  });

  it('waits for a direct reader stopped while its refresh waited behind a Load More to read again', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const [enabled, setEnabled] = createSignal(true);
    // The cache never answers, so the direct pages keep showing.
    const read = mountById(() => new Promise(() => {}), { enabled, limit: 1 });
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [directOnly], next_cursor: 'next' })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(ids(read)).toEqual(['direct-only']);
      const paging = read.query.fetchNextPage();
      const refreshing = read.query.refresh();
      const state = outcomeOf(refreshing);
      expect(read.network.executions).toHaveLength(2);
      read.network.executions[1].nextFromNetwork(
        graphqlSoupPage({ items: [cached], next_cursor: null })
      );
      setEnabled(false);
      setEnabled(true);
      await paging;
      await vi.advanceTimersByTimeAsync(0);
      expect(state.outcome).toBe('pending');
      // The resumed reader reads both its pages again.
      expect(read.network.executions).toHaveLength(4);
      read.network.executions[2].nextFromNetwork(
        graphqlSoupPage({ items: [directOnly], next_cursor: 'next' })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(state.outcome).toBe('pending');
      read.network.executions[3].nextFromNetwork(
        graphqlSoupPage({ items: [cached], next_cursor: null })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(state.outcome).toBe('fulfilled');
      expect(ids(read)).toEqual(['direct-only', 'cached']);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('keeps the deletion guard when a pagination reset cancels a refresh queued behind a Load More', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const read = mountById(() => new Promise(() => {}));
    const untrackReader = registerActiveGraphqlSoupQuery({
      isEnabled: read.query.isEnabled,
      refresh: read.query.refresh,
    });
    const deletion = createGraphqlSoupDeletion([directKey]);
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: 'next' })
      );
      // The cache has not answered: the direct pages show.
      await vi.advanceTimersByTimeAsync(0);
      const paging = read.query.fetchNextPage();
      deletion.settle([directKey]);
      // The refresh waits behind the Load More.
      expect(read.network.executions).toHaveLength(2);
      // The reset cancels both before the refresh's request goes out.
      read.query.resetToInitialPage();
      await paging;
      await vi.advanceTimersByTimeAsync(0);
      expect(read.network.executions[1].ended).toBe(true);
      expect(deletion.keys()).toEqual([directKey]);
      // The refresh reads again; the server's answer releases the guard.
      const reread = read.network.executions[2];
      expect(reread?.ended).toBe(false);
      reread.nextFromNetwork(
        graphqlSoupPage({ items: [newer], next_cursor: null })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(deletion.keys()).toEqual([]);
    } finally {
      untrackReader();
      read.dispose();
      deletion.release();
      vi.useRealTimers();
    }
  });

  it('keeps the deletion guard when the reader moves to another scope while it waits', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const [enabled, setEnabled] = createSignal(true);
    const [limit, setLimit] = createSignal(2);
    const read = mountById(async () => holding([cacheKey, directKey]), {
      enabled,
      limit,
    });
    const untrackReader = registerActiveGraphqlSoupQuery({
      isEnabled: read.query.isEnabled,
      refresh: read.query.refresh,
    });
    const deletion = createGraphqlSoupDeletion([directKey]);
    try {
      await vi.advanceTimersByTimeAsync(0);
      deletion.settle([directKey]);
      // Stopped and resumed: the refresh waits for the resumed read.
      setEnabled(false);
      setEnabled(true);
      await vi.advanceTimersByTimeAsync(0);
      expect(read.wrapped.executions).toHaveLength(2);
      // The resumed read is replaced by one of a new scope.
      setLimit(3);
      await vi.advanceTimersByTimeAsync(0);
      expect(read.query.isEnabled()).toBe(true);
      expect(read.wrapped.executions[1].ended).toBe(true);
      expect(deletion.keys()).toEqual([directKey]);
      // The refresh reads the new scope; its answer releases the guard.
      for (const execution of read.wrapped.executions)
        if (!execution.ended)
          execution.next(
            graphqlSoupPage({ items: [newer], next_cursor: null })
          );
      await vi.advanceTimersByTimeAsync(0);
      expect(deletion.keys()).toEqual([]);
    } finally {
      untrackReader();
      read.dispose();
      deletion.release();
      vi.useRealTimers();
    }
  });

  it('settles unanswered when a fully cached reader’s scope goes away, and releases the guard while it stays away', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const [limit, setLimit] = createSignal<number | undefined>(2);
    const read = mountById(async () => holding([cacheKey, directKey]), {
      limit,
    });
    try {
      await vi.advanceTimersByTimeAsync(0);
      const refresh = read.query.refresh();
      expect(read.wrapped.executions).toHaveLength(1);
      setLimit(undefined);
      await expect(refresh).resolves.toBe('unanswered');
      expect(read.wrapped.executions[0].ended).toBe(true);
      expect(read.query.isEnabled()).toBe(false);
      // Not enabled, so a strict pass does not wait for it.
      const untrackReader = registerActiveGraphqlSoupQuery({
        isEnabled: read.query.isEnabled,
        refresh: read.query.refresh,
      });
      const deletion = createGraphqlSoupDeletion([directKey]);
      deletion.settle([directKey]);
      await vi.advanceTimersByTimeAsync(0);
      expect(deletion.keys()).toEqual([]);
      untrackReader();
      deletion.release();
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('keeps the deletion guard if a reader whose scope went away reads again before the pass ends', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const [limit, setLimit] = createSignal<number | undefined>(2);
    const read = mountById(async () => holding([cacheKey, directKey]), {
      limit,
    });
    const other = deferred<void>();
    const untrackReader = registerActiveGraphqlSoupQuery({
      isEnabled: read.query.isEnabled,
      refresh: read.query.refresh,
    });
    // Another reader holds the strict pass open.
    const untrackOther = registerActiveGraphqlSoupQuery({
      isEnabled: () => true,
      refresh: () => other.promise,
    });
    const deletion = createGraphqlSoupDeletion([directKey]);
    try {
      await vi.advanceTimersByTimeAsync(0);
      deletion.settle([directKey]);
      expect(read.wrapped.executions).toHaveLength(1);
      setLimit(undefined);
      await vi.advanceTimersByTimeAsync(0);
      expect(read.wrapped.executions[0].ended).toBe(true);
      setLimit(3);
      await vi.advanceTimersByTimeAsync(0);
      expect(read.query.isEnabled()).toBe(true);
      other.resolve();
      await vi.advanceTimersByTimeAsync(0);
      expect(deletion.keys()).toEqual([directKey]);
    } finally {
      untrackOther();
      untrackReader();
      other.resolve();
      read.dispose();
      deletion.release();
      vi.useRealTimers();
    }
  });

  it('settles when starting the read ends the reader', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const read = mountById(async () => holding([cacheKey, directKey]));
    let stopped = false;
    // A consumer that drops the reader as soon as it fetches.
    const disposeWatcher = createRoot((dispose) => {
      createEffect(() => {
        if (read.query.isFetching() && !stopped) {
          stopped = true;
          read.dispose();
        }
      });
      return dispose;
    });
    try {
      await vi.advanceTimersByTimeAsync(0);
      const state = outcomeOf(read.query.refresh());
      await vi.advanceTimersByTimeAsync(0);
      expect({ stopped, outcome: state.outcome }).toEqual({
        stopped: true,
        outcome: 'fulfilled',
      });
    } finally {
      disposeWatcher();
      if (!stopped) read.dispose();
      vi.useRealTimers();
    }
  });

  it('settles when an owner change and the read’s end come together', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const replacement = deferred<void>();
    let replaced = false;
    const read = mountById(async () => {
      if (replaced) await replacement.promise;
      return holding([cacheKey, directKey]);
    });
    try {
      await vi.advanceTimersByTimeAsync(0);
      const state = outcomeOf(read.query.refresh());
      expect(read.wrapped.executions).toHaveLength(1);
      replaced = true;
      for (const changed of [...read.generations])
        if (read.generations.has(changed)) changed();
      read.dispose();
      replacement.resolve();
      await vi.advanceTimersByTimeAsync(0);
      expect(state.outcome).toBe('fulfilled');
    } finally {
      vi.useRealTimers();
    }
  });
});

describe('a refresh read through the cache', () => {
  it('does not answer a resumed reader whose request ends with no answer', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const [enabled, setEnabled] = createSignal(true);
    const read = mountById(async () => holding([cacheKey]), { enabled });
    try {
      await vi.advanceTimersByTimeAsync(0);
      expect(read.wrapped.executions).toHaveLength(1);
      read.wrapped.executions[0].next(
        graphqlSoupPage({ items: [directOnly], next_cursor: null })
      );
      await vi.advanceTimersByTimeAsync(0);
      const refresh = read.query.refresh();
      expect(read.wrapped.executions).toHaveLength(2);
      setEnabled(false);
      setEnabled(true);
      await vi.advanceTimersByTimeAsync(0);
      expect(read.wrapped.executions).toHaveLength(3);
      expect(read.wrapped.executions[1].ended).toBe(true);
      read.wrapped.executions[2].complete();
      await vi.advanceTimersByTimeAsync(0);
      expect(read.query.isEnabled()).toBe(true);
      await expect(refresh).resolves.toBe('unanswered');
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('does not answer a refresh whose request ends with no answer', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const read = mountById(async () => holding([cacheKey]));
    try {
      await vi.advanceTimersByTimeAsync(0);
      read.wrapped.executions[0].next(
        graphqlSoupPage({ items: [directOnly], next_cursor: null })
      );
      await vi.advanceTimersByTimeAsync(0);
      const refresh = read.query.refresh();
      expect(read.wrapped.executions).toHaveLength(2);
      read.wrapped.executions[1].complete();
      await expect(refresh).resolves.toBe('unanswered');
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('settles a refresh of a reader with no page whose resumed request ends with no answer', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const [enabled, setEnabled] = createSignal(true);
    const read = mountById(async () => holding([cacheKey]), { enabled });
    try {
      await vi.advanceTimersByTimeAsync(0);
      expect(read.wrapped.executions).toHaveLength(1);
      const settled = settledWith(read.query.refresh());
      expect(read.wrapped.executions).toHaveLength(2);
      setEnabled(false);
      setEnabled(true);
      await vi.advanceTimersByTimeAsync(0);
      expect(read.wrapped.executions).toHaveLength(3);
      expect(read.wrapped.executions[1].ended).toBe(true);
      read.wrapped.executions[2].complete();
      await vi.advanceTimersByTimeAsync(60_000);
      expect(read.query.isFetching()).toBe(false);
      expect(settled.value).toBe('unanswered');
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('settles a fully cached refresh whose request ends before the wait first looks', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const read = mountById(async () => holding([cacheKey, directKey]));
    try {
      await vi.advanceTimersByTimeAsync(0);
      expect(read.wrapped.executions).toHaveLength(0);
      const sent = vi
        .spyOn(read.wrapped.client, 'executeQuery')
        // A source that ends at once, with no result.
        .mockImplementationOnce(() => empty as never);
      const settled = settledWith(read.query.refresh());
      await vi.advanceTimersByTimeAsync(60_000);
      expect(sent).toHaveBeenCalledTimes(1);
      expect(read.query.isFetching()).toBe(false);
      expect(settled.value).toBe('unanswered');
    } finally {
      read.dispose();
      vi.restoreAllMocks();
      vi.useRealTimers();
    }
  });

  it('settles a fully cached refresh whose request ends with no answer', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const read = mountById(async () => holding([cacheKey, directKey]));
    try {
      await vi.advanceTimersByTimeAsync(0);
      const refresh = read.query.refresh();
      expect(read.wrapped.executions).toHaveLength(1);
      read.wrapped.executions[0].complete();
      await expect(refresh).resolves.toBe('unanswered');
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('answers a refresh the server answers', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const read = mountById(async () => holding([cacheKey]));
    try {
      await vi.advanceTimersByTimeAsync(0);
      read.wrapped.executions[0].next(
        graphqlSoupPage({ items: [directOnly], next_cursor: null })
      );
      await vi.advanceTimersByTimeAsync(0);
      const refresh = read.query.refresh();
      read.wrapped.executions[1].next(
        graphqlSoupPage({ items: [directOnly], next_cursor: null })
      );
      await expect(refresh).resolves.toBe('answered');
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });
});

describe('a refresh read through the normalized cache exchange', () => {
  /** A cache with nothing in it, which writes whatever it is given. */
  const emptyCache = () =>
    ({
      readQuery: async () => ({ kind: 'miss' }),
      writeQuery: async () => ({
        revision: INITIAL_CACHE_REVISION,
        revisionAdvanced: true,
        changed: [],
        affectedOps: [],
        reset: false,
      }),
      onOpsAffected: () => () => {},
      onCacheGenerationChanged: () => () => {},
      onMutationSettled: () => () => {},
      onCacheChanged: () => () => {},
      teardown: async () => {},
      currentRevision: async () => INITIAL_CACHE_REVISION,
      claimNextMutation: async () => undefined,
      clientId: 'refresh-test-host',
    }) as unknown as CacheHost;

  it('answers when a page keeps the refresh’s answer through a failed reply the exchange does not apply', async () => {
    const { normalizedCacheExchange } = await vi.importActual<
      typeof import('../../../graphql-cache/exchange/normalized-cache-exchange')
    >('../../../graphql-cache/exchange/normalized-cache-exchange');
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const lifetime = new AbortController();
    const network = heldNetwork([
      networkRevalidationExchange(() => false),
      normalizedCacheExchange(emptyCache(), { signal: lifetime.signal }),
    ]);
    const { sends, respond } = network;
    const firstPage = (...items: unknown[]) =>
      graphqlSoupPage({ items, next_cursor: 'next' });
    const lastPage = () => graphqlSoupPage({ items: [], next_cursor: null });
    const read = mountById(async () => holding([cacheKey]));
    getGraphqlSoupClientMock.mockReturnValue(network.client);
    let other: { unsubscribe(): void } | undefined;
    try {
      await vi.advanceTimersByTimeAsync(0);
      respond(0, firstPage(newer, directOnly));
      await vi.advanceTimersByTimeAsync(0);
      const paging = read.query.fetchNextPage();
      respond(1, lastPage());
      await paging;

      const refresh = read.query.refresh();
      expect(sends).toHaveLength(3);
      respond(2, firstPage(newer));
      await vi.advanceTimersByTimeAsync(0);
      expect(sends).toHaveLength(4);
      // Another reader of the first page's key reads it again while the
      // refresh reads the second, and its reply has errors. The exchange
      // keeps the page's view, the refresh's answer, through that reply.
      other = network.readAgain(2);
      await vi.advanceTimersByTimeAsync(0);
      expect(sends).toHaveLength(5);
      sends[4].answer.next(
        makeResult(sends[4].operation, {
          data: firstPage(newer, directOnly),
          errors: [{ message: 'Preview unavailable' }],
        })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(read.query.fetchedRecords().map(({ id }) => id)).toEqual([
        newer.id,
      ]);
      respond(3, lastPage());
      await expect(refresh).resolves.toBe('answered');
    } finally {
      other?.unsubscribe();
      read.dispose();
      lifetime.abort();
      vi.useRealTimers();
    }
  });
});

describe('a direct refresh asked while another is out, or outliving a stop', () => {
  /**
   * A direct read that landed its first page, with a next page to read,
   * while the cache has not answered.
   */
  const landWithNext = async (
    options: Parameters<typeof mountById>[1] = {}
  ) => {
    const read = mountById(() => new Promise(() => {}), options);
    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
    read.network.executions[0].nextFromNetwork(
      graphqlSoupPage({ items: [newer, directOnly], next_cursor: 'next' })
    );
    await vi.advanceTimersByTimeAsync(0);
    return read;
  };

  it('reads a refresh asked while another is out after that one, once for all asked meanwhile', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const read = await landWithNext();
    try {
      const paging = read.query.fetchNextPage();
      read.network.executions[1].nextFromNetwork(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      await paging;
      const first = read.query.refresh();
      read.network.executions[2].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: 'next' })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(read.network.executions).toHaveLength(4);
      // Asked while the first reads its second page, which may predate the
      // writes that asked for these: they wait for it, then share one read.
      const second = read.query.refresh();
      const third = read.query.refresh();
      expect(read.network.executions).toHaveLength(4);
      read.network.executions[3].nextFromNetwork(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      await expect(first).resolves.toBe('answered');
      await vi.advanceTimersByTimeAsync(0);
      expect(read.network.executions).toHaveLength(5);
      read.network.executions[4].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: 'next' })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(read.network.executions).toHaveLength(6);
      read.network.executions[5].nextFromNetwork(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      await expect(second).resolves.toBe('answered');
      await expect(third).resolves.toBe('answered');
      expect(read.network.executions).toHaveLength(6);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('answers a resumed direct reader whose pages the server answers in any order', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const [enabled, setEnabled] = createSignal(true);
    const read = await landWithNext({ enabled });
    try {
      const paging = read.query.fetchNextPage();
      read.network.executions[1].nextFromNetwork(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      await paging;
      const refresh = read.query.refresh();
      expect(read.network.executions).toHaveLength(3);
      setEnabled(false);
      setEnabled(true);
      await vi.advanceTimersByTimeAsync(0);
      // The resumed reader sends both pages at once, and the second answers
      // first.
      expect(read.network.executions).toHaveLength(5);
      read.network.executions[4].nextFromNetwork(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      await vi.advanceTimersByTimeAsync(0);
      read.network.executions[3].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: 'next' })
      );
      await expect(refresh).resolves.toBe('answered');
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('keeps the deletion guard when only a read sent before it answers', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const read = mountById(() => new Promise(() => {}));
    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
    read.network.executions[0].nextFromNetwork(
      graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
    );
    await vi.advanceTimersByTimeAsync(0);
    const untrackReader = registerActiveGraphqlSoupQuery({
      isEnabled: read.query.isEnabled,
      refresh: read.query.refresh,
    });
    const deletion = createGraphqlSoupDeletion([directKey]);
    try {
      // A write's reread of the list goes out before the delete commits.
      const owner = read.network.executions[0].context.networkRevalidation;
      const rereading = owner?.revalidate({ run: (work) => work() });
      expect(read.network.executions).toHaveLength(2);
      deletion.settle([directKey]);
      expect(read.network.executions).toHaveLength(2);
      read.network.executions[1].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
      );
      await rereading;
      await vi.advanceTimersByTimeAsync(0);
      // The refresh reads after it, and its own request ends with no answer.
      expect(read.network.executions).toHaveLength(3);
      read.network.executions[2].complete();
      await vi.advanceTimersByTimeAsync(0);
      expect(deletion.keys()).toEqual([directKey]);
    } finally {
      untrackReader();
      read.dispose();
      deletion.release();
      vi.useRealTimers();
    }
  });

  it('keeps the deletion guard when a page shows only an earlier reread’s answer, and the refresh’s own read of it ends with nothing', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const read = await landWithNext();
    const untrackReader = registerActiveGraphqlSoupQuery({
      isEnabled: read.query.isEnabled,
      refresh: read.query.refresh,
    });
    const deletion = createGraphqlSoupDeletion([directKey]);
    try {
      const paging = read.query.fetchNextPage();
      read.network.executions[1].nextFromNetwork(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      await paging;
      // A write's reread of the list goes out before the delete commits.
      const owner = read.network.executions[0].context.networkRevalidation;
      const rereading = owner?.revalidate({ run: (work) => work() });
      expect(read.network.executions).toHaveLength(3);
      deletion.settle([directKey]);
      expect(read.network.executions).toHaveLength(3);
      read.network.executions[2].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: 'next' })
      );
      await vi.advanceTimersByTimeAsync(0);
      // The reread's second page goes out after the delete committed.
      expect(read.network.executions).toHaveLength(4);
      read.network.executions[3].nextFromNetwork(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      await rereading;
      await vi.advanceTimersByTimeAsync(0);
      // The refresh reads after it. Its first page now leads elsewhere, and
      // the read of where it leads ends with nothing, so the second page
      // still shows the reread's answer, not one the refresh read.
      expect(read.network.executions).toHaveLength(5);
      read.network.executions[4].nextFromNetwork(
        graphqlSoupPage({ items: [newer], next_cursor: 'moved' })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(read.network.executions).toHaveLength(6);
      expect(read.network.executions[5].variables).toMatchObject({
        input: { continuation: { cursor: 'moved' } },
      });
      read.network.executions[5].complete();
      await vi.advanceTimersByTimeAsync(0);
      expect(deletion.keys()).toEqual([directKey]);
    } finally {
      untrackReader();
      read.dispose();
      deletion.release();
      vi.useRealTimers();
    }
  });

  it('keeps the deletion guard when an earlier reread behind Load More answers, and the refresh’s own request ends with nothing', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const read = await landWithNext();
    const untrackReader = registerActiveGraphqlSoupQuery({
      isEnabled: read.query.isEnabled,
      refresh: read.query.refresh,
    });
    const deletion = createGraphqlSoupDeletion([directKey]);
    try {
      const paging = read.query.fetchNextPage();
      // A write's reread of the list, asked before the delete commits,
      // waits for Load More, and so goes out after it.
      const owner = read.network.executions[0].context.networkRevalidation;
      const rereading = owner?.revalidate({ run: (work) => work() });
      expect(read.network.executions).toHaveLength(2);
      deletion.settle([directKey]);
      expect(read.network.executions).toHaveLength(2);
      read.network.executions[1].nextFromNetwork(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      await paging;
      await vi.advanceTimersByTimeAsync(0);
      expect(read.network.executions).toHaveLength(3);
      read.network.executions[2].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
      );
      await rereading;
      await vi.advanceTimersByTimeAsync(0);
      // The refresh reads after the reread, and its request ends with no
      // answer: the reread's is not the refresh's.
      expect(read.network.executions).toHaveLength(4);
      read.network.executions[3].complete();
      await vi.advanceTimersByTimeAsync(0);
      expect(deletion.keys()).toEqual([directKey]);
    } finally {
      untrackReader();
      read.dispose();
      deletion.release();
      vi.useRealTimers();
    }
  });

  it('keeps the deletion guard when a page answered only before a stop', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const [enabled, setEnabled] = createSignal(true);
    const read = await landWithNext({ enabled });
    const untrackReader = registerActiveGraphqlSoupQuery({
      isEnabled: read.query.isEnabled,
      refresh: read.query.refresh,
    });
    const deletion = createGraphqlSoupDeletion([directKey]);
    try {
      const paging = read.query.fetchNextPage();
      read.network.executions[1].nextFromNetwork(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      await paging;
      deletion.settle([directKey]);
      read.network.executions[2].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: 'next' })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(read.network.executions).toHaveLength(4);
      setEnabled(false);
      setEnabled(true);
      await vi.advanceTimersByTimeAsync(0);
      // The resumed reader's first page ends with no answer; only its
      // second answers.
      expect(read.network.executions).toHaveLength(6);
      read.network.executions[4].complete();
      read.network.executions[5].nextFromNetwork(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(deletion.keys()).toEqual([directKey]);
    } finally {
      untrackReader();
      read.dispose();
      deletion.release();
      vi.useRealTimers();
    }
  });

  it('keeps the deletion guard while only a read another reader of its key sent earlier answers', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const sends: Array<{
      operation: Operation;
      answer: Subject<OperationResult>;
    }> = [];
    const client = createClient({
      url: 'http://test/graphql',
      exchanges: [
        networkRevalidationExchange(),
        () => (operations$) =>
          pipe(
            operations$,
            mergeMap((operation) => {
              if (operation.kind === 'teardown') return empty;
              const answer = makeSubject<OperationResult>();
              sends.push({ operation, answer });
              return answer.source;
            })
          ),
      ],
    });
    const respond = (index: number, data: unknown) =>
      sends[index].answer.next({
        operation: sends[index].operation,
        data,
        stale: false,
        hasNext: false,
      });
    const lastPage = (...items: unknown[]) =>
      graphqlSoupPage({ items, next_cursor: null });
    const read = mountById(() => new Promise(() => {}));
    getGraphqlSoupNetworkClientMock.mockReturnValue(client);
    const untrackReader = registerActiveGraphqlSoupQuery({
      isEnabled: read.query.isEnabled,
      refresh: read.query.refresh,
    });
    const deletion = createGraphqlSoupDeletion([directKey]);
    let other: { unsubscribe(): void } | undefined;
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      expect(sends).toHaveLength(1);
      respond(0, lastPage(newer, directOnly));
      await vi.advanceTimersByTimeAsync(0);
      expect(ids(read)).toEqual(['cached', 'direct-only']);
      // Another reader of the same key reads it before the refresh is asked.
      const { operation } = sends[0];
      other = client
        .executeQuery(createRequest(operation.query, operation.variables), {
          ...operation.context,
          requestPolicy: 'network-only',
        })
        .subscribe(() => {});
      await vi.advanceTimersByTimeAsync(0);
      expect(sends).toHaveLength(2);
      deletion.settle([directKey]);
      await vi.advanceTimersByTimeAsync(0);
      expect(sends).toHaveLength(3);
      // urql hands that earlier answer to this reader too, which settles
      // its refresh with no answer of its own.
      respond(1, lastPage(newer, directOnly));
      await vi.advanceTimersByTimeAsync(0);
      expect(deletion.keys()).toEqual([directKey]);
      respond(2, lastPage(newer));
      await vi.advanceTimersByTimeAsync(0);
      expect(deletion.keys()).toEqual([directKey]);
      // The deletion reads again, and that read's own answer releases it.
      await vi.advanceTimersByTimeAsync(1_000);
      expect(sends).toHaveLength(4);
      respond(3, lastPage(newer));
      await vi.advanceTimersByTimeAsync(0);
      expect(deletion.keys()).toEqual([]);
    } finally {
      other?.unsubscribe();
      untrackReader();
      read.dispose();
      deletion.release();
      vi.useRealTimers();
    }
  });

  it.each([
    { replies: 'its answer', withErrors: false },
    { replies: 'an answer with errors', withErrors: true },
  ])(
    'keeps the deletion guard when an earlier read another reader of its key sent replaces a page the refresh had answered with $replies',
    async ({ withErrors }) => {
      vi.useFakeTimers({
        toFake: ['setTimeout', 'clearTimeout', 'performance'],
      });
      const network = heldNetwork();
      const { sends, respond } = network;
      const firstPage = (...items: unknown[]) =>
        graphqlSoupPage({ items, next_cursor: 'next' });
      const lastPage = (...items: unknown[]) =>
        graphqlSoupPage({ items, next_cursor: null });
      const read = mountById(() => new Promise(() => {}));
      getGraphqlSoupNetworkClientMock.mockReturnValue(network.client);
      const untrackReader = registerActiveGraphqlSoupQuery({
        isEnabled: read.query.isEnabled,
        refresh: read.query.refresh,
      });
      const deletion = createGraphqlSoupDeletion([directKey]);
      let other: { unsubscribe(): void } | undefined;
      try {
        await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
        respond(0, firstPage(newer, directOnly));
        await vi.advanceTimersByTimeAsync(0);
        const paging = read.query.fetchNextPage();
        respond(1, lastPage());
        await paging;
        expect(ids(read)).toEqual(['cached', 'direct-only']);
        // Another reader of the first page's key reads it again.
        other = network.readAgain(0);
        await vi.advanceTimersByTimeAsync(0);
        expect(sends).toHaveLength(3);
        deletion.settle([directKey]);
        await vi.advanceTimersByTimeAsync(0);
        expect(sends).toHaveLength(4);
        respond(3, firstPage(newer));
        await vi.advanceTimersByTimeAsync(0);
        expect(sends).toHaveLength(5);
        // The other reader's earlier read answers after the refresh's own, and
        // urql hands it to this reader too: the first page shows the deleted
        // channel again, so the refresh's answer to it no longer stands. An
        // error on one of its fields still leaves its rows on the page.
        network.answer(2, {
          data: firstPage(newer, directOnly),
          ...(withErrors
            ? {
                error: new CombinedError({
                  graphQLErrors: [{ message: 'Preview unavailable' }],
                }),
              }
            : {}),
        });
        await vi.advanceTimersByTimeAsync(0);
        respond(4, lastPage());
        await vi.advanceTimersByTimeAsync(0);
        expect(deletion.keys()).toEqual([directKey]);
        expect(ids(read)).toEqual(['cached']);
      } finally {
        other?.unsubscribe();
        untrackReader();
        read.dispose();
        deletion.release();
        vi.useRealTimers();
      }
    }
  );

  it('answers when a page a changed cursor replaces is handed an earlier read after its replacement answered', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const network = heldNetwork();
    const { sends, respond } = network;
    const read = mountById(() => new Promise(() => {}));
    getGraphqlSoupNetworkClientMock.mockReturnValue(network.client);
    let other: { unsubscribe(): void } | undefined;
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      respond(0, graphqlSoupPage({ items: [newer], next_cursor: 'old' }));
      await vi.advanceTimersByTimeAsync(0);
      const paging = read.query.fetchNextPage();
      respond(1, graphqlSoupPage({ items: [directOnly], next_cursor: null }));
      await paging;
      // Another reader of the second page's key reads it again.
      other = network.readAgain(1);
      await vi.advanceTimersByTimeAsync(0);
      expect(sends).toHaveLength(3);
      const refreshing = read.query.refresh();
      expect(sends).toHaveLength(4);
      // The first page's answer moves the second page's cursor: a
      // replacement reads it while the old page stays on screen.
      respond(3, graphqlSoupPage({ items: [newer], next_cursor: 'moved' }));
      await vi.advanceTimersByTimeAsync(0);
      expect(sends).toHaveLength(5);
      respond(4, graphqlSoupPage({ items: [directOnly], next_cursor: null }));
      // Before the replacement takes its place, the old page is handed the
      // other reader's earlier read.
      respond(2, graphqlSoupPage({ items: [directOnly], next_cursor: null }));
      await expect(refreshing).resolves.toBe('answered');
    } finally {
      other?.unsubscribe();
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('keeps the floor of a refresh that starts while a refetch a reset cancelled unwinds', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const read = await landWithNext();
    try {
      const paging = read.query.fetchNextPage();
      // A write's reread waits for Load More; the reset cancels both.
      const owner = read.network.executions[0].context.networkRevalidation;
      const rereading = owner?.revalidate({ run: (work) => work() });
      expect(read.network.executions).toHaveLength(2);
      read.query.resetToInitialPage();
      const refreshing = read.query.refresh();
      expect(read.network.executions).toHaveLength(3);
      let reread = false;
      const rereadDone = (async () => {
        await rereading;
        reread = true;
      })();
      await vi.advanceTimersByTimeAsync(0);
      await paging;
      // The cancelled reread waits for the refresh's read, which went out
      // after the write; the refresh's own whole answer answers both.
      const beforeAnswer = { reread, sends: read.network.executions.length };
      read.network.executions[2].nextFromNetwork(
        graphqlSoupPage({ items: [newer], next_cursor: null })
      );
      await expect(refreshing).resolves.toBe('answered');
      await rereadDone;
      expect({ beforeAnswer, sends: read.network.executions.length }).toEqual({
        beforeAnswer: { reread: false, sends: 3 },
        sends: 3,
      });
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('keeps the deletion guard when the read a resumed reader sends ends without the server’s answer', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const [enabled, setEnabled] = createSignal(true);
    const read = await landWithNext({ enabled });
    const untrackReader = registerActiveGraphqlSoupQuery({
      isEnabled: read.query.isEnabled,
      refresh: read.query.refresh,
    });
    const deletion = createGraphqlSoupDeletion([directKey]);
    try {
      deletion.settle([directKey]);
      expect(read.network.executions).toHaveLength(2);
      setEnabled(false);
      setEnabled(true);
      await vi.advanceTimersByTimeAsync(0);
      expect(read.network.executions).toHaveLength(3);
      expect(read.network.executions[1].ended).toBe(true);
      // The resumed reader's request ends with no result.
      read.network.executions[2].complete();
      await vi.advanceTimersByTimeAsync(0);
      expect(read.query.isEnabled()).toBe(true);
      expect(deletion.keys()).toEqual([directKey]);
    } finally {
      untrackReader();
      read.dispose();
      deletion.release();
      vi.useRealTimers();
    }
  });
});
