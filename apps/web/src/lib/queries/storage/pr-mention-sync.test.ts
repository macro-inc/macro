import type { ForeignEntity } from '@service-storage/generated/schemas';
import type { GraphqlSoupItem } from '@service-storage/graphql-soup';
import { QueryObserver } from '@tanstack/query-core';
import { createMemo, createRoot, createSignal } from 'solid-js';
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('@core/constant/allBlocks', () => ({
  blockNameToDefaultFile: (block: unknown) => String(block),
  itemToSafeName: (item: unknown) => String(item),
}));
vi.mock('@core/context/channels', () => ({ useChannelDirectory: vi.fn() }));
vi.mock('@core/user', () => ({ emailToId: vi.fn() }));
const refreshLists = vi.hoisted(() => vi.fn(async () => {}));
const account = vi.hoisted(() => ({ userId: 'viewer', session: 1 }));
vi.mock('@queries/auth/account-scope', () => ({
  currentQueryAccount: () => ({ ...account }),
  isCurrentQueryAccount: (captured: typeof account) =>
    captured.userId === account.userId && captured.session === account.session,
}));
vi.mock('@queries/agent-session/list-sync', () => ({
  refreshAgentSessionLists: refreshLists,
}));
vi.mock('@queries/client', async () => {
  const { QueryClient } = await import('@tanstack/query-core');
  return {
    queryClient: new QueryClient({
      defaultOptions: { queries: { retry: false } },
    }),
  };
});

import { queryClient } from '@queries/client';
import { createKeyedProjection } from '@queries/soup/create-keyed-projection';
import { applyCachedPullRequestUpdate } from '@queries/soup/graphql/pr-update';
import { graphqlSoupEntity } from '@queries/soup/graphql/soup-entity';
import {
  prForeignEntityKeys,
  pullRequestMentionKeys,
  reviewsMergeabilityKeys,
} from './keys';
import {
  handlePullRequestUpdated,
  invalidatePullRequestMentions,
} from './pr-mention-sync';

const entity = {
  id: '019f0000-0000-7000-8000-000000000001',
  foreignEntityId: 'owner/repo/pull/12',
  foreignEntitySource: 'github_pull_request',
  storedForId: 'macro|test@example.com',
  storedForAuthEntity: 'user',
  metadata: { status: 'open' },
  createdAt: '2026-09-14T00:00:00Z',
  updatedAt: '2026-09-14T00:00:00Z',
} satisfies ForeignEntity;
const byKey = pullRequestMentionKeys.byGithubKey(
  entity.foreignEntityId
).queryKey;
const byId = pullRequestMentionKeys.foreignEntity(entity.id).queryKey;
const record = {
  __typename: 'GraphqlSoupForeignEntity',
  id: entity.id,
  foreignEntityId: entity.foreignEntityId,
  foreignEntitySource: entity.foreignEntitySource,
  storedForId: entity.storedForId,
  storedForAuthEntity: entity.storedForAuthEntity,
  sourceMetadata: {
    displayName: 'PR',
    githubKey: entity.foreignEntityId,
    number: 12,
    owner: 'owner',
    repo: 'repo',
    url: 'https://example.com/pull/12',
    status: 'open',
  },
  createdAt: entity.createdAt,
  updatedAt: entity.updatedAt,
  cacheProjection: null,
  frecencyScore: 3,
  entityType: 'FOREIGN_ENTITY',
  displayName: 'PR',
  isFavorited: false,
} satisfies GraphqlSoupItem;

beforeEach(() => {
  queryClient.clear();
  vi.clearAllMocks();
  account.session = 1;
});

it.each(['check_run', 'closed'] as const)(
  'projects a %s push over loaded GraphQL Soup rows without refetching',
  async (event) => {
    let dispose!: () => void;
    const projected = createRoot((stop) => {
      dispose = stop;
      return createMemo(() => graphqlSoupEntity(record));
    });
    expect(projected()).toMatchObject({ metadata: { status: 'open' } });
    await handlePullRequestUpdated({
      ...entity,
      updatedAt: '2026-09-14T00:01:00Z',
      metadata: {
        ...record.sourceMetadata,
        status: event === 'closed' ? 'closed' : 'open',
        checks: [
          { id: 1, name: 'ci', status: 'completed', conclusion: 'failure' },
        ],
      },
    });
    expect(projected()).toMatchObject({
      metadata: {
        status: event === 'closed' ? 'closed' : 'open',
        checks: [{ name: 'ci' }],
      },
    });
    expect(projected()?.updatedAt).toBe('2026-09-14T00:01:00Z');
    expect(record.sourceMetadata.status).toBe('open');
    dispose();
  }
);

