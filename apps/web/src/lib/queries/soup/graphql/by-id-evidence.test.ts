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

describe('records a landed direct read hides, as its pages and the cache move', () => {
  it('hides a record the server left out while the cache still had an older row, once a new owner lacks it', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const held = { keys: [cacheKey], revision: REVISION_0 };
    const first = deferred<void>();
    let replacement: ReturnType<typeof deferred<void>> | undefined;
    const read = mountById(async () => {
      await first.promise;
      await replacement?.promise;
      return holding(held.keys, held.revision);
    });
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
      );
      first.resolve();
      await vi.advanceTimersByTimeAsync(0);
      const catchUp = read.wrapped.executions[0];
      // An older copy of the record reached the cache before the catch-up
      // answered.
      held.keys = [cacheKey, directKey];
      held.revision = REVISION_1;
      await changeCache(read);
      expect(ids(read)).toEqual(['cached', 'direct-only']);
      const written = deferred<string>();
      catchUp.next(graphqlSoupPage({ items: [], next_cursor: null }), {
        source: 'live-network',
        persistence: written.promise,
      });
      await vi.advanceTimersByTimeAsync(0);
      written.resolve(REVISION_1);
      await vi.advanceTimersByTimeAsync(0);
      // The cache's row still shows.
      expect(ids(read)).toEqual(['cached', 'direct-only']);
      // A new owner that never had the record.
      held.keys = [cacheKey];
      replacement = deferred<void>();
      await changeOwner(read);
      expect(ids(read)).toEqual(['cached']);
      replacement.resolve();
      await vi.advanceTimersByTimeAsync(0);
      expect(ids(read)).toEqual(['cached']);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('hides a record the cache dropped before the next page brought it', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const first = deferred<void>();
    const held = { keys: [cacheKey, directKey], revision: REVISION_0 };
    const read = mountById(
      async () => {
        await first.promise;
        return holding(held.keys, held.revision);
      },
      { limit: 1 }
    );
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [cached], next_cursor: 'next' })
      );
      first.resolve();
      await vi.advanceTimersByTimeAsync(0);
      expect(ids(read)).toEqual(['cached', 'direct-only']);
      const paging = read.query.fetchNextPage();
      // Deleted in another tab while the next page is out.
      held.keys = [cacheKey];
      held.revision = REVISION_1;
      await changeCache(read);
      expect(ids(read)).toEqual(['cached']);
      read.network.executions[1].nextFromNetwork(
        graphqlSoupPage({ items: [directOnly], next_cursor: null })
      );
      await paging;
      await vi.advanceTimersByTimeAsync(0);
      expect(ids(read)).toEqual(['cached']);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('shows a record that left the cache’s window once the next page brings it and the cache matches it', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const first = deferred<void>();
    let outranked = false;
    const read = mountById(
      async (args) => {
        await first.promise;
        if (!outranked) return holding([directKey]);
        // The cache matches the read's own records one by one.
        return args.baseline?.some(({ key }) => key === directKey)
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
      // A newer record fills the cache's one-row window.
      outranked = true;
      await changeCache(read);
      expect(ids(read)).toEqual(['cached']);
      const paging = read.query.fetchNextPage();
      read.network.executions[1].nextFromNetwork(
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

  it('shows a record that left the cache’s window while the cache matches it without a row, and hides it once the cache leaves it out', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const first = deferred<void>();
    const matched = deferred<void>();
    const state = { outranked: false, removed: false };
    const read = mountById(
      async (args) => {
        await first.promise;
        if (!state.outranked) return holding([directKey]);
        if (state.removed) return holding([cacheKey], '2');
        if (!args.baseline?.some(({ key }) => key === directKey))
          return holding([cacheKey], REVISION_1);
        await matched.promise;
        // The cache keeps the read's own key, but has no row it can select.
        return {
          ...holding([cacheKey], REVISION_1),
          keys: [cacheKey, directKey],
          retainedKeys: [directKey],
        };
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
      // A newer record fills the cache's one-row window.
      state.outranked = true;
      await changeCache(read);
      expect(ids(read)).toEqual(['cached']);
      const paging = read.query.fetchNextPage();
      read.network.executions[1].nextFromNetwork(
        graphqlSoupPage({ items: [directOnly], next_cursor: null })
      );
      await paging;
      await vi.advanceTimersByTimeAsync(0);
      matched.resolve();
      await vi.advanceTimersByTimeAsync(0);
      expect(ids(read)).toEqual(['cached', 'direct-only']);
      // Removed in another tab: the cache stops matching it.
      state.removed = true;
      for (const update of [...read.revisions]) update('2');
      await vi.advanceTimersByTimeAsync(0);
      expect(ids(read)).toEqual(['cached']);
    } finally {
      matched.resolve();
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('shows a record a catch-up found gone once a newer cache row shows it, and asks for it after an owner change', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const first = deferred<void>();
    const restored = {
      ...directOnly,
      channelName: 'restored',
      updatedAt: '2026-01-04T00:00:00Z',
    };
    let stage: 'missing' | 'old' | 'restored' | 'new-owner' = 'missing';
    const read = mountById(async () => {
      await first.promise;
      if (stage === 'missing') return holding([cacheKey]);
      if (stage === 'new-owner') return holding([cacheKey], '2');
      const answer = holding(
        [cacheKey, directKey],
        stage === 'old' ? REVISION_1 : '2'
      );
      if (stage === 'old') return answer;
      return {
        ...answer,
        upserts: answer.upserts.map((row) =>
          row.recordKey === directKey ? { ...row, record: restored } : row
        ),
      };
    });
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
      );
      first.resolve();
      await vi.advanceTimersByTimeAsync(0);
      const catchUp = read.wrapped.executions[0];
      // An older copy of the record reached the cache before the catch-up
      // answered without it.
      stage = 'old';
      await changeCache(read);
      catchUp.next(graphqlSoupPage({ items: [], next_cursor: null }));
      await vi.advanceTimersByTimeAsync(0);
      expect(ids(read)).toEqual(['cached', 'direct-only']);
      // The cache heard of the record since: a newer row.
      stage = 'restored';
      for (const update of [...read.revisions]) update('2');
      await vi.advanceTimersByTimeAsync(0);
      expect(
        read.query.data()?.find(({ id }) => id === 'direct-only')
      ).toMatchObject({ channelName: 'restored' });
      // A new owner that never had the record asks for it again.
      stage = 'new-owner';
      await changeOwner(read);
      expect(ids(read)).toContain('direct-only');
      expect(read.wrapped.executions).toHaveLength(2);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('lets a refresh queued behind a Load More supersede a removal the cache learned before it went out', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const first = deferred<void>();
    const held = { keys: [cacheKey, directKey], revision: REVISION_0 };
    const read = mountById(async () => {
      await first.promise;
      return holding(held.keys, held.revision);
    });
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: 'next' })
      );
      first.resolve();
      await vi.advanceTimersByTimeAsync(0);
      const paging = read.query.fetchNextPage();
      const refreshing = read.query.refresh();
      expect(read.network.executions).toHaveLength(2);
      // Removed while the refresh still waits for the Load More.
      held.keys = [cacheKey];
      held.revision = REVISION_1;
      await changeCache(read);
      expect(ids(read)).toEqual(['cached']);
      read.network.executions[1].nextFromNetwork(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      await paging;
      await vi.advanceTimersByTimeAsync(0);
      // The refresh's request goes out now, and the server has the record.
      expect(read.network.executions).toHaveLength(3);
      read.network.executions[2].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
      );
      await refreshing;
      await vi.advanceTimersByTimeAsync(0);
      expect(ids(read)).toEqual(['cached', 'direct-only']);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('does not take a first page still streaming as the refresh’s answer', async () => {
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
      const page = graphqlSoupPage({
        items: [newer, directOnly],
        next_cursor: null,
      });
      read.network.executions[0].nextFromNetwork(page);
      first.resolve();
      await vi.advanceTimersByTimeAsync(0);
      held.keys = [cacheKey];
      held.revision = REVISION_1;
      await changeCache(read);
      const refreshing = read.query.refresh();
      // Part of the answer; the rest is still coming.
      read.network.executions[1].nextFromNetwork(page, { hasNext: true });
      expect(read.query.isFetching()).toBe(true);
      // Stopped before the rest of the answer.
      setEnabled(false);
      const outcome = await refreshing;
      setEnabled(true);
      await vi.advanceTimersByTimeAsync(0);
      expect(ids(read)).toEqual(['cached']);
      expect(outcome).toBe('unanswered');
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
