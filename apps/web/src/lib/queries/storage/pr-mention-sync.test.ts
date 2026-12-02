import { prForeignEntityQueryKey } from '@app/features/block-pr/data/keys';
import { changesKeys } from '@app/features/changes/queries/keys';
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

  it('updates a team copy behind a newer personal copy of the same PR', async () => {
    const personal = {
      ...entity,
      metadata: { status: 'closed' },
      updatedAt: '2026-09-14T00:02:00Z',
    };
    const team = {
      ...entity,
      id: '019f0000-0000-7000-8000-000000000002',
      storedForId: '019f0000-0000-7000-8000-000000000003',
      storedForAuthEntity: 'team',
      metadata: { status: 'merged' },
      updatedAt: '2026-09-14T00:01:00Z',
    } satisfies ForeignEntity;
    const teamKey = pullRequestMentionKeys.foreignEntity(team.id).queryKey;
    queryClient.setQueryData(teamKey, {
      ...team,
      metadata: { status: 'open' },
      updatedAt: entity.updatedAt,
    });

    await handlePullRequestUpdated(personal);
    let finish!: (value: ForeignEntity) => void;
    const request = queryClient.fetchQuery({
      queryKey: byKey,
      queryFn: () =>
        new Promise<ForeignEntity>((resolve) => {
          finish = resolve;
        }),
    });
    const settled = request.then(
      (value) => ({ value }),
      (error: unknown) => ({ error })
    );
    await handlePullRequestUpdated(team);

    expect(queryClient.getQueryData(teamKey)).toEqual(team);
    expect(queryClient.getQueryData(byId)).toEqual(personal);
    expect(queryClient.getQueryData(byKey)).toEqual(personal);
    expect(
      applyCachedPullRequestUpdate({
        ...record,
        id: team.id,
        storedForId: team.storedForId,
        storedForAuthEntity: team.storedForAuthEntity,
      })
    ).toMatchObject({ sourceMetadata: { status: 'merged' } });
    const newestPersonal = { ...personal, updatedAt: '2026-09-14T00:04:00Z' };
    finish(newestPersonal);
    expect(await settled).toEqual({ value: newestPersonal });
    expect(queryClient.getQueryData(byKey)).toEqual(newestPersonal);
  });

  it('updates the shared key while retaining a newer by-id snapshot', async () => {
    const newer = {
      ...entity,
      metadata: { status: 'merged' },
      updatedAt: '2026-09-14T00:02:00Z',
    };
    const incoming = {
      ...entity,
      metadata: { status: 'closed' },
      updatedAt: '2026-09-14T00:01:00Z',
    };
    queryClient.setQueryData(byId, newer);
    queryClient.setQueryData(byKey, entity);

    await handlePullRequestUpdated(incoming);

    expect(queryClient.getQueryData(byId)).toEqual(newer);
    expect(queryClient.getQueryData(byKey)).toEqual(newer);
  });

  it.each([false, true])(
    'refreshes a by-id snapshot from a newer shared entry (cached: %s)',
    async (cached) => {
      const newer = {
        ...entity,
        metadata: { status: 'merged' },
        updatedAt: '2026-09-14T00:02:00Z',
      };
      queryClient.setQueryData(byKey, newer);
      if (cached) queryClient.setQueryData(byId, entity);

      await handlePullRequestUpdated(entity);

      expect(queryClient.getQueryData(byKey)).toEqual(newer);
      expect(queryClient.getQueryData(byId)).toEqual(newer);
    }
  );

  it('retains a newer record that arrives during lookup cancellation', async () => {
    const newer = {
      ...entity,
      metadata: { status: 'merged' },
      updatedAt: '2026-09-14T00:02:00Z',
    };
    const originalCancel = queryClient.cancelQueries.bind(queryClient);
    const cancel = vi
      .spyOn(queryClient, 'cancelQueries')
      .mockImplementation(async (...args) => {
        await originalCancel(...args);
        queryClient.setQueryData(byId, newer);
      });
    try {
      await handlePullRequestUpdated(entity);
      expect(queryClient.getQueryData(byId)).toEqual(newer);
      expect(queryClient.getQueryData(byKey)).toEqual(newer);
    } finally {
      cancel.mockRestore();
    }
  });

  it('does not cancel lookups when both snapshots are already newer', async () => {
    const newer = {
      ...entity,
      metadata: { status: 'merged' },
      updatedAt: '2026-09-14T00:02:00Z',
    };
    queryClient.setQueryData(byId, newer);
    queryClient.setQueryData(byKey, { ...newer });
    const cancel = vi.spyOn(queryClient, 'cancelQueries');
    try {
      await handlePullRequestUpdated(entity);
      expect(cancel).not.toHaveBeenCalled();
    } finally {
      cancel.mockRestore();
    }
  });

  it('ignores malformed events and other foreign entity sources', async () => {
    await handlePullRequestUpdated({ id: entity.id });
    await handlePullRequestUpdated({ ...entity, foreignEntitySource: 'other' });
    expect(queryClient.getQueryCache().getAll()).toHaveLength(0);
    expect(refreshLists).not.toHaveBeenCalled();
  });

  it('revalidates repository stack details and matching conflict batches, not lists', async () => {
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
      id: 'personal-copy',
      prRef: { owner: 'owner', repo: 'repo', number: 12 },
      pullRequest: { githubKey: entity.foreignEntityId },
    });
    queryClient.setQueryData(unrelatedDetailKey, {
      id: 'unrelated',
      prRef: { owner: 'owner', repo: 'repo', number: 99 },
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
      true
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
  it('refreshes related mounted details when a previously unknown stack member changes', async () => {
    const related = {
      id: 'related',
      prRef: { owner: 'owner', repo: 'repo', number: 11 },
    };
    const inactive = {
      id: 'inactive',
      prRef: { owner: 'owner', repo: 'repo', number: 10 },
    };
    const unrelated = {
      id: 'unrelated',
      prRef: { owner: 'owner', repo: 'different', number: 11 },
    };
    const relatedRead = vi.fn(async () => related);
    const unrelatedRead = vi.fn(async () => unrelated);
    queryClient.setQueryData(prForeignEntityQueryKey(related.id), related);
    queryClient.setQueryData(prForeignEntityQueryKey(inactive.id), inactive);
    queryClient.setQueryData(prForeignEntityQueryKey(unrelated.id), unrelated);
    const first = new QueryObserver(queryClient, {
      queryKey: prForeignEntityQueryKey(related.id),
      queryFn: relatedRead,
      staleTime: Infinity,
    });
    const other = new QueryObserver(queryClient, {
      queryKey: prForeignEntityQueryKey(unrelated.id),
      queryFn: unrelatedRead,
      staleTime: Infinity,
    });
    const unsubscribe = first.subscribe(() => {});
    const stopOther = other.subscribe(() => {});
    try {
      await handlePullRequestUpdated(entity);
      expect(relatedRead).toHaveBeenCalledOnce();
      expect(unrelatedRead).not.toHaveBeenCalled();
      expect(
        queryClient.getQueryState(prForeignEntityQueryKey(inactive.id))
          ?.isInvalidated
      ).toBe(true);
      expect(
        queryClient.getQueryState(prForeignEntityQueryKey(inactive.id))
          ?.fetchStatus
      ).toBe('idle');
    } finally {
      unsubscribe();
      stopOther();
      first.destroy();
      other.destroy();
    }
  });

  it.each([100, 200])(
    'bounds copy-update fanout with %i cached records and ten visible rows',
    async (count) => {
      const rows = Array.from({ length: count }, (_, index) => {
        const id = `019f0000-0000-7000-8000-${String(index + 1).padStart(12, '0')}`;
        const repo = index < 2 ? 'repo' : 'other-repo';
        const number = index < 2 ? 12 : 100 + index;
        const githubKey = `owner/${repo}/pull/${number}`;
        return {
          ...record,
          id,
          foreignEntityId: githubKey,
          sourceMetadata: { ...record.sourceMetadata, githubKey, repo, number },
        };
      });
      for (const row of rows) {
        queryClient.setQueryData(
          prForeignEntityKeys['foreign-entity'](row.id).queryKey,
          {
            id: row.id,
            prRef: {
              owner: 'owner',
              repo: row.sourceMetadata.repo,
              number: row.sourceMetadata.number,
            },
            pullRequest: { githubKey: row.foreignEntityId },
          }
        );
        queryClient.setQueryData(
          pullRequestMentionKeys.foreignEntity(row.id).queryKey,
          { ...entity, id: row.id, foreignEntityId: row.foreignEntityId }
        );
      }
      queryClient.setQueryData(byKey, entity);
      const releases: (() => void)[] = [];
      const detailReads: string[] = [];
      const observe = (
        queryKey: readonly unknown[],
        data: unknown,
        queryFn: () => Promise<unknown>
      ) => {
        queryClient.setQueryData(queryKey, data);
        const observer = new QueryObserver(queryClient, {
          queryKey,
          queryFn,
          staleTime: Infinity,
        });
        releases.push(observer.subscribe(() => {}));
      };
      for (const row of rows.slice(0, 2)) {
        observe(
          prForeignEntityKeys['foreign-entity'](row.id).queryKey,
          {
            id: row.id,
            prRef: {
              owner: 'owner',
              repo: row.sourceMetadata.repo,
              number: row.sourceMetadata.number,
            },
            pullRequest: { githubKey: row.foreignEntityId },
          },
          async () => {
            detailReads.push(row.id);
            return {
              id: row.id,
              prRef: {
                owner: 'owner',
                repo: row.sourceMetadata.repo,
                number: row.sourceMetadata.number,
              },
              pullRequest: { githubKey: row.foreignEntityId },
            };
          }
        );
      }
      const conflicts = vi.fn(async () => []);
      observe(
        reviewsMergeabilityKeys.mergeability(['owner/repo#12']).queryKey,
        [],
        conflicts
      );
      const statistics = vi.fn(async () => ({ additions: 0, deletions: 0 }));
      for (const capture of ['first', 'second']) {
        observe(
          changesKeys.pullRequestStats(entity.foreignEntityId, capture)
            .queryKey,
          { additions: 0, deletions: 0 },
          statistics
        );
      }
      let projections = 0;
      const visible = createRoot((dispose) => {
        releases.push(dispose);
        return createKeyedProjection(
          () => rows.slice(0, 10),
          (row) => row.id,
          (row) => {
            projections += 1;
            return graphqlSoupEntity(row);
          }
        );
      });
      const reads = vi.spyOn(queryClient, 'getQueryData');
      try {
        for (const [phase, index, updatedAt] of [
          ['personal', 0, '2026-09-14T00:02:00Z'],
          ['team', 1, '2026-09-14T00:01:00Z'],
          ['unrelated', count - 1, '2026-09-14T00:03:00Z'],
        ] as const) {
          detailReads.length = 0;
          conflicts.mockClear();
          statistics.mockClear();
          reads.mockClear();
          const before = projections;
          const started = performance.now();
          await handlePullRequestUpdated({
            ...entity,
            id: rows[index].id,
            foreignEntityId: rows[index].foreignEntityId,
            metadata: rows[index].sourceMetadata,
            updatedAt,
          });
          const elapsedMs = performance.now() - started;
          const cachedReads = reads.mock.calls.length;
          const projectedRows = projections - before;
          const renderedRows = visible().filter(Boolean).length;
          const target = phase !== 'unrelated';
          expect([...detailReads].sort()).toEqual(
            target ? [rows[0].id, rows[1].id].sort() : []
          );
          expect(conflicts).toHaveBeenCalledTimes(target ? 1 : 0);
          expect(statistics).toHaveBeenCalledTimes(target ? 2 : 0);
          expect(projectedRows).toBe(target ? 1 : 0);
          expect(renderedRows).toBe(10);
          expect(cachedReads).toBe(target ? 7 : 4);
          console.info(
            'COPY_UPDATE_FANOUT',
            JSON.stringify({
              cachedRecords: count,
              phase,
              cachedReads,
              projectedRows,
              renderedRows,
              detailReads: detailReads.length,
              returnedDetailRows: detailReads.length,
              mergeabilityReads: conflicts.mock.calls.length,
              statisticsReads: statistics.mock.calls.length,
              elapsedMs,
            })
          );
        }
      } finally {
        reads.mockRestore();
        for (const release of releases) release();
      }
    }
  );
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
        ([key]) =>
          key[0] === 'pullRequestMention' &&
          key[1] === 'foreignEntity' &&
          key[2] !== '019f0000-0000-7000-8000-000000000099'
      ).length;
      const unrelatedSnapshotReads = reads.mock.calls.filter(
        ([key]) =>
          key[0] === 'pullRequestMention' &&
          key[1] === 'foreignEntity' &&
          key[2] === '019f0000-0000-7000-8000-000000000099'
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
        unrelatedSnapshotReads,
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
      expect(unrelatedSnapshotReads).toBe(2);
      expect(updatedRowReads).toBe(6);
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
