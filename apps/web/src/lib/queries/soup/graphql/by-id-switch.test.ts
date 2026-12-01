// A landed direct read meeting the cache that answers after it, and a by-ID
// read whose cache owner changes under it.
import { fireAndForget } from '@core/util/fireAndForget';
import { CombinedError, type OperationResult } from '@urql/core';
import { createComputed, createRoot } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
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
  mountById,
  newer,
  REVISION_0,
  REVISION_1,
} from './by-id-read.test-helpers';
import { isChannelListRow } from './channel-list-row';

const ids = (read: ReturnType<typeof mountById>) =>
  read.query.data()?.map(({ id }) => id);
// A row's source and channel name. Below the items projection, which shapes
// every server record of a channel-list view (`createServerRowShaper`), the
// cache's answer holds engine-shaped rows and a direct page the server's
// records, so each assertion names the source it expects.
const nameOf = (read: ReturnType<typeof mountById>, id: string) => {
  const row = read.query.data()?.find((item) => item.id === id);
  if (!row) return undefined;
  if (isChannelListRow(row)) return `cache:${row.name}`;
  return `direct:${'channelName' in row ? row.channelName : '(no channelName)'}`;
};

describe('a landed direct read that the cache answers after', () => {
  it('shows the cache’s answer in place of the direct pages, and reads what it lacks through the cache', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const recorded = vi.spyOn(cacheReadSummary, 'record');
    const held = { keys: [cacheKey], revision: REVISION_0 };
    const read = await landWithCacheHolding(held);
    try {
      expect(recorded).toHaveBeenCalledWith('soup-by-id', {
        kind: 'direct',
        event: 'replaced',
      });
      // One source at a time: the cache's own copy, without the record it
      // has no row for.
      expect(ids(read)).toEqual(['cached']);
      expect(nameOf(read, 'cached')).toBe('cache:old cache');
      expect(read.wrapped.executions).toHaveLength(1);
      const [missing] = read.wrapped.executions;
      const lookup = JSON.stringify(missing.variables);
      expect(lookup).toContain('direct-only');
      expect(lookup).not.toContain('"cached"');
      // The read through the cache writes the record, which the cache then
      // shows.
      held.keys = [cacheKey, directKey];
      held.revision = REVISION_1;
      missing.next(graphqlSoupPage({ items: [directOnly], next_cursor: null }));
      await changeCache(read);
      expect(ids(read)).toEqual(['cached', 'direct-only']);
      expect(read.network.executions).toHaveLength(1);
    } finally {
      read.dispose();
      recorded.mockRestore();
      vi.useRealTimers();
    }
  });

  it('never shows the cache’s copy beside a row only the direct pages had', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const first = deferred<void>();
    const shown: string[] = [];
    const read = mountById(async (args) => {
      await first.promise;
      return liveAnswer(args);
    });
    // Every state a reader sees, not only the settled one.
    const stop = createRoot((dispose) => {
      createComputed(() =>
        shown.push(
          (read.query.data() ?? [])
            .map(({ id }) => `${id}:${nameOf(read, id)}`)
            .join(',')
        )
      );
      return dispose;
    });
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
      );
      first.resolve();
      await vi.advanceTimersByTimeAsync(0);
      expect(ids(read)).toEqual(['cached']);
      expect(shown).toContain(
        'cached:direct:server name,direct-only:direct:server name'
      );
      expect(shown).toContain('cached:cache:old cache');
      expect(shown.filter((state) => state.includes('old cache'))).toEqual(
        shown
          .filter((state) => state.includes('old cache'))
          .map(() => 'cached:cache:old cache')
      );
    } finally {
      stop();
      read.dispose();
      vi.useRealTimers();
    }
  });

  it('keeps the direct pages when the cache fails instead of answering', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const recorded = vi.spyOn(cacheReadSummary, 'record');
    const first = deferred<void>();
    const read = mountById(async () => {
      await first.promise;
      throw new Error('cache owner exited');
    });
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
      );
      first.resolve();
      await vi.advanceTimersByTimeAsync(0);
      expect(ids(read)).toEqual(['cached', 'direct-only']);
      expect(nameOf(read, 'cached')).toBe('direct:server name');
      expect(read.wrapped.executions).toHaveLength(0);
      expect(recorded).not.toHaveBeenCalledWith('soup-by-id', {
        kind: 'direct',
        event: 'replaced',
      });
    } finally {
      read.dispose();
      recorded.mockRestore();
      vi.useRealTimers();
    }
  });

  it('waits for the cache again after a reset, then reads directly without showing the old pages', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const first = deferred<void>();
    let replaced = false;
    const read = mountById(async () => {
      // The replacement owner never answers.
      if (replaced) return new Promise(() => {});
      await first.promise;
      return holding([cacheKey, directKey]);
    });
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      read.network.executions[0].nextFromNetwork(
        graphqlSoupPage({ items: [newer, directOnly], next_cursor: null })
      );
      first.resolve();
      await vi.advanceTimersByTimeAsync(0);
      expect(nameOf(read, 'cached')).toBe('cache:old cache');
      replaced = true;
      await changeOwner(read);
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS - 1);
      expect(read.network.executions).toHaveLength(1);
      await vi.advanceTimersByTimeAsync(1);
      expect(read.network.executions).toHaveLength(2);
      // The first direct read's pages, which the cache's answer replaced, do
      // not come back while the new one reads.
      expect(nameOf(read, 'cached')).not.toBe('direct:server name');
      read.network.executions[1].nextFromNetwork(
        graphqlSoupPage({
          items: [{ ...newer, channelName: 'second read' }, directOnly],
          next_cursor: null,
        })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(ids(read)).toEqual(['cached', 'direct-only']);
      expect(nameOf(read, 'cached')).toBe('direct:second read');
    } finally {
      read.dispose();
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

  it('reads a record the replacement cache lacks through it, once that cache answers', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const first = deferred<void>();
    let written = false;
    const read = mountById(async (args) => {
      await first.promise;
      if (written) return holding([cacheKey, directKey], REVISION_1);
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
      // The replacement's answer replaces the direct pages whole.
      expect(ids(read)).toEqual(['cached']);
      expect(nameOf(read, 'cached')).toBe('cache:old cache');
      const missing = read.wrapped.executions.at(-1);
      expect(JSON.stringify(missing?.variables)).toContain('direct-only');
      written = true;
      missing?.next(
        graphqlSoupPage({ items: [directOnly], next_cursor: null })
      );
      await changeCache(read);
      expect(ids(read)).toEqual(['cached', 'direct-only']);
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
