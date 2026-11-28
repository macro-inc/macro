// What a landed direct read keeps hidden as the cache's answers, its
// catch-ups and its owner change, and an explicit refresh whose reader ends
// while it waits.
import type { OperationResult } from '@urql/core';
import { createSignal } from 'solid-js';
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

describe('an explicit refresh whose reader ends while it waits', () => {
  const settledFlag = (refreshing: Promise<void>) => {
    const state = { settled: false, watched: Promise.resolve() };
    const watch = async () => {
      try {
        await refreshing;
      } catch {
        // A rejected refresh has settled too.
      }
      state.settled = true;
    };
    state.watched = watch();
    return state;
  };

  it('settles when a fully cached read ends', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const read = mountById(async () => holding([cacheKey, directKey]));
    try {
      await vi.advanceTimersByTimeAsync(0);
      const state = settledFlag(read.query.refresh());
      expect(read.wrapped.executions).toHaveLength(1);
      read.dispose();
      await vi.advanceTimersByTimeAsync(0);
      expect(state.settled).toBe(true);
      expect(read.wrapped.executions[0]?.ended).toBe(true);
    } finally {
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
      const state = settledFlag(read.query.refresh());
      expect(read.wrapped.executions).toHaveLength(1);
      replaced = true;
      for (const changed of [...read.generations])
        if (read.generations.has(changed)) changed();
      read.dispose();
      replacement.resolve();
      await vi.advanceTimersByTimeAsync(0);
      expect(state.settled).toBe(true);
    } finally {
      vi.useRealTimers();
    }
  });
});