it('fences a late GraphQL page when the updated PR was not previously loaded', async () => {
  await handlePullRequestUpdated({
    ...entity,
    updatedAt: '2026-09-14T00:01:00Z',
    metadata: { ...record.sourceMetadata, status: 'merged' },
  });
  expect(applyCachedPullRequestUpdate(record)).toMatchObject({
    sourceMetadata: { status: 'merged' },
    frecencyScore: 3,
  });
  expect(graphqlSoupEntity(record)).toMatchObject({
    metadata: { status: 'merged' },
  });
  const newer = { ...record, updatedAt: '2026-09-14T00:02:00Z' };
  expect(applyCachedPullRequestUpdate(newer)).toBe(newer);
});

it('observes direct cache writes and releases the row subscription on disposal', () => {
  const cache = queryClient.getQueryCache();
  const originalSubscribe = cache.subscribe.bind(cache);
  let active = 0;
  const subscribe = vi
    .spyOn(cache, 'subscribe')
    .mockImplementation((listener) => {
      active += 1;
      const stop = originalSubscribe(listener);
      return () => {
        active -= 1;
        stop();
      };
    });
  const [rows, setRows] = createSignal([record]);
  let dispose!: () => void;
  const projected = createRoot((stop) => {
    dispose = stop;
    return createKeyedProjection(rows, (row) => row.id, graphqlSoupEntity);
  });
  try {
    expect(active).toBe(1);
    queryClient.setQueryData(byId, {
      ...entity,
      metadata: { ...record.sourceMetadata, status: 'merged' },
      updatedAt: '2026-09-14T00:01:00Z',
    });
    expect(projected()[0]).toMatchObject({ metadata: { status: 'merged' } });
    expect(active).toBe(1);
    queryClient.removeQueries({ queryKey: byId, exact: true });
    expect(projected()[0]).toMatchObject({ metadata: { status: 'open' } });
    expect(active).toBe(1);
    setRows([]);
    expect(projected()).toEqual([]);
    expect(active).toBe(0);
  } finally {
    dispose();
    subscribe.mockRestore();
  }
  expect(active).toBe(0);
});

it('keeps existing inactive lookups refetchable while a Soup row is mounted', async () => {
  const fetch = vi.fn(async () => ({
    ...entity,
    updatedAt: '2026-09-14T00:01:00Z',
    metadata: { ...record.sourceMetadata, status: 'merged' },
  }));
  await queryClient.fetchQuery({ queryKey: byId, queryFn: fetch });
  let dispose!: () => void;
  const projected = createRoot((stop) => {
    dispose = stop;
    return createMemo(() => graphqlSoupEntity(record));
  });
  try {
    const query = queryClient.getQueryCache().find({ queryKey: byId });
    expect(query?.getObserversCount()).toBe(0);
    expect(query?.isDisabled()).toBe(false);
    expect(query?.options.queryFn).toBe(fetch);
    expect(fetch).toHaveBeenCalledTimes(1);
    await queryClient.refetchQueries({ queryKey: byId, exact: true });
    expect(fetch).toHaveBeenCalledTimes(2);
    expect(projected()).toMatchObject({ metadata: { status: 'merged' } });
  } finally {
    dispose();
  }
});

it('does not cancel a pending lookup when its Soup row unmounts', async () => {
  let finish!: (value: ForeignEntity) => void;
  let signal!: AbortSignal;
  const request = queryClient.fetchQuery({
    queryKey: byId,
    queryFn: (context) => {
      signal = context.signal;
      return new Promise<ForeignEntity>((resolve) => {
        finish = resolve;
      });
    },
  });
  let dispose!: () => void;
  createRoot((stop) => {
    dispose = stop;
    createMemo(() => graphqlSoupEntity(record));
  });
  dispose();
  expect(signal.aborted).toBe(false);
  finish(entity);
  await expect(request).resolves.toEqual(entity);
});

it('does not restore cleared closing details from an older GraphQL page', async () => {
  const closed = {
    ...record,
    sourceMetadata: {
      ...record.sourceMetadata,
      status: 'closed',
      closedAt: '2026-09-14T00:00:00Z',
      closedBy: { githubUserId: '42', login: 'reviewer' },
    },
  };
  await handlePullRequestUpdated({
    ...entity,
    updatedAt: '2026-09-14T00:01:00Z',
    metadata: record.sourceMetadata,
  });
  const projected = graphqlSoupEntity(closed);
  expect(projected).toMatchObject({ metadata: { status: 'open' } });
  expect(projected).toHaveProperty('metadata.closedAt', undefined);
  expect(projected).toHaveProperty('metadata.closedBy', undefined);
});

