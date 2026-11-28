// What a landed direct read keeps hidden as the cache's answers, its
// catch-ups and its owner change, and an explicit refresh whose reader ends
// while it waits.
import { fireAndForget } from '@core/util/fireAndForget';
import { CombinedError, type OperationResult } from '@urql/core';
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

/**
 * A by-ID read of one record per page whose cache first held only
 * `direct-only`, then dropped it from its window before Load More brought it.
 * The cache's evaluation of the page with it waits for `answer`: the cache
 * leaves it out (`displaced`), matches it without a row (`retained`), or
 * fails.
 */
async function landDisplacedNextPage() {
  const first = deferred<void>();
  const evaluation = deferred<void>();
  let stage: 'original' | 'displaced' | 'retained' | 'failed' = 'original';
  let revision = REVISION_1;
  const read = mountById(
    async (args) => {
      await first.promise;
      if (stage === 'original') return holding([directKey]);
      if (!args.baseline?.some(({ key }) => key === directKey))
        return holding([cacheKey], revision);
      await evaluation.promise;
      if (stage === 'failed') throw new Error('predicate unavailable');
      if (stage === 'displaced') return holding([cacheKey], revision);
      return {
        ...holding([cacheKey], revision),
        keys: [cacheKey, directKey],
        retainedKeys: [directKey],
      };
    },
    { limit: 1 }
  );
  await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
  read.network.executions[0].nextFromNetwork(
    graphqlSoupPage({ items: [newer], next_cursor: 'next' })
  );
  first.resolve();
  await vi.advanceTimersByTimeAsync(0);
  expect(ids(read)).toEqual(['direct-only', 'cached']);
  // Another tab's change: the record left the cache's window.
  stage = 'displaced';
  await changeCache(read);
  expect(ids(read)).toEqual(['cached']);
  const paging = read.query.fetchNextPage();
  read.network.executions[1].nextFromNetwork(
    graphqlSoupPage({ items: [directOnly], next_cursor: null })
  );
  await paging;
  await vi.advanceTimersByTimeAsync(0);
  return {
    read,
    answer: async (next: 'displaced' | 'retained' | 'failed') => {
      stage = next;
      evaluation.resolve();
      await vi.advanceTimersByTimeAsync(0);
    },
    /** The cache leaves the record out again, at a later revision. */
    leaveOut: async () => {
      stage = 'displaced';
      revision = '2';
      for (const update of [...read.revisions]) update(revision);
      await vi.advanceTimersByTimeAsync(0);
    },
    release: () => evaluation.resolve(),
  };
}

