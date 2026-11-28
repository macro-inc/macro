// What a landed direct read keeps hidden as the cache's answers, its
// catch-ups and its owner change, and an explicit refresh whose reader ends
// while it waits.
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
  cacheKey,
  changeCache,
  changeOwner,
  deferred,
  directKey,
  directOnly,
  graphqlSoupPage,
  holding,
  landWithCacheHolding,
  mountById,
  newer,
  REVISION_0,
  REVISION_1,
} from './by-id-read.test-helpers';
import { createGraphqlSoupDeletion } from './optimistic-deletions';

const ids = (read: ReturnType<typeof mountById>) =>
  read.query.data()?.map(({ id }) => id);

describe('records a landed direct read hides', () => {
  it('keeps a removed record out after a refresh its reader cancelled', async () => {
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
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
      );
      first.resolve();
      await vi.advanceTimersByTimeAsync(0);
      // Deleted in another tab.
      held.keys = [cacheKey];
      held.revision = REVISION_1;
      await changeCache(read);
      expect(ids(read)).toEqual(['cached']);
      const refreshing = read.query.refresh();
      const request = read.network.executions.at(-1);
      expect(request?.ended).toBe(false);
      // Disabling the reader cancels the refresh before the server answers.
      setEnabled(false);
      await refreshing;
      expect(request?.ended).toBe(true);
      setEnabled(true);
      await vi.advanceTimersByTimeAsync(0);
      expect(ids(read)).toEqual(['cached']);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('keeps out a record the cache removed after the refresh request went out', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const held = { keys: [cacheKey, directKey], revision: REVISION_0 };
    const read = await landWithCacheHolding(held);
    try {
      const refreshing = read.query.refresh();
      const request = read.network.executions.at(-1);
      expect(request?.ended).toBe(false);
      // Deleted in another tab while the server computes its answer.
      held.keys = [cacheKey];
      held.revision = REVISION_1;
      await changeCache(read);
      expect(ids(read)).toEqual(['cached']);
      request?.nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
      );
      await refreshing;
      await vi.advanceTimersByTimeAsync(0);
      expect(ids(read)).toEqual(['cached']);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('shows a record the server left out once the cache shows it, and asks for it after an owner change', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const held = { keys: [cacheKey], revision: REVISION_0 };
    const read = await landWithCacheHolding(held);
    try {
      read.wrapped.executions[0].next(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(ids(read)).toEqual(['cached']);
      // The viewer rejoined it: the cache shows its row again.
      held.keys = [cacheKey, directKey];
      held.revision = REVISION_1;
      await changeCache(read);
      expect(ids(read)).toEqual(['cached', 'direct-only']);
      // The new owner has not heard of it: its direct copy shows, and the
      // cache reads it.
      held.keys = [cacheKey];
      await changeOwner(read);
      expect(ids(read)).toEqual(['cached', 'direct-only']);
      expect(read.wrapped.executions).toHaveLength(2);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('keeps a record that only left the cache’s bounded window', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const first = deferred<void>();
    let stage: 'only-b' | 'a-outranks-b' | 'replacement-lacks-b' = 'only-b';
    const read = mountById(
      async (args) => {
        await first.promise;
        if (stage === 'only-b') return holding([directKey]);
        const baselineHasB = args.baseline?.some(
          ({ key }) => key === directKey
        );
        return stage === 'a-outranks-b' && baselineHasB
          ? holding([cacheKey, directKey], REVISION_1)
          : holding([cacheKey], REVISION_1);
      },
      { limit: 1 }
    );
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [newer], next_cursor: 'next' })
      );
      first.resolve();
      await vi.advanceTimersByTimeAsync(0);
      expect(ids(read)).toContain('direct-only');
      // One record fills the cache's one-row window; B is still the viewer's.
      stage = 'a-outranks-b';
      await changeCache(read);
      expect(ids(read)).toEqual(['cached']);
      // A new owner lacks B, and the server's next page has it.
      stage = 'replacement-lacks-b';
      await changeOwner(read);
      const paging = read.query.fetchNextPage();
      read.network.executions
        .at(-1)
        ?.nextFromNetwork(
          graphqlSoupPage({ items: [directOnly], next_cursor: null })
        );
      await paging;
      await vi.advanceTimersByTimeAsync(0);
      expect(ids(read)).toEqual(['cached', 'direct-only']);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });
});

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
  const outcomeOf = (refreshing: Promise<void>) => {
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
