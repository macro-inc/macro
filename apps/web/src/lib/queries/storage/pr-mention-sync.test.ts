import {
  prMergeabilityQueryKey,
  prMergeOptionsQueryKey,
} from '@app/features/block-pr/data/keys';
import { prMergeOptionsQueryOptions } from '@app/features/block-pr/data/merge-options';
import { changesKeys } from '@app/features/changes/queries/keys';
import {
  externalWriteVersion,
  predatesExternalWrite,
} from '@graphql-cache/exchange/external-writes';
import { createNoopCacheHost } from '@graphql-cache/host/noop-host';
import type { CacheHost } from '@graphql-cache/host/types';
import { Telemetry } from '@macro-inc/observability';
import { authServiceClient } from '@service-auth/client';
import type { GithubPullRequestMergeOptions } from '@service-auth/generated/schemas';
import { storageServiceClient } from '@service-storage/client';
import type {
  ForeignEntity,
  StoredGithubPullRequest,
} from '@service-storage/generated/schemas';
import { isCancelledError, QueryObserver } from '@tanstack/query-core';
import { ok } from 'neverthrow';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fetchGithubPullRequestMergeOptions } from './github-pull-requests';
import { prAutoMergeMutationOptions } from './pr-auto-merge';
import { invalidateActivePrGithubQueries } from './pr-detail-sync';
import { prSourceContextQueryOptions } from './pr-source-context';

