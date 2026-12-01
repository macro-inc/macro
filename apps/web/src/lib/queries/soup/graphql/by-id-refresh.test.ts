// An explicit refresh of a by-ID read: how it settles when its reader ends,
// stops or leaves its scope while it waits, and when it reads through the
// cache.
import { fireAndForget } from '@core/util/fireAndForget';
import type { OperationResult } from '@urql/core';
import { createEffect, createRoot, createSignal } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import { empty } from 'wonka';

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

import { TRACE_PARENT_CONTEXT_KEY } from '../../../urql-solid/trace-parent-exchange';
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
  recoverAfterWrite,
} from './by-id-read.test-helpers';

const ids = (read: ReturnType<typeof mountById>) =>
  read.query.data()?.map(({ id }) => id);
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
    try {
      await vi.advanceTimersByTimeAsync(0);
      expect(read.wrapped.executions).toHaveLength(0);
      // The delete committed: the guard holds until the reader's server read.
      const recovery = recoverAfterWrite();
      expect(read.wrapped.executions).toHaveLength(1);
      setEnabled(false);
      expect(read.wrapped.executions[0].ended).toBe(true);
      setEnabled(true);
      await vi.advanceTimersByTimeAsync(0);
      expect(read.wrapped.executions).toHaveLength(2);
      expect(read.wrapped.executions[1].ended).toBe(false);
      expect(recovery.recovered).toBe(false);
      read.wrapped.executions[1].next(
        graphqlSoupPage({ items: [newer], next_cursor: null })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(recovery.recovered).toBe(true);
    } finally {
      untrackReader();
      read.dispose();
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
    try {
      await vi.advanceTimersByTimeAsync(0);
      const recovery = recoverAfterWrite();
      expect(read.wrapped.executions).toHaveLength(1);
      setEnabled(false);
      expect(read.wrapped.executions[0].ended).toBe(true);
      queueMicrotask(() => setEnabled(true));
      await vi.advanceTimersByTimeAsync(0);
      expect(read.query.isEnabled()).toBe(true);
      expect(recovery.recovered).toBe(false);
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
      expect(recovery.recovered).toBe(true);
    } finally {
      untrackReader();
      read.dispose();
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
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
      );
      // The cache has not answered: the direct pages show.
      await vi.advanceTimersByTimeAsync(0);
      const recovery = recoverAfterWrite();
      expect(read.network.executions).toHaveLength(2);
      setEnabled(false);
      setEnabled(true);
      await vi.advanceTimersByTimeAsync(0);
      expect(read.network.executions[1].ended).toBe(true);
      expect(read.network.executions[2].ended).toBe(false);
      expect(recovery.recovered).toBe(false);
      read.network.executions[2].nextFromNetwork(
        graphqlSoupPage({ items: [newer], next_cursor: null })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(recovery.recovered).toBe(true);
    } finally {
      untrackReader();
      read.dispose();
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
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
      );
      // The cache has not answered: the direct pages show.
      await vi.advanceTimersByTimeAsync(0);
      const recovery = recoverAfterWrite();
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
      expect(recovery.recovered).toBe(false);
    } finally {
      untrackReader();
      read.dispose();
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
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: 'next' })
      );
      // The cache has not answered: the direct pages show.
      await vi.advanceTimersByTimeAsync(0);
      const paging = read.query.fetchNextPage();
      const recovery = recoverAfterWrite();
      // The refresh waits behind the Load More.
      expect(read.network.executions).toHaveLength(2);
      // The reset cancels both before the refresh's request goes out.
      read.query.resetToInitialPage();
      await paging;
      await vi.advanceTimersByTimeAsync(0);
      expect(read.network.executions[1].ended).toBe(true);
      expect(recovery.recovered).toBe(false);
      // The refresh reads again; the server's answer releases the guard.
      const reread = read.network.executions[2];
      expect(reread?.ended).toBe(false);
      reread.nextFromNetwork(
        graphqlSoupPage({ items: [newer], next_cursor: null })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(recovery.recovered).toBe(true);
    } finally {
      untrackReader();
      read.dispose();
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
    try {
      await vi.advanceTimersByTimeAsync(0);
      const recovery = recoverAfterWrite();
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
      expect(recovery.recovered).toBe(false);
      // The refresh reads the new scope; its answer releases the guard.
      for (const execution of read.wrapped.executions)
        if (!execution.ended)
          execution.next(
            graphqlSoupPage({ items: [newer], next_cursor: null })
          );
      await vi.advanceTimersByTimeAsync(0);
      expect(recovery.recovered).toBe(true);
    } finally {
      untrackReader();
      read.dispose();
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
      const recovery = recoverAfterWrite();
      await vi.advanceTimersByTimeAsync(0);
      expect(recovery.recovered).toBe(true);
      untrackReader();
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
    try {
      await vi.advanceTimersByTimeAsync(0);
      const recovery = recoverAfterWrite();
      expect(read.wrapped.executions).toHaveLength(1);
      setLimit(undefined);
      await vi.advanceTimersByTimeAsync(0);
      expect(read.wrapped.executions[0].ended).toBe(true);
      setLimit(3);
      await vi.advanceTimersByTimeAsync(0);
      expect(read.query.isEnabled()).toBe(true);
      other.resolve();
      await vi.advanceTimersByTimeAsync(0);
      expect(recovery.recovered).toBe(false);
    } finally {
      untrackOther();
      untrackReader();
      other.resolve();
      read.dispose();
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

  it('joins a traced refresh only while it waits', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const [enabled, setEnabled] = createSignal(true);
    const read = mountById(async () => holding([cacheKey, directKey]), {
      enabled,
    });
    const entered = vi.fn();
    const trace = {
      run<T>(work: () => T): T {
        entered();
        return work();
      },
    };
    try {
      await vi.advanceTimersByTimeAsync(0);
      expect(read.wrapped.executions).toHaveLength(0);
      // A stopped reader's refresh settles before its request goes out.
      setEnabled(false);
      await expect(read.query.refresh(trace)).resolves.toBe('unanswered');
      expect(read.wrapped.executions).toHaveLength(0);
      setEnabled(true);
      await vi.advanceTimersByTimeAsync(0);
      expect(read.wrapped.executions).toHaveLength(1);
      const parent =
        read.wrapped.executions[0].context[TRACE_PARENT_CONTEXT_KEY];
      // The chain's first request still names the refresh's trace, which ended.
      expect(parent).toBeDefined();
      parent?.run(() => {});
      expect(entered).not.toHaveBeenCalled();
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });
});