describe('PR gateway updates', () => {
  it('resolves a pending mapping and updates the by-id cache', async () => {
    queryClient.setQueryData(byKey, null);
    await handlePullRequestUpdated(entity);
    expect(queryClient.getQueryData(byKey)).toEqual(entity);
    expect(queryClient.getQueryData(byId)).toEqual(entity);
    expect(refreshLists).not.toHaveBeenCalled();
  });

  it('cancels an older lookup so its null response cannot erase a push', async () => {
    let finish!: (value: null) => void;
    const request = queryClient.fetchQuery({
      queryKey: byKey,
      queryFn: () =>
        new Promise<null>((resolve) => {
          finish = resolve;
        }),
    });
    // Cancellation is the expected outcome of the obsolete request.
    const cancelled = expect(request).rejects.toThrow();
    await handlePullRequestUpdated(entity);
    finish(null);
    await cancelled;
    expect(queryClient.getQueryData(byKey)).toEqual(entity);
  });

  it('keeps a newer status when an older event arrives afterward', async () => {
    const merged = {
      ...entity,
      metadata: { status: 'merged' },
      updatedAt: '2026-09-14T00:01:00Z',
    };
    await handlePullRequestUpdated(merged);
    await handlePullRequestUpdated(entity);
    expect(queryClient.getQueryData(byKey)).toEqual(merged);
    expect(queryClient.getQueryData(byId)).toEqual(merged);
  });

  it('ignores malformed events and other foreign entity sources', async () => {
    await handlePullRequestUpdated({ id: entity.id });
    await handlePullRequestUpdated({ ...entity, foreignEntitySource: 'other' });
    expect(queryClient.getQueryCache().getAll()).toHaveLength(0);
    expect(refreshLists).not.toHaveBeenCalled();
  });

  it('revalidates only the matching PR details and conflict batches, not lists', async () => {
    const detailKey =
      prForeignEntityKeys['foreign-entity']('personal-copy').queryKey;
    const unrelatedDetailKey =
      prForeignEntityKeys['foreign-entity']('unrelated').queryKey;
    const conflictsKey = reviewsMergeabilityKeys.mergeability([
      'owner/repo#12',
    ]).queryKey;
    const unrelatedConflictsKey = reviewsMergeabilityKeys.mergeability([
      'owner/repo#99',
    ]).queryKey;
    const listKey = ['reviews-list'];
    queryClient.setQueryData(detailKey, {
      pullRequest: { githubKey: entity.foreignEntityId },
    });
    queryClient.setQueryData(unrelatedDetailKey, {
      pullRequest: { githubKey: 'owner/repo/pull/99' },
    });
    for (const key of [conflictsKey, unrelatedConflictsKey, listKey]) {
      queryClient.setQueryData(key, []);
    }

    await handlePullRequestUpdated({
      ...entity,
      metadata: { status: 'closed' },
    });

    expect(queryClient.getQueryState(detailKey)?.isInvalidated).toBe(true);
    expect(queryClient.getQueryState(conflictsKey)?.isInvalidated).toBe(true);
    expect(queryClient.getQueryState(unrelatedDetailKey)?.isInvalidated).toBe(
      false
    );
    expect(
      queryClient.getQueryState(unrelatedConflictsKey)?.isInvalidated
    ).toBe(false);
    expect(queryClient.getQueryState(listKey)?.isInvalidated).toBe(false);
  });

  it('does not publish a pending event into a replacement account', async () => {
    const originalCancel = queryClient.cancelQueries.bind(queryClient);
    const cancel = vi
      .spyOn(queryClient, 'cancelQueries')
      .mockImplementation(async (...args) => {
        await originalCancel(...args);
        account.session += 1;
      });
    await handlePullRequestUpdated(entity);
    expect(queryClient.getQueryData(byKey)).toBeUndefined();
    expect(queryClient.getQueryData(byId)).toBeUndefined();
    cancel.mockRestore();
  });
  it('refetches mounted queries after connection recovery', async () => {
    queryClient.setQueryData(byKey, null);
    const fetch = vi.fn().mockResolvedValue(entity);
    const observer = new QueryObserver(queryClient, {
      queryKey: byKey,
      queryFn: fetch,
      staleTime: Infinity,
    });
    const unsubscribe = observer.subscribe(() => {});
    invalidatePullRequestMentions();
    await vi.waitFor(() =>
      expect(queryClient.getQueryData(byKey)).toEqual(entity)
    );
    expect(fetch).toHaveBeenCalledTimes(1);
    unsubscribe();
  });
});