vi.mock('@core/constant/allBlocks', () => ({
  blockNameToDefaultFile: (block: unknown) => String(block),
  itemToSafeName: (item: unknown) => String(item),
}));
vi.mock('@core/context/channels', () => ({ useChannelDirectory: vi.fn() }));
vi.mock('@core/user', () => ({ emailToId: vi.fn() }));
const refreshLists = vi.hoisted(() => vi.fn(async () => {}));
const account = vi.hoisted(() => ({ userId: 'viewer', session: 1 }));
const getCacheHost = vi.hoisted(() => vi.fn<() => CacheHost | undefined>());
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupCacheHost: getCacheHost,
}));
vi.mock('@queries/auth/account-scope', () => ({
  currentQueryAccount: () => ({ ...account }),
  assertQueryAccount: (captured: typeof account) => {
    if (
      captured.userId !== account.userId ||
      captured.session !== account.session
    ) {
      throw new Error('Query account changed');
    }
  },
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
import { pullRequestMentionKeys, reviewsMergeabilityKeys } from './keys';
import { pullRequestLookupIsDue, readCachedPullRequest } from './pr-mention';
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

beforeEach(() => {
  queryClient.clear();
  vi.clearAllMocks();
  account.session = 1;
  getCacheHost.mockReset();
});

describe('PR gateway updates', () => {
  it('fences pending Soup PR responses without copying gateway metadata', async () => {
    const host = createNoopCacheHost();
    getCacheHost.mockReturnValue(host);
    const write = vi.spyOn(host, 'writeQuery');
    const read = vi.spyOn(host, 'readQuery');
    const version = externalWriteVersion(host);
    // A same-timestamp update still invalidates a previously dispatched page.
    queryClient.setQueryData(byKey, entity);
    const pending = handlePullRequestUpdated({
      ...entity,
      metadata: { status: 'closed' },
    });
    expect(
      predatesExternalWrite(host, version, {
        __typename: 'GraphqlSoupForeignEntity',
        id: entity.id,
        updatedAt: entity.updatedAt,
        sourceMetadata: { status: 'open' },
      })
    ).toBe(true);
    await pending;
    expect(
      predatesExternalWrite(host, version, {
        __typename: 'GraphqlSoupDocument',
        id: 'document-1',
      })
    ).toBe(false);
    expect(
      predatesExternalWrite(host, externalWriteVersion(host), {
        __typename: 'GraphqlSoupForeignEntity',
        id: entity.id,
      })
    ).toBe(false);
    expect(write).not.toHaveBeenCalled();
    expect(read).not.toHaveBeenCalled();
    expect(queryClient.getQueryData(byId)).toMatchObject({
      metadata: { status: 'closed' },
    });
  });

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

  it('revalidates only matching live GitHub queries and conflict batches, not lists', async () => {
    const liveKey = [
      ...prMergeabilityQueryKey('personal-copy'),
      'owner',
      'repo',
      12,
    ];
    const unrelatedLiveKey = [
      ...prMergeabilityQueryKey('unrelated'),
      'owner',
      'other-repo',
      99,
    ];

    const conflictsKey = reviewsMergeabilityKeys.mergeability([
      'owner/repo#12',
    ]).queryKey;
    const unrelatedConflictsKey = reviewsMergeabilityKeys.mergeability([
      'owner/repo#99',
    ]).queryKey;
    const listKey = ['reviews-list'];
    queryClient.setQueryData(liveKey, 'mergeable');
    queryClient.setQueryData(unrelatedLiveKey, 'mergeable');

    for (const key of [conflictsKey, unrelatedConflictsKey, listKey]) {
      queryClient.setQueryData(key, []);
    }

    await handlePullRequestUpdated({
      ...entity,
      metadata: { status: 'closed' },
    });

    expect(queryClient.getQueryState(liveKey)?.isInvalidated).toBe(true);
    expect(queryClient.getQueryState(conflictsKey)?.isInvalidated).toBe(true);
    expect(queryClient.getQueryState(unrelatedLiveKey)?.isInvalidated).toBe(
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
  it.each([prMergeabilityQueryKey, prMergeOptionsQueryKey])(
    'refreshes related live reads and identity context on repository pushes',
    async (key) => {
      const relatedKey = [...key('related'), 'owner', 'repo', 11];
      const inactiveKey = [
        ...prMergeOptionsQueryKey('inactive'),
        'owner',
        'repo',
        10,
      ];
      const unrelatedKey = [
        ...prMergeabilityQueryKey('unrelated'),
        'owner',
        'different',
        11,
      ];
      const relatedRead = vi.fn(async () => 'mergeable');
      const identityKey = prSourceContextQueryOptions('related', true, {
        ...account,
      }).queryKey;
      const identityData = {
        linkedMacroUsers: {},
        prRef: { owner: 'owner', repo: 'repo', number: 11 },
      };
      const identityRead = vi.fn(async () => identityData);
      queryClient.setQueryData(identityKey, identityData);
      const identity = new QueryObserver(queryClient, {
        queryKey: identityKey,
        queryFn: identityRead,
        staleTime: Infinity,
      });
      const stopIdentity = identity.subscribe(() => {});
      const unrelatedRead = vi.fn(async () => 'mergeable');
      queryClient.setQueryData(relatedKey, 'unknown');
      queryClient.setQueryData(inactiveKey, { autoMerge: null });
      queryClient.setQueryData(unrelatedKey, 'unknown');
      const first = new QueryObserver(queryClient, {
        queryKey: relatedKey,
        queryFn: relatedRead,
        staleTime: Infinity,
      });
      const other = new QueryObserver(queryClient, {
        queryKey: unrelatedKey,
        queryFn: unrelatedRead,
        staleTime: Infinity,
      });
      const unsubscribe = first.subscribe(() => {});
      const stopOther = other.subscribe(() => {});
      try {
        await handlePullRequestUpdated(entity);
        expect(relatedRead).toHaveBeenCalledOnce();
        expect(unrelatedRead).not.toHaveBeenCalled();
        expect(identityRead).toHaveBeenCalledOnce();
        expect(queryClient.getQueryState(inactiveKey)?.isInvalidated).toBe(
          true
        );
        expect(queryClient.getQueryState(inactiveKey)?.fetchStatus).toBe(
          'idle'
        );
      } finally {
        unsubscribe();
        stopOther();
        first.destroy();
        other.destroy();
        stopIdentity();
        identity.destroy();
      }
    }
  );

  it.each([100, 200])(
    'bounds copy-update fanout with %i cached records',
    async (count) => {
      const rows = Array.from({ length: count }, (_, index) => {
        const id = `019f0000-0000-7000-8000-${String(index + 1).padStart(12, '0')}`;
        const repo = index < 2 ? 'repo' : 'other-repo';
        const number = index < 2 ? 12 : 100 + index;
        const githubKey = `owner/${repo}/pull/${number}`;
        return {
          ...entity,
          id,
          foreignEntityId: githubKey,
          metadata: { ...entity.metadata, githubKey, repo, number },
        };
      });
      for (const row of rows) {
        queryClient.setQueryData(
          pullRequestMentionKeys.foreignEntity(row.id).queryKey,
          { ...entity, id: row.id, foreignEntityId: row.foreignEntityId }
        );
      }
      queryClient.setQueryData(byKey, entity);
      const releases: (() => void)[] = [];
      const mergeabilityReads: string[] = [];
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
          [
            ...prMergeabilityQueryKey(row.id),
            'owner',
            'repo',
            Number(row.foreignEntityId.split('/').at(-1)),
          ],
          'mergeable',
          async () => {
            mergeabilityReads.push(row.id);
            return 'mergeable';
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
      const reads = vi.spyOn(queryClient, 'getQueryData');
      try {
        for (const [phase, index, updatedAt] of [
          ['personal', 0, '2026-09-14T00:02:00Z'],
          ['team', 1, '2026-09-14T00:01:00Z'],
          ['unrelated', count - 1, '2026-09-14T00:03:00Z'],
        ] as const) {
          mergeabilityReads.length = 0;
          conflicts.mockClear();
          statistics.mockClear();
          reads.mockClear();
          const started = performance.now();
          await handlePullRequestUpdated({
            ...entity,
            id: rows[index].id,
            foreignEntityId: rows[index].foreignEntityId,
            metadata: { ...rows[index].metadata, status: 'merged' },
            updatedAt,
          });
          const elapsedMs = performance.now() - started;
          const cachedReads = reads.mock.calls.length;
          const target = phase !== 'unrelated';
          expect([...mergeabilityReads].sort()).toEqual(
            target ? [rows[0].id, rows[1].id].sort() : []
          );
          expect(conflicts).toHaveBeenCalledTimes(target ? 1 : 0);
          expect(statistics).toHaveBeenCalledTimes(target ? 2 : 0);
          expect(cachedReads).toBe(4);
          expect(
            queryClient.getQueryData<ForeignEntity>(
              pullRequestMentionKeys.foreignEntity(rows[index].id).queryKey
            )?.metadata
          ).toEqual({ ...rows[index].metadata, status: 'merged' });
          console.info(
            'COPY_UPDATE_FANOUT',
            JSON.stringify({
              cachedRecords: count,
              phase,
              cachedReads,
              mergeabilityReads: mergeabilityReads.length,
              returnedLiveRows: mergeabilityReads.length,
              conflictBatchReads: conflicts.mock.calls.length,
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

describe('live GitHub query cancellation', () => {
  it('cancels a superseded PR push before its old response settles', async () => {
    for (const failFirst of [false, true]) {
      const id = '019a5faa-d2cd-7c55-8e8a-23aac4f0bc88';
      let release!: () => void;
      let firstSignal: AbortSignal | undefined;
      let started!: () => void;
      const oldGate = new Promise<void>((resolve) => {
        release = resolve;
      });
      const firstRead = new Promise<void>((resolve) => {
        started = resolve;
      });
      const read = vi
        .fn()
        .mockImplementationOnce(async ({ signal }: { signal: AbortSignal }) => {
          firstSignal = signal;
          started();
          await oldGate;
          if (failFirst) throw new Error('Old read failed');
          return 'before-push';
        })
        .mockResolvedValue('latest');
      const key = prMergeabilityQueryKey(id);
      const observer = new QueryObserver(queryClient, {
        queryKey: key,
        queryFn: read,
        initialData: 'old',
        staleTime: Infinity,
        retry: false,
      });
      const unsubscribe = observer.subscribe(() => {});
      const payload = {
        id,
        foreignEntityId: 'example/repo/pull/7',
        foreignEntitySource: 'github_pull_request',
        metadata: {},
        storedForId: '019a5faa-d2cd-7c55-8e8a-23aac4f0bc89',
        storedForAuthEntity: 'team',
        createdAt: '2026-11-01T10:00:00Z',
        updatedAt: '2026-11-02T10:00:00Z',
      };
      const first = handlePullRequestUpdated(payload);
      try {
        await firstRead;
        await handlePullRequestUpdated({
          ...payload,
          updatedAt: '2026-11-02T10:01:00Z',
        });
        expect(firstSignal?.aborted).toBe(true);
        expect(read).toHaveBeenCalledTimes(2);
        expect(queryClient.getQueryData(key)).toBe('latest');
        release();
        await first;
        expect(queryClient.getQueryData(key)).toBe('latest');
      } finally {
        release();
        await first;
        unsubscribe();
        observer.destroy();
        queryClient.clear();
      }
    }
  });

  it('marks inactive mergeability stale without refetching it', async () => {
    const id = 'inactive-id';
    const read = vi.fn().mockResolvedValue('stored');
    const options = {
      queryKey: prMergeabilityQueryKey(id),
      queryFn: read,
      staleTime: Infinity,
    };
    await queryClient.fetchQuery(options);
    read.mockClear();
    await invalidateActivePrGithubQueries(queryClient, id);
    expect(read).not.toHaveBeenCalled();
    expect(
      queryClient.getQueryState(prMergeabilityQueryKey(id))?.isInvalidated
    ).toBe(true);
    const observer = new QueryObserver(queryClient, options);
    const unsubscribe = observer.subscribe(() => {});
    try {
      await vi.waitFor(() => expect(read).toHaveBeenCalledOnce());
      expect(queryClient.getQueryData(options.queryKey)).toBe('stored');
      await vi.waitFor(() =>
        expect(queryClient.getQueryState(options.queryKey)?.isInvalidated).toBe(
          false
        )
      );
    } finally {
      unsubscribe();
      observer.destroy();
    }
  });

  it('keeps an inactive query stale when its pre-push read completes', async () => {
    const id = 'inactive-pending';
    const key = prMergeabilityQueryKey(id);
    queryClient.setQueryData(key, 'old');
    let release!: (value: string) => void;
    const earlier = queryClient.fetchQuery({
      queryKey: key,
      queryFn: () =>
        new Promise<string>((resolve) => {
          release = resolve;
        }),
      staleTime: 0,
    });
    const settled = earlier.catch((error: unknown) => {
      expect(isCancelledError(error)).toBe(true);
    });
    await invalidateActivePrGithubQueries(queryClient, id);
    release('before-push');
    await settled;
    expect(queryClient.getQueryData(key)).toBe('old');
    expect(queryClient.getQueryState(key)?.isInvalidated).toBe(true);
  });
  it('cancels an active read started before invalidation', async () => {
    const id = 'earlier-read';
    let release!: () => void;
    let signal: AbortSignal | undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    const read = vi
      .fn()
      .mockImplementationOnce(async (context: { signal: AbortSignal }) => {
        signal = context.signal;
        await gate;
        return 'before-push';
      })
      .mockResolvedValue('after-push');
    const key = prMergeabilityQueryKey(id);
    const observer = new QueryObserver(queryClient, {
      queryKey: key,
      queryFn: read,
      initialData: 'old',
      staleTime: Infinity,
    });
    const unsubscribe = observer.subscribe(() => {});
    const earlier = observer.refetch();
    try {
      const pushed = invalidateActivePrGithubQueries(queryClient, id);
      expect(signal?.aborted).toBe(true);
      await pushed;
      expect(read).toHaveBeenCalledTimes(2);
      release();
      await earlier;
      expect(queryClient.getQueryData(key)).toBe('after-push');
      expect(queryClient.getQueryState(key)?.isInvalidated).toBe(false);
    } finally {
      release();
      unsubscribe();
      observer.destroy();
    }
  });

  it('cancels a replacement read when a newer push arrives', async () => {
    const id = 'replacement-read';
    let releaseOld!: () => void;
    let releaseReplacement!: () => void;
    const oldGate = new Promise<void>((resolve) => {
      releaseOld = resolve;
    });
    const replacementGate = new Promise<void>((resolve) => {
      releaseReplacement = resolve;
    });
    let replacementStarted!: () => void;
    const replacementStart = new Promise<void>((resolve) => {
      replacementStarted = resolve;
    });
    const signals: AbortSignal[] = [];
    const read = vi
      .fn()
      .mockImplementationOnce(async ({ signal }: { signal: AbortSignal }) => {
        signals.push(signal);
        await oldGate;
        return 'before-push';
      })
      .mockImplementationOnce(async ({ signal }: { signal: AbortSignal }) => {
        signals.push(signal);
        replacementStarted();
        await replacementGate;
        return 'first-push';
      })
      .mockResolvedValue('second-push');
    const key = prMergeabilityQueryKey(id);
    const observer = new QueryObserver(queryClient, {
      queryKey: key,
      queryFn: read,
      initialData: 'old',
      staleTime: Infinity,
    });
    const unsubscribe = observer.subscribe(() => {});
    const old = observer.refetch();
    try {
      const first = invalidateActivePrGithubQueries(queryClient, id);
      await replacementStart;
      const second = invalidateActivePrGithubQueries(queryClient, id);
      expect(signals.map((signal) => signal.aborted)).toEqual([true, true]);
      await second;
      expect(read).toHaveBeenCalledTimes(3);
      expect(queryClient.getQueryData(key)).toBe('second-push');
      releaseOld();
      releaseReplacement();
      await Promise.all([old, first]);
      expect(queryClient.getQueryData(key)).toBe('second-push');
    } finally {
      releaseOld();
      releaseReplacement();
      unsubscribe();
      observer.destroy();
    }
  });

  it('starts each newer active read without a trailing queue', async () => {
    const id = 'successive-pushes';
    let releaseFirst!: () => void;
    let releaseSecond!: () => void;
    const firstGate = new Promise<void>((resolve) => {
      releaseFirst = resolve;
    });
    const secondGate = new Promise<void>((resolve) => {
      releaseSecond = resolve;
    });
    let firstStarted!: () => void;
    let secondStarted!: () => void;
    const firstStart = new Promise<void>((resolve) => {
      firstStarted = resolve;
    });
    const secondStart = new Promise<void>((resolve) => {
      secondStarted = resolve;
    });
    const read = vi
      .fn()
      .mockImplementationOnce(async () => {
        firstStarted();
        await firstGate;
        return 'first';
      })
      .mockImplementationOnce(async () => {
        secondStarted();
        await secondGate;
        return 'second';
      })
      .mockResolvedValue('latest');
    const key = prMergeabilityQueryKey(id);
    const observer = new QueryObserver(queryClient, {
      queryKey: key,
      queryFn: read,
      initialData: 'old',
      staleTime: Infinity,
    });
    const unsubscribe = observer.subscribe(() => {});
    try {
      const first = invalidateActivePrGithubQueries(queryClient, id);
      await firstStart;
      const second = invalidateActivePrGithubQueries(queryClient, id);
      await secondStart;
      const latest = invalidateActivePrGithubQueries(queryClient, id);
      await latest;
      expect(read).toHaveBeenCalledTimes(3);
      expect(queryClient.getQueryData(key)).toBe('latest');
      releaseFirst();
      releaseSecond();
      await Promise.all([first, second]);
      expect(queryClient.getQueryData(key)).toBe('latest');
    } finally {
      releaseFirst();
      releaseSecond();
      unsubscribe();
      observer.destroy();
    }
  });
});

describe('automatic merge revalidation', () => {
  const target = { owner: 'owner', repo: 'repo', number: 12 };
  it('does not revalidate live reads when their action account retires during cancellation', async () => {
    const captured = { ...account };
    const key = prMergeOptionsQueryOptions('retired-refresh', target).queryKey;
    const read = vi.fn().mockResolvedValue('fresh');
    const observer = new QueryObserver(queryClient, {
      queryKey: key,
      queryFn: read,
      initialData: 'current',
      staleTime: Infinity,
    });
    const unsubscribe = observer.subscribe(() => {});
    let release!: () => void;
    const blocked = new Promise<void>((resolve) => {
      release = resolve;
    });
    let announce!: () => void;
    const started = new Promise<void>((resolve) => {
      announce = resolve;
    });
    const originalCancel = queryClient.cancelQueries.bind(queryClient);
    const cancel = vi
      .spyOn(queryClient, 'cancelQueries')
      .mockImplementation(async (filters) => {
        await originalCancel(filters);
        announce();
        await blocked;
      });
    try {
      const refresh = invalidateActivePrGithubQueries(
        queryClient,
        'retired-refresh',
        () =>
          captured.userId === account.userId &&
          captured.session === account.session
      );
      await started;
      account.session += 1;
      release();
      await refresh;
      expect(read).not.toHaveBeenCalled();
      expect(queryClient.getQueryState(key)?.isInvalidated).toBe(false);
    } finally {
      release();
      cancel.mockRestore();
      unsubscribe();
      observer.destroy();
    }
  });

  it('revalidates auto-merge without publishing the mutation response', async () => {
    const disabled: GithubPullRequestMergeOptions = {
      allowedMergeMethods: ['squash'],
      defaultMergeMethod: 'squash',
      autoMergeAllowed: true,
      autoMerge: null,
      mergeQueue: { required: false, mergeMethod: null, entry: null },
      viewerCanEnableAutoMerge: true,
      viewerCanDisableAutoMerge: false,
    };
    const enabled: GithubPullRequestMergeOptions = {
      ...disabled,
      autoMerge: { mergeMethod: 'squash', enabledByLogin: 'reviewer' },
      viewerCanDisableAutoMerge: true,
    };
    let release: (() => void) | undefined;
    const oldGate = new Promise<void>((resolve) => {
      release = resolve;
    });
    let releaseFresh: (() => void) | undefined;
    let announceFresh: (() => void) | undefined;
    const freshGate = new Promise<void>((resolve) => {
      releaseFresh = resolve;
    });
    const freshStarted = new Promise<void>((resolve) => {
      announceFresh = resolve;
    });
    vi.spyOn(authServiceClient, 'getGithubPullRequestMergeOptions')
      .mockImplementationOnce(async () => {
        await oldGate;
        return ok(disabled);
      })
      .mockImplementation(async () => {
        announceFresh?.();
        await freshGate;
        return ok(enabled);
      });
    vi.spyOn(
      authServiceClient,
      'setGithubPullRequestAutoMerge'
    ).mockResolvedValue(ok(enabled));
    const options = prMergeOptionsQueryOptions('mutated-options', target);
    let originalWork: Promise<GithubPullRequestMergeOptions> | undefined;
    let freshWork: Promise<GithubPullRequestMergeOptions> | undefined;
    const observed: boolean[] = [];
    const observer = new QueryObserver(queryClient, {
      ...options,
      initialData: disabled,
      staleTime: Infinity,
      queryFn: () => {
        const work = fetchGithubPullRequestMergeOptions(target);
        if (!originalWork) originalWork = work;
        else freshWork = work;
        return work;
      },
    });
    const unsubscribe = observer.subscribe((result) => {
      if (result.data) observed.push(result.data.autoMerge !== null);
    });
    const earlier = observer.refetch();
    const mutation = queryClient
      .getMutationCache()
      .build(queryClient, prAutoMergeMutationOptions(queryClient));
    try {
      await mutation.execute({
        id: 'mutated-options',
        request: { ...target, enabled: true, mergeMethod: 'squash' },
        queryAccount: { ...account },
        traceContext: Telemetry.captureContext(),
      });
      await freshStarted;
      expect(queryClient.getQueryData(options.queryKey)).toEqual(disabled);
      expect(observed).not.toContain(true);
      release?.();
      await originalWork;
      await earlier;
      expect(queryClient.getQueryData(options.queryKey)).toEqual(disabled);
      releaseFresh?.();
      await freshWork;
      await vi.waitFor(() => {
        expect(queryClient.getQueryData(options.queryKey)).toEqual(enabled);
      });
      const confirmed = observed.indexOf(true);
      expect(confirmed).toBeGreaterThanOrEqual(0);
      expect(observed.slice(confirmed)).not.toContain(false);
      expect(
        authServiceClient.setGithubPullRequestAutoMerge
      ).toHaveBeenCalledWith(
        expect.objectContaining({ enabled: true, mergeMethod: 'squash' })
      );
    } finally {
      release?.();
      releaseFresh?.();
      await freshWork;
      unsubscribe();
      observer.destroy();
    }
  });
});

describe('PR source context cache ownership', () => {
  const reference = { owner: 'owner', repo: 'repo', number: 12 };
  const response = {
    id: entity.id,
    ...reference,
    githubKey: entity.foreignEntityId,
    url: 'https://github.com/owner/repo/pull/12',
    title: 'REST title must not replace Soup',
    status: 'closed',
    assignees: [],
    draft: false,
    comments: [],
    checks: [],
    labels: [],
    requestedReviewerGithubUserIds: [],
    reviews: [],
    stack: {
      id: 'rest-stack',
      source: 'provider_native',
      position: 1,
      items: [
        {
          providerId: 'PR_12',
          macroPrId: entity.id,
          number: 12,
          title: 'REST stack must not replace Soup',
          status: 'closed',
          url: 'https://github.com/owner/repo/pull/12',
        },
      ],
    },
    linkedMacroUsers: { '7': 'viewer' },
  } satisfies StoredGithubPullRequest;

  it('fetches identity links by record id without awaiting a Soup PR reference or caching a stack', async () => {
    const read = vi
      .spyOn(storageServiceClient, 'getGithubPullRequest')
      .mockResolvedValue(ok(response));
    try {
      const options = prSourceContextQueryOptions(entity.id, true, {
        ...account,
      });
      const result = await queryClient.fetchQuery(options);
      expect(result).toEqual({
        linkedMacroUsers: { '7': 'viewer' },
        prRef: reference,
      });
      expect(queryClient.getQueryData(options.queryKey)).toEqual(result);
      expect(result).not.toHaveProperty('title');
      expect(result).not.toHaveProperty('status');
      expect(result).not.toHaveProperty('comments');
      expect(result).not.toHaveProperty('stack');
      expect(read).toHaveBeenCalledExactlyOnceWith({ id: entity.id });
    } finally {
      read.mockRestore();
    }
  });

  it('recovers a transient context failure with one bounded retry', async () => {
    const read = vi
      .spyOn(storageServiceClient, 'getGithubPullRequest')
      .mockRejectedValueOnce(new Error('Transient provider failure'))
      .mockResolvedValueOnce(ok(response));
    try {
      const result = await queryClient.fetchQuery({
        ...prSourceContextQueryOptions(entity.id, true, { ...account }),
        retryDelay: 0,
      });
      expect(result).toEqual({
        linkedMacroUsers: { '7': 'viewer' },
        prRef: reference,
      });
      expect(read).toHaveBeenCalledTimes(2);
    } finally {
      read.mockRestore();
    }
  });

  it('fences late source context after a replacement sign-in', async () => {
    let complete!: (
      value: Awaited<
        ReturnType<typeof storageServiceClient.getGithubPullRequest>
      >
    ) => void;
    const pending = new Promise<
      Awaited<ReturnType<typeof storageServiceClient.getGithubPullRequest>>
    >((resolve) => {
      complete = resolve;
    });
    const read = vi
      .spyOn(storageServiceClient, 'getGithubPullRequest')
      .mockReturnValue(pending);
    try {
      const options = prSourceContextQueryOptions(entity.id, true, {
        ...account,
      });
      const request = queryClient.fetchQuery(options);
      account.session += 1;
      complete(ok(response));
      await expect(request).rejects.toThrow('Query account changed');
      expect(queryClient.getQueryData(options.queryKey)).toBeUndefined();
      expect(
        prSourceContextQueryOptions(entity.id, true, { ...account }).queryKey
      ).not.toEqual(options.queryKey);
    } finally {
      read.mockRestore();
    }
  });
});

describe('what the cache knows about a pull request', () => {
  const failed = (queryKey: readonly unknown[]) =>
    queryClient
      .fetchQuery({
        queryKey,
        queryFn: () => Promise.reject(new Error('forbidden')),
        staleTime: 0,
      })
      .catch(() => undefined);

  it('is undefined until a lookup settles, so opening falls back without waiting', () => {
    expect(readCachedPullRequest({ id: entity.id })).toBeUndefined();
    expect(
      readCachedPullRequest({ githubKey: entity.foreignEntityId })
    ).toBeUndefined();
  });

  it('reads a settled miss or a failed lookup as not openable in Macro', async () => {
    queryClient.setQueryData(byKey, null);
    expect(readCachedPullRequest({ githubKey: entity.foreignEntityId })).toBe(
      null
    );
    await failed(byId);
    expect(readCachedPullRequest({ id: entity.id })).toBe(null);
  });

  it('is undefined while a first lookup is in flight', async () => {
    const pending = queryClient.fetchQuery({
      queryKey: byId,
      queryFn: () => new Promise<never>(() => undefined),
    });
    expect(readCachedPullRequest({ id: entity.id })).toBeUndefined();
    expect(pullRequestLookupIsDue({ id: entity.id })).toBe(false);
    await queryClient.cancelQueries({ queryKey: byId });
    await expect(pending).rejects.toBeDefined();
  });

  it('still reads a miss while a failed lookup is fetched again', async () => {
    await failed(byId);
    const again = queryClient.fetchQuery({
      queryKey: byId,
      queryFn: () => new Promise<never>(() => undefined),
      staleTime: 0,
    });
    expect(readCachedPullRequest({ id: entity.id })).toBe(null);
    await queryClient.cancelQueries({ queryKey: byId });
    await expect(again).rejects.toBeDefined();
  });

  it('does not look a recent miss up again until it is stale', async () => {
    expect(pullRequestLookupIsDue({ id: entity.id })).toBe(true);
    await failed(byId);
    expect(pullRequestLookupIsDue({ id: entity.id })).toBe(false);
    queryClient.setQueryData(byKey, null, { updatedAt: Date.now() - 61_000 });
    expect(pullRequestLookupIsDue({ githubKey: entity.foreignEntityId })).toBe(
      true
    );
  });

  it('keeps a confirmed record through a failed refetch, and prefers the Macro id', async () => {
    queryClient.setQueryData(byKey, null);
    queryClient.setQueryData(byId, entity);
    await failed(byId);
    expect(
      readCachedPullRequest({
        id: entity.id,
        githubKey: entity.foreignEntityId,
      })
    ).toEqual(entity);
  });
});
