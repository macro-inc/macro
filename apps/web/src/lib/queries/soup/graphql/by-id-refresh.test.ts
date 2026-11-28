// An explicit refresh of a landed direct read: what it supersedes when
// paused or queued behind a next page, and how it settles when its reader
// ends, stops or leaves its scope while it waits.
import { fireAndForget } from '@core/util/fireAndForget';
import type { OperationResult } from '@urql/core';
import { createEffect, createRoot, createSignal } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';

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

import { CACHE_READ_DEADLINE_MS } from '../../cache-read';
import { registerActiveGraphqlSoupQuery } from './active-queries';
import {
  cached,
  cacheKey,
  changeCache,
  deferred,
  directKey,
  directOnly,
  graphqlSoupPage,
  holding,
  mountById,
  newer,
  REVISION_0,
  REVISION_1,
} from './by-id-read.test-helpers';
import { createGraphqlSoupDeletion } from './optimistic-deletions';

const ids = (read: ReturnType<typeof mountById>) =>
  read.query.data()?.map(({ id }) => id);

describe('records a landed direct read hides, through a paused refresh', () => {
  it('keeps a removed record out after a refresh paused after its first page', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const [paused, setPaused] = createSignal(false);
    const first = deferred<void>();
    const held = { keys: [cacheKey, directKey], revision: REVISION_0 };
    const read = mountById(
      async () => {
        await first.promise;
        return holding(held.keys, held.revision);
      },
      { limit: 1, networkPaused: paused }
    );
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [newer], next_cursor: 'next' })
      );
      await vi.advanceTimersByTimeAsync(0);
      const paging = read.query.fetchNextPage();
      read.network.executions
        .at(-1)
        ?.nextFromNetwork(
          graphqlSoupPage({ items: [directOnly], next_cursor: null })
        );
      await paging;
      first.resolve();
      await vi.advanceTimersByTimeAsync(0);
      // Deleted in another tab.
      held.keys = [cacheKey];
      held.revision = REVISION_1;
      await changeCache(read);
      expect(ids(read)).toEqual(['cached']);
      const refreshing = read.query.refresh();
      read.network.executions
        .at(-1)
        ?.nextFromNetwork(
          graphqlSoupPage({ items: [newer], next_cursor: 'next' })
        );
      await vi.advanceTimersByTimeAsync(0);
      const second = read.network.executions.at(-1);
      expect(second?.variables).toMatchObject({
        input: { continuation: { cursor: 'next' } },
      });
      // The reader pauses before the server answers the second page again.
      setPaused(true);
      await refreshing;
      expect(second?.ended).toBe(true);
      setPaused(false);
      await vi.advanceTimersByTimeAsync(0);
      expect(ids(read)).toEqual(['cached']);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });
});

describe('records a landed direct read hides, through a refresh queued behind a next page', () => {
  it('keeps a removed record out when the refresh is cancelled after its first page', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const [enabled, setEnabled] = createSignal(true);
    const first = deferred<void>();
    const held = { keys: [cacheKey, directKey], revision: REVISION_0 };
    const read = mountById(
      async () => {
        await first.promise;
        return holding(held.keys, held.revision);
      },
      { enabled }
    );
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: 'next' })
      );
      first.resolve();
      await vi.advanceTimersByTimeAsync(0);
      // Deleted in another tab.
      held.keys = [cacheKey];
      held.revision = REVISION_1;
      await changeCache(read);
      expect(ids(read)).toEqual(['cached']);
      // Load More is in flight, so the refresh waits behind it.
      const paging = read.query.fetchNextPage();
      const refreshing = read.query.refresh();
      expect(read.network.executions).toHaveLength(2);
      read.network.executions[1].nextFromNetwork(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      await paging;
      await vi.advanceTimersByTimeAsync(0);
      // The refresh reads the first page again, then the second.
      read.network.executions[2].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: 'next' })
      );
      await vi.advanceTimersByTimeAsync(0);
      const second = read.network.executions[3];
      expect(second?.variables).toMatchObject({
        input: { continuation: { cursor: 'next' } },
      });
      // Disabling the reader cancels the refresh before its second page.
      setEnabled(false);
      await refreshing;
      expect(second?.ended).toBe(true);
      setEnabled(true);
      await vi.advanceTimersByTimeAsync(0);
      expect(ids(read)).toEqual(['cached']);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });
});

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
    fireAndForget(watch(), 'by-id-evidence-test');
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
    const first = deferred<void>();
    const read = mountById(
      async () => {
        await first.promise;
        return holding([cacheKey, directKey]);
      },
      { enabled }
    );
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
      first.resolve();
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
    const first = deferred<void>();
    const read = mountById(async () => {
      await first.promise;
      return holding([cacheKey, directKey]);
    });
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
      first.resolve();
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
    const first = deferred<void>();
    const held = { keys: [directKey], revision: REVISION_0 };
    const read = mountById(
      async () => {
        await first.promise;
        return holding(held.keys, held.revision);
      },
      { enabled, limit: 1 }
    );
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [directOnly], next_cursor: 'next' })
      );
      first.resolve();
      await vi.advanceTimersByTimeAsync(0);
      held.keys = [cacheKey];
      held.revision = REVISION_1;
      await changeCache(read);
      expect(ids(read)).toEqual(['cached']);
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
      expect(ids(read)).toEqual(['cached']);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('keeps the deletion guard when a pagination reset cancels a refresh queued behind a Load More', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const first = deferred<void>();
    const read = mountById(async () => {
      await first.promise;
      return holding([cacheKey, directKey]);
    });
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
      first.resolve();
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

describe('a direct refresh asked while another is out, or outliving a stop', () => {
  /** A direct read that landed its first page, with a next page to read. */
  const landWithNext = async (
    options: Parameters<typeof mountById>[1] = {}
  ) => {
    const gate = deferred<void>();
    const read = mountById(async () => {
      await gate.promise;
      return holding([cacheKey, directKey]);
    }, options);
    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
    read.network.executions[0].nextFromNetwork(
      graphqlSoupPage({ items: [newer, directOnly], next_cursor: 'next' })
    );
    gate.resolve();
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