it.each([100, 200])(
  'reprojects only the changed PR among %i loaded rows',
  async (size) => {
    const rows = Array.from({ length: size }, (_, index) => ({
      ...record,
      id: index === 0 ? entity.id : `loaded-${index}`,
    }));
    const calls = new Map<string, number>();
    const reads = vi.spyOn(queryClient, 'getQueryData');
    const cache = queryClient.getQueryCache();
    const originalSubscribe = cache.subscribe.bind(cache);
    let callbackCount = 0;
    let callbackMilliseconds = 0;
    let cacheEvents = 0;
    const stopCountingEvents = originalSubscribe(() => {
      cacheEvents += 1;
    });
    const subscribe = vi
      .spyOn(cache, 'subscribe')
      .mockImplementation((listener) =>
        originalSubscribe((event) => {
          callbackCount += 1;
          const startedAt = performance.now();
          listener(event);
          callbackMilliseconds += performance.now() - startedAt;
        })
      );
    let dispose!: () => void;
    const projected = createRoot((stop) => {
      dispose = stop;
      return createKeyedProjection(
        () => rows,
        (row) => row.id,
        (row) => {
          calls.set(row.id, (calls.get(row.id) ?? 0) + 1);
          return graphqlSoupEntity(row);
        }
      );
    });
    try {
      expect(projected()).toHaveLength(size);
      const initialProjections = [...calls.values()].reduce((a, b) => a + b, 0);
      expect(initialProjections).toBe(size);
      expect(
        cache.getAll().every((query) => query.getObserversCount() === 0)
      ).toBe(true);
      callbackCount = 0;
      callbackMilliseconds = 0;
      cacheEvents = 0;
      calls.clear();
      reads.mockClear();
      await handlePullRequestUpdated({
        ...entity,
        id: '019f0000-0000-7000-8000-000000000099',
      });
      const unrelatedWrite = [...calls.values()].reduce((a, b) => a + b, 0);
      const unrelatedReads = reads.mock.calls.filter(
        ([key]) => key[0] === 'pullRequestMention' && key[1] === 'foreignEntity'
      ).length;
      const unrelatedCallbacks = callbackCount;
      const unrelatedCallbackMilliseconds = callbackMilliseconds;
      const unrelatedCacheEvents = cacheEvents;
      callbackCount = 0;
      callbackMilliseconds = 0;
      cacheEvents = 0;
      reads.mockClear();
      calls.clear();
      await handlePullRequestUpdated({
        ...entity,
        metadata: { ...record.sourceMetadata, status: 'merged' },
        updatedAt: '2026-09-14T00:01:00Z',
      });
      const affectedRow = calls.get(entity.id) ?? 0;
      const unrelatedRows = [...calls.entries()]
        .filter(([id]) => id !== entity.id)
        .reduce((total, [, count]) => total + count, 0);
      const updatedRowReads = reads.mock.calls.filter(
        ([key]) => key[0] === 'pullRequestMention' && key[1] === 'foreignEntity'
      ).length;
      const updatedRowCallbacks = callbackCount;
      const updatedRowCallbackMilliseconds = callbackMilliseconds;
      const updatedRowCacheEvents = cacheEvents;
      console.info('PR projection cost', {
        loadedRows: size,
        initialProjections,
        unrelatedWrite,
        unrelatedReads,
        updatedRowReads,
        unrelatedCallbacks,
        unrelatedCallbackMilliseconds,
        unrelatedCacheEvents,
        updatedRowCallbacks,
        updatedRowCallbackMilliseconds,
        updatedRowCacheEvents,
        affectedRow,
        unrelatedRows,
      });
      expect(unrelatedWrite).toBe(0);
      expect(unrelatedReads).toBe(0);
      expect(updatedRowReads).toBeLessThanOrEqual(4);
      // Cache dispatch scales with mounted rows, not stored rows. No callback
      // reads unrelated data, creates an observer, or issues a request.
      expect(unrelatedCacheEvents).toBeGreaterThan(0);
      expect(updatedRowCacheEvents).toBeGreaterThan(0);
      expect(unrelatedCallbacks).toBe(unrelatedCacheEvents * size);
      expect(updatedRowCallbacks).toBeLessThanOrEqual(
        updatedRowCacheEvents * (size + 1)
      );
      expect(
        cache.getAll().every((query) => query.getObserversCount() === 0)
      ).toBe(true);
      expect(affectedRow).toBe(1);
      expect(unrelatedRows).toBe(0);
      expect(projected()[0]).toMatchObject({ metadata: { status: 'merged' } });
    } finally {
      dispose();
      reads.mockRestore();
      subscribe.mockRestore();
      stopCountingEvents();
    }
  }
);