describe('records a landed direct read hides, across a Load More and a new round', () => {
  it('keeps a hidden record of a Load More page out while the cache evaluates the page', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const { read, answer, release } = await landDisplacedNextPage();
    try {
      expect(ids(read)).toEqual(['cached']);
      await vi.advanceTimersByTimeAsync(60_000);
      expect(ids(read)).toEqual(['cached']);
      await answer('displaced');
      expect(ids(read)).toEqual(['cached']);
    } finally {
      release();
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('keeps a hidden record of a Load More page out when the cache fails to evaluate it', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const { read, answer, release } = await landDisplacedNextPage();
    try {
      await answer('failed');
      expect(read.query.cacheStatus()).toBe('error');
      expect(ids(read)).toEqual(['cached']);
    } finally {
      release();
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('shows a record the old cache hid once a new owner matches it, and asks for it', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const { read, answer, release } = await landDisplacedNextPage();
    try {
      // The new owner may hold what the old one dropped.
      await changeOwner(read);
      await answer('retained');
      expect(read.query.cacheStatus()).toBe('ready');
      expect(ids(read)).toEqual(['cached', 'direct-only']);
      expect(
        read.wrapped.executions.some(({ variables }) =>
          JSON.stringify(variables).includes('direct-only')
        )
      ).toBe(true);
    } finally {
      release();
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('keeps out a record the cache dropped again while a refresh was out', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const { read, answer, leaveOut, release } = await landDisplacedNextPage();
    try {
      await answer('retained');
      expect(ids(read)).toEqual(['cached', 'direct-only']);
      const refresh = read.query.refresh();
      expect(read.network.executions).toHaveLength(3);
      // Learned while the refresh is out: its answer does not supersede it,
      // though the record entered the read's evidence before it went out.
      await leaveOut();
      expect(ids(read)).toEqual(['cached']);
      read.network.executions[2].nextFromNetwork(
        graphqlSoupPage({ items: [newer], next_cursor: 'next' })
      );
      await vi.advanceTimersByTimeAsync(0);
      read.network.executions[3].nextFromNetwork(
        graphqlSoupPage({ items: [directOnly], next_cursor: null })
      );
      await expect(refresh).resolves.toBe('answered');
      await vi.advanceTimersByTimeAsync(0);
      expect(read.query.cacheStatus()).toBe('ready');
      expect(ids(read)).toEqual(['cached']);
    } finally {
      release();
      read.dispose();
      vi.useRealTimers();
    }
  });

  const heldRevisions = { old: REVISION_1, restored: '2', written: '3' };

  it('asks a new owner for a record a catch-up found gone while the cache restored it, and shows it once the server returns it', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const first = deferred<void>();
    const written = deferred<string | undefined>();
    const restored = {
      ...directOnly,
      channelName: 'restored',
      updatedAt: '2026-01-04T00:00:00Z',
    };
    let stage: 'missing' | 'old' | 'restored' | 'new-owner' | 'written' =
      'missing';
    const read = mountById(async () => {
      await first.promise;
      if (stage === 'missing') return holding([cacheKey]);
      if (stage === 'new-owner') return holding([cacheKey], '2');
      const answer = holding([cacheKey, directKey], heldRevisions[stage]);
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
      stage = 'old';
      await changeCache(read);
      // The server leaves the record out; before the cache acknowledges that
      // write, it shows a newer row of it.
      catchUp.next(graphqlSoupPage({ items: [], next_cursor: null }), {
        source: 'live-network',
        persistence: written.promise,
      });
      await vi.advanceTimersByTimeAsync(0);
      stage = 'restored';
      for (const update of [...read.revisions]) update('2');
      await vi.advanceTimersByTimeAsync(0);
      written.resolve('2');
      await vi.advanceTimersByTimeAsync(0);
      expect(
        read.query.data()?.find(({ id }) => id === 'direct-only')
      ).toMatchObject({ channelName: 'restored' });
      // A new owner without the record: the server decides it again, and it
      // stays out until it does.
      stage = 'new-owner';
      await changeOwner(read);
      expect(ids(read)).toEqual(['cached']);
      expect(read.wrapped.executions).toHaveLength(2);
      read.wrapped.executions[1].next(
        graphqlSoupPage({ items: [restored], next_cursor: null })
      );
      await vi.advanceTimersByTimeAsync(0);
      stage = 'written';
      for (const update of [...read.revisions]) update('3');
      await vi.advanceTimersByTimeAsync(0);
      expect(ids(read)).toEqual(['cached', 'direct-only']);
      expect(read.query.cacheMaintained()).toBe(true);
    } finally {
      written.resolve(undefined);
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('records a second removal of a record a newer row brought back', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const first = deferred<void>();
    let held = false;
    let revision = 0;
    const read = mountById(async () => {
      await first.promise;
      const answer = holding(
        held ? [cacheKey, directKey] : [cacheKey],
        String(revision)
      );
      return {
        ...answer,
        upserts: answer.upserts.map((row) =>
          row.recordKey === directKey
            ? {
                ...row,
                record: {
                  ...directOnly,
                  updatedAt: `2026-01-0${revision + 2}T00:00:00Z`,
                },
              }
            : row
        ),
      };
    });
    // The cache answers again, with or without a row a day newer.
    const cacheAnswers = async (withRow: boolean) => {
      held = withRow;
      revision += 1;
      for (const update of [...read.revisions]) update(String(revision));
      await vi.advanceTimersByTimeAsync(0);
    };
    const serverLeavesOut = async (catchUp: number) => {
      read.wrapped.executions[catchUp].next(
        graphqlSoupPage({ items: [], next_cursor: null })
      );
      await vi.advanceTimersByTimeAsync(0);
    };
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
      );
      first.resolve();
      await vi.advanceTimersByTimeAsync(0);
      // Gone on the server while the cache still had a row: pending.
      await cacheAnswers(true);
      await serverLeavesOut(0);
      expect(ids(read)).toContain('direct-only');
      // A newer row ends it; a new owner without the record asks again.
      await cacheAnswers(true);
      held = false;
      await changeOwner(read);
      expect(ids(read)).toContain('direct-only');
      expect(read.wrapped.executions).toHaveLength(2);
      // Gone again: the same record's second removal counts.
      await cacheAnswers(true);
      await serverLeavesOut(1);
      held = false;
      await changeOwner(read);
      expect(ids(read)).toEqual(['cached']);
      // The new owner rechecks it once, and the server's answer holds.
      expect(read.wrapped.executions).toHaveLength(3);
      await serverLeavesOut(2);
      expect(ids(read)).toEqual(['cached']);
      expect(read.query.cacheMaintained()).toBe(true);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });
});

const lastPage = () => graphqlSoupPage({ items: [], next_cursor: null });
const offline = () => new CombinedError({ networkError: new Error('offline') });

/**
 * A by-ID read that went direct and landed `[newer, directOnly]` beside a
 * cache that holds only `cached`, whose catch-up then found the server
 * leaving `directOnly` out. `owner` moves the cache to a new owner whose
 * answers leave the record out, match it without a row (`retained`) or fail,
 * and hands back the new owner's recheck; `update` gives the cache a new
 * revision answered the same way.
 */
async function landServerOmission(
  options: Parameters<typeof mountById>[1] = {}
) {
  const gate = deferred<void>();
  let stage: 'missing' | 'retained' | 'failed' = 'missing';
  let revision = 0;
  const read = mountById(async () => {
    await gate.promise;
    if (stage === 'failed') throw new Error('predicate unavailable');
    const answer = holding([cacheKey], String(revision));
    return stage === 'retained'
      ? { ...answer, keys: [cacheKey, directKey], retainedKeys: [directKey] }
      : answer;
  }, options);
  await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
  read.network.executions[0].nextFromNetwork(
    graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
  );
  gate.resolve();
  await vi.advanceTimersByTimeAsync(0);
  expect(ids(read)).toEqual(['cached', 'direct-only']);
  expect(read.wrapped.executions).toHaveLength(1);
  read.wrapped.executions[0].next(lastPage());
  await vi.advanceTimersByTimeAsync(0);
  expect(ids(read)).toEqual(['cached']);
  return {
    read,
    owner: async (next: typeof stage) => {
      stage = next;
      await changeOwner(read);
      expect(read.query.cacheStatus()).toBe('ready');
      expect(read.wrapped.executions).toHaveLength(2);
      return read.wrapped.executions[1];
    },
    update: async (next: typeof stage) => {
      stage = next;
      revision += 1;
      for (const changed of [...read.revisions]) changed(String(revision));
      await vi.advanceTimersByTimeAsync(0);
    },
  };
}

describe('records a landed direct read hides, until the server answers for them', () => {
  it('keeps a record the server left out hidden when a new owner only matches it without a row and the recheck fails', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const { read, owner, update } = await landServerOmission();
    try {
      const recheck = await owner('retained');
      expect(ids(read)).toEqual(['cached']);
      recheck.fail(offline());
      await vi.advanceTimersByTimeAsync(0);
      expect(ids(read)).toEqual(['cached']);
      await update('retained');
      await update('retained');
      expect(ids(read)).toEqual(['cached']);
      // One recheck in the round, however often the cache changes.
      expect(read.wrapped.executions).toHaveLength(2);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('keeps out a hidden record whose omission a recheck confirms after a refresh went out', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const { read, owner } = await landServerOmission();
    try {
      const recheck = await owner('missing');
      const refresh = read.query.refresh();
      expect(read.network.executions).toHaveLength(2);
      // Learned after the refresh went out: its answer is older.
      recheck.next(lastPage());
      await vi.advanceTimersByTimeAsync(0);
      expect(recheck.ended).toBe(true);
      read.network.executions[1].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
      );
      await expect(refresh).resolves.toBe('answered');
      await vi.advanceTimersByTimeAsync(0);
      expect(read.query.cacheStatus()).toBe('ready');
      expect(ids(read)).toEqual(['cached']);
      expect(read.wrapped.executions).toHaveLength(2);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('shows the copy a recheck returns while the cache cannot answer', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const { read, owner, update } = await landServerOmission();
    try {
      const written = deferred<string | undefined>();
      const recheck = await owner('missing');
      recheck.next(
        graphqlSoupPage({
          items: [
            {
              ...directOnly,
              updatedAt: '2026-01-04T00:00:00Z',
              channelName: 'restored',
            },
          ],
          next_cursor: null,
        }),
        { source: 'live-network', persistence: written.promise }
      );
      await vi.advanceTimersByTimeAsync(0);
      // The cache keeps the write and fails before it shows it.
      written.resolve('1');
      await update('failed');
      expect(recheck.ended).toBe(true);
      expect(read.query.cacheStatus()).toBe('error');
      expect(read.wrapped.executions).toHaveLength(2);
      expect(
        read.query.data()?.find(({ id }) => id === 'direct-only')
      ).toMatchObject({ channelName: 'restored' });
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('drops a direct copy from the list kept while the cache fails once a catch-up finds it gone', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const gate = deferred<void>();
    let failed = false;
    const read = mountById(async () => {
      await gate.promise;
      if (failed) throw new Error('predicate unavailable');
      return holding([cacheKey]);
    });
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
      );
      gate.resolve();
      await vi.advanceTimersByTimeAsync(0);
      expect(ids(read)).toEqual(['cached', 'direct-only']);
      failed = true;
      await changeCache(read);
      expect(read.query.cacheStatus()).toBe('error');
      read.wrapped.executions[0].next(lastPage());
      await vi.advanceTimersByTimeAsync(0);
      expect(ids(read)).toEqual(['cached']);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('asks once in a round for a record whose recheck failed, however often its reader pauses', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const [paused, setPaused] = createSignal(false);
    const { read, owner } = await landServerOmission({ networkPaused: paused });
    try {
      const recheck = await owner('missing');
      recheck.fail(offline());
      await vi.advanceTimersByTimeAsync(0);
      for (let round = 0; round < 3; round += 1) {
        setPaused(true);
        await vi.advanceTimersByTimeAsync(0);
        setPaused(false);
        await vi.advanceTimersByTimeAsync(0);
      }
      expect(read.wrapped.executions).toHaveLength(2);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('asks again for a record whose recheck a pause cancelled', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const [paused, setPaused] = createSignal(false);
    const { read, owner } = await landServerOmission({ networkPaused: paused });
    try {
      const recheck = await owner('missing');
      setPaused(true);
      await vi.advanceTimersByTimeAsync(0);
      expect(recheck.ended).toBe(true);
      setPaused(false);
      await vi.advanceTimersByTimeAsync(0);
      expect(read.wrapped.executions).toHaveLength(3);
      read.wrapped.executions[2].next(lastPage());
      await vi.advanceTimersByTimeAsync(0);
      expect(ids(read)).toEqual(['cached']);
    } finally {
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('lets a refresh sent before an owner change show a record the server returns that the old cache still held', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const gate = deferred<void>();
    let held = false;
    const read = mountById(async () => {
      await gate.promise;
      return held
        ? holding([cacheKey, directKey], REVISION_1)
        : holding([cacheKey]);
    });
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
      );
      gate.resolve();
      await vi.advanceTimersByTimeAsync(0);
      held = true;
      await changeCache(read);
      // The server leaves it out while the cache still holds its row.
      read.wrapped.executions[0].next(lastPage());
      await vi.advanceTimersByTimeAsync(0);
      expect(ids(read)).toEqual(['cached', 'direct-only']);
      const refresh = read.query.refresh();
      expect(read.network.executions).toHaveLength(2);
      // The new owner lacks the row: the same omission hides it.
      held = false;
      await changeOwner(read);
      expect(ids(read)).toEqual(['cached']);
      expect(read.wrapped.executions).toHaveLength(2);
      read.network.executions[1].nextFromNetwork(
        graphqlSoupPage({
          items: [
            newer,
            {
              ...directOnly,
              channelName: 'restored',
              updatedAt: '2026-01-04T00:00:00Z',
            },
          ],
          next_cursor: null,
        })
      );
      await expect(refresh).resolves.toBe('answered');
      await vi.advanceTimersByTimeAsync(0);
      expect(
        read.query.data()?.find(({ id }) => id === 'direct-only')
      ).toMatchObject({ channelName: 'restored' });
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
