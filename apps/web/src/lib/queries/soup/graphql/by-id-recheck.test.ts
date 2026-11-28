import { CombinedError, type OperationResult } from '@urql/core';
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
  mountById,
  newer,
  REVISION_1,
} from './by-id-read.test-helpers';

const ids = (read: ReturnType<typeof mountById>) =>
  read.query.data()?.map(({ id }) => id);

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
