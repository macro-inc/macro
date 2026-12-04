import { TEST_AUTHORITY_GENERATION } from '@graphql-cache/authority-fixture';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createPeopleCache } from '../people/host';
import {
  PEOPLE_UNSUPPORTED,
  type PeopleReferenceRequest,
  type PeopleSearch,
} from '../people/protocol';
import { unsupportedContactSync } from '../people/test-support';
import { INITIAL_CACHE_REVISION } from '../protocol';
import { CacheSettlementUnwrittenError } from './errors';
import { createNoopCacheHost } from './noop-host';
import { createRetirableCacheHost, retainCacheHost } from './retirable-host';
import type { CacheHost } from './types';

const QUERY = { query: 'query Q { user { id } }', operationName: 'Q' };

/** A host whose every call fails like a disposed worker host. */
function disposedLikeHost(): CacheHost {
  const rejecting = createNoopCacheHost();
  const disposed = () =>
    Promise.reject(new Error('cache worker host was disposed'));
  return {
    ...rejecting,
    clientId: 'inner-client',
    disabled: false,
    currentStorageGeneration: vi.fn(async () => 'generation-1'),
    readQuery: vi.fn(disposed),
    writeQuery: vi.fn(disposed),
    search: vi.fn(disposed),
    teardown: vi.fn(disposed),
    dispose: vi.fn(),
  };
}

describe('createRetirableCacheHost', () => {
  beforeEach(() => {
    vi.spyOn(console, 'warn');
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it('delegates to the wrapped host until it is retired', async () => {
    const inner = disposedLikeHost();
    const host = createRetirableCacheHost(inner);

    expect(host.clientId).toBe('inner-client');
    expect(host.disabled).toBe(false);
    await expect(host.currentStorageGeneration()).resolves.toBe('generation-1');
    await expect(host.readQuery(QUERY)).rejects.toThrow(
      'cache worker host was disposed'
    );
    expect(inner.readQuery).toHaveBeenCalledOnce();
  });

  it('forwards its owner being ready until it is retired', () => {
    let report: (() => void) | undefined;
    const inner: CacheHost = {
      ...disposedLikeHost(),
      onOwnerReady: (cb) => {
        report = cb;
        return () => undefined;
      },
    };
    const host = createRetirableCacheHost(inner);
    const ready = vi.fn();
    host.onOwnerReady?.(ready);
    report?.();
    host.dispose();
    report?.();
    expect(ready).toHaveBeenCalledOnce();
    expect(() => host.onOwnerReady?.(ready)()).not.toThrow();
  });

  it('turns every captured reference into a disabled cache on dispose', async () => {
    const inner = disposedLikeHost();
    const host = createRetirableCacheHost(inner);

    host.dispose();

    expect(inner.dispose).toHaveBeenCalledOnce();
    // The owner already logged why it retired the cache.
    expect(console.warn).not.toHaveBeenCalled();
    expect(host.disabled).toBe(true);
    expect(host.clientId).toBe('inner-client');
    // Durable checkpoints must not trust a generation from a retired cache.
    await expect(host.currentStorageGeneration()).rejects.toThrow(
      'normalized GraphQL cache is unavailable'
    );
    await expect(host.readQuery(QUERY)).resolves.toEqual({ kind: 'miss' });
    await expect(
      host.writeQuery({
        generation: TEST_AUTHORITY_GENERATION,
        ...QUERY,
        data: { user: { id: 'u' } },
      })
    ).resolves.toMatchObject({ revision: INITIAL_CACHE_REVISION });
    await expect(
      host.search({ profile: 'quick-access-v1', query: '', limit: 10 })
    ).resolves.toEqual({ documents: [], nextCursor: null });
    await expect(host.teardown(1)).resolves.toBeUndefined();
    expect(inner.readQuery).not.toHaveBeenCalled();
    expect(inner.writeQuery).not.toHaveBeenCalled();
    expect(inner.search).not.toHaveBeenCalled();
    expect(inner.teardown).not.toHaveBeenCalled();
  });

  it("forwards a filter read's priority and signal", async () => {
    const inner = createNoopCacheHost();
    const entityFilter = vi.spyOn(inner, 'entityFilter');
    const host = createRetirableCacheHost(inner);
    const args = {
      filters: {},
      sortMethod: 'UPDATED_AT',
      sortDirection: 'DESC',
      limit: 1,
    } as const;
    const options = {
      priority: 'typed-search',
      signal: new AbortController().signal,
    } as const;
    await host.entityFilter(args, options);
    expect(entityFilter).toHaveBeenCalledWith(args, options);
  });

  it('forwards retry accounting and permanent-failure codes', async () => {
    const inner = createNoopCacheHost();
    const defer = vi
      .spyOn(inner, 'deferOptimisticWrite')
      .mockResolvedValue({ kind: 'deferred' });
    const rollback = vi
      .spyOn(inner, 'rollbackOptimisticWrite')
      .mockResolvedValue({
        kind: 'rolled-back',
        revision: INITIAL_CACHE_REVISION,
        revisionAdvanced: false,
        changed: [],
        affectedOps: [],
        reset: false,
      });
    const host = createRetirableCacheHost(inner);
    const claim = { owner: 'runner', generation: '2' };
    await host.deferOptimisticWrite('1', claim, 100, 'server failed', true);
    expect(defer).toHaveBeenCalledWith('1', claim, 100, 'server failed', true);
    await host.rollbackOptimisticWrite(
      '1',
      claim,
      'exhausted',
      'MUTATION_RETRY_EXHAUSTED'
    );
    expect(rollback).toHaveBeenCalledWith(
      '1',
      claim,
      'exhausted',
      'MUTATION_RETRY_EXHAUSTED'
    );
  });

  it('refuses a settlement that arrives after retirement, writing nothing', async () => {
    const commit = vi.fn(async () => ({
      kind: 'committed' as const,
      revision: INITIAL_CACHE_REVISION,
      revisionAdvanced: false,
      changed: [],
      affectedOps: [],
      reset: false,
    }));
    const inner = {
      ...createNoopCacheHost(),
      disabled: false,
      commitOptimisticWrite: commit,
    };
    const host = createRetirableCacheHost(inner);
    // The queue runner captured the wrapper when it claimed the head.
    const settle = host.commitOptimisticWrite;
    const claim = { owner: 'runner', generation: '2' };
    const args = {
      generation: 'g',
      query: 'mutation M { m }',
      data: { m: true },
    };
    host.dispose();
    await expect(settle('1', claim, args)).rejects.toBeInstanceOf(
      CacheSettlementUnwrittenError
    );
    await expect(
      host.deferOptimisticWrite('1', claim, 0, 'retry')
    ).rejects.toBeInstanceOf(CacheSettlementUnwrittenError);
    await expect(
      host.rollbackOptimisticWrite('1', claim, 'failed')
    ).rejects.toBeInstanceOf(CacheSettlementUnwrittenError);
    expect(commit).not.toHaveBeenCalled();
  });

  it('settles a head claimed before retirement through the host that claimed it', async () => {
    vi.useFakeTimers();
    const written = {
      revision: INITIAL_CACHE_REVISION,
      revisionAdvanced: false,
      changed: [],
      affectedOps: [],
      reset: false,
    };
    const head = (transactionId: string) => ({
      transactionId,
      uuid: `mutation-${transactionId}`,
      superseded: false,
      requiresConfirmation: false,
      leaseGeneration: '1',
      query: 'mutation M { m }',
      variables: {},
      attemptCount: 0,
      serverFailureCount: 0,
    });
    const commit = vi.fn(async () => ({
      kind: 'committed' as const,
      ...written,
    }));
    const dispose = vi.fn();
    const inner: CacheHost = {
      ...createNoopCacheHost(),
      disabled: false,
      claimNextMutation: vi.fn(async () => head('1')),
      enqueueOptimisticMutation: vi.fn(async () => ({
        ...written,
        transactionId: '2',
        upsertKind: { kind: 'inserted' as const },
        initialClaim: { kind: 'claimed' as const, mutation: head('2') },
      })),
      commitOptimisticWrite: commit,
      dispose,
    };
    const host = createRetirableCacheHost(inner);
    const claim = { owner: 'runner', generation: '1' };
    const args = { generation: 'g', query: 'mutation M { m }', data: {} };
    await host.claimNextMutation('runner', 0, 300_000);
    await host.enqueueOptimisticMutation(
      { uuid: 'mutation-2', query: 'mutation M { m }', data: {} } as never,
      { owner: 'runner', nowMs: 0, leaseExpiresAtMs: 300_000 }
    );
    host.dispose();
    // The engine is kept for the claimed heads, and writes their answers.
    expect(dispose).not.toHaveBeenCalled();
    await expect(host.commitOptimisticWrite('1', claim, args)).resolves.toEqual(
      expect.objectContaining({ kind: 'committed' })
    );
    expect(dispose).not.toHaveBeenCalled();
    // A second answer for the same head finds no pin, and nothing to write it.
    await expect(
      host.commitOptimisticWrite('1', claim, args)
    ).rejects.toBeInstanceOf(CacheSettlementUnwrittenError);
    // Past its lease the other head lets the engine go.
    await vi.advanceTimersByTimeAsync(300_000);
    expect(dispose).toHaveBeenCalledOnce();
    await expect(
      host.commitOptimisticWrite('2', claim, args)
    ).rejects.toBeInstanceOf(CacheSettlementUnwrittenError);
    expect(commit).toHaveBeenCalledOnce();
    // Nothing claimed after retirement pins anything.
    await expect(
      host.claimNextMutation('runner', 0, 1)
    ).resolves.toBeUndefined();
    vi.useRealTimers();
  });

  it('publishes and searches people through the app wrapper, retiring captured capabilities too', async () => {
    const scope = {
      identity: 'macro|viewer@example.com',
      storageGeneration: '00000000-0000-4000-8000-000000000001',
    };
    const epoch = '00000000-0000-4000-8000-000000000002';
    const update = { scope, epoch, action: { kind: 'commit' } } as const;
    const search: PeopleSearch = {
      scope,
      mode: 'command',
      query: 'person',
      excluded: [],
      limit: 50,
      nowMs: 0,
    };
    const page = {
      kind: 'page',
      policyVersion: 3,
      people: [],
      truncated: false,
      nextCursor: null,
    };
    const references: PeopleReferenceRequest = {
      scope,
      labels: ['Person'],
      matching: 'preferFullName',
      excludeSecondaryInboxes: true,
    };
    const resolved = {
      kind: 'resolved',
      policyVersion: 4,
      matches: [{ complete: true, people: [] }],
    };
    const transport = {
      ...unsupportedContactSync,
      readSql: vi.fn().mockResolvedValue({ kind: 'unsupported' }),
      resolveReferences: vi.fn().mockResolvedValue(resolved),
      context: vi.fn().mockResolvedValue({ kind: 'ready', epoch }),
      update: vi.fn().mockResolvedValue('1'),
      search: vi.fn().mockResolvedValue(page),
    };
    const inner: CacheHost = {
      ...createNoopCacheHost(),
      disabled: false,
      people: createPeopleCache(transport),
      dispose: vi.fn(),
    };
    const host = createRetirableCacheHost(inner);
    const people = host.people;
    expect(people).toBeDefined();
    if (!people) throw new Error('Missing person capability');
    await expect(people.context(scope)).resolves.toEqual({
      kind: 'ready',
      epoch,
    });
    await expect(
      people.update(update, TEST_AUTHORITY_GENERATION)
    ).resolves.toBe('1');
    await expect(people.search(search)).resolves.toEqual(page);
    await expect(people.resolveReferences(references)).resolves.toEqual(
      resolved
    );
    expect(transport.resolveReferences.mock.calls[0][0]).toEqual(references);
    expect(transport.context.mock.calls[0][0]).toEqual(scope);
    expect(transport.update.mock.calls[0][0]).toEqual(update);
    expect(transport.search.mock.calls[0][0]).toEqual(search);

    const contextRead = people.context;
    const write = people.update;
    const searchRead = people.search;
    const referenceRead = people.resolveReferences;
    host.dispose();
    await expect(referenceRead(references)).resolves.toEqual({
      kind: 'unsupported',
    });
    await expect(contextRead(scope)).resolves.toEqual({ kind: 'unsupported' });
    await expect(searchRead(search)).resolves.toEqual({ kind: 'unsupported' });
    await expect(write(update, TEST_AUTHORITY_GENERATION)).rejects.toThrow(
      PEOPLE_UNSUPPORTED
    );
    expect(transport.context).toHaveBeenCalledOnce();
    expect(transport.update).toHaveBeenCalledOnce();
    expect(transport.search).toHaveBeenCalledOnce();
    expect(transport.resolveReferences).toHaveBeenCalledOnce();
    expect(inner.dispose).toHaveBeenCalledOnce();
  });

  it('does not mask scope or persistence errors from a supported person host', async () => {
    const scope = {
      identity: 'macro|viewer@example.com',
      storageGeneration: '00000000-0000-4000-8000-000000000001',
    };
    const error = new Error('cache hydration scope changed');
    const host = createRetirableCacheHost({
      ...createNoopCacheHost(),
      people: createPeopleCache({
        ...unsupportedContactSync,
        readSql: vi.fn().mockRejectedValue(error),
        resolveReferences: vi.fn().mockRejectedValue(error),
        context: vi.fn().mockRejectedValue(error),
        search: vi.fn().mockRejectedValue(error),
        update: vi.fn().mockRejectedValue(error),
      }),
    });
    const people = host.people;
    if (!people) throw new Error('Missing person capability');
    await expect(people.context(scope)).rejects.toBe(error);
    await expect(
      people.resolveReferences({
        scope,
        labels: ['Person'],
        matching: 'exact',
        excludeSecondaryInboxes: false,
      })
    ).rejects.toBe(error);
    await expect(
      people.search({
        scope,
        mode: 'command',
        query: '',
        excluded: [],
        limit: 50,
        nowMs: 0,
      })
    ).rejects.toBe(error);
    await expect(
      people.update(
        {
          scope,
          epoch: '00000000-0000-4000-8000-000000000002',
          action: { kind: 'commit' },
        },
        TEST_AUTHORITY_GENERATION
      )
    ).rejects.toBe(error);
    host.dispose();
  });

  it('keeps unsupported person hosts unsupported', () => {
    const host = createRetirableCacheHost(createNoopCacheHost());
    expect(host.people).toBeUndefined();
    host.dispose();
    expect(host.people).toBeUndefined();
  });

  it('retires once', () => {
    const inner = disposedLikeHost();
    const host = createRetirableCacheHost(inner);

    host.dispose();
    host.dispose();

    expect(inner.dispose).toHaveBeenCalledOnce();
  });

  it('reports an engine still opening as never ready once retired', async () => {
    let opened = false;
    const inner: CacheHost = {
      ...disposedLikeHost(),
      isReady: () => opened,
      // Still opening; a retained lease keeps the inner host alive.
      whenReady: () => new Promise<void>(() => {}),
    };
    const host = createRetirableCacheHost(inner);
    const lease = retainCacheHost(host);
    expect(host.isReady?.()).toBe(false);
    const waiting = host.whenReady?.();

    host.dispose();
    opened = true;

    await expect(waiting).resolves.toBeUndefined();
    await expect(host.whenReady?.()).resolves.toBeUndefined();
    expect(host.isReady?.()).toBe(false);
    lease?.release();
  });

  it('passes readiness through while it is current', () => {
    let opened = false;
    const host = createRetirableCacheHost({
      ...disposedLikeHost(),
      isReady: () => opened,
    });
    expect(host.isReady?.()).toBe(false);
    opened = true;
    expect(host.isReady?.()).toBe(true);
    expect(createRetirableCacheHost(disposedLikeHost()).isReady?.()).toBe(true);
  });
});

it('keeps a paused host retainable, unlike a retired one', () => {
  let paused = true;
  const inner: CacheHost = Object.defineProperties(
    { ...disposedLikeHost() },
    { disabled: { get: () => paused }, paused: { get: () => paused } }
  );
  const host = createRetirableCacheHost(inner);
  expect(host).toMatchObject({ disabled: true, paused: true });
  expect(retainCacheHost(host)?.host).toBe(inner);
  paused = false;
  expect(host).toMatchObject({ disabled: false, paused: false });
  expect(retainCacheHost(host)?.host).toBe(inner);

  host.dispose();
  paused = true;
  expect(host.disabled).toBe(true);
  expect(host.paused).toBeFalsy();
  expect(retainCacheHost(host)).toBeUndefined();
});

it('keeps the physical host alive until every idempotent lease is released', async () => {
  const inner = disposedLikeHost();
  const host = createRetirableCacheHost(inner);
  const first = retainCacheHost(host);
  const second = retainCacheHost(host);
  expect(first?.host).toBe(inner);
  expect(second?.host).toBe(inner);
  host.dispose();
  expect(host.disabled).toBe(true);
  expect(retainCacheHost(host)).toBeUndefined();
  expect(inner.dispose).not.toHaveBeenCalled();
  await expect(host.readQuery(QUERY)).resolves.toEqual({ kind: 'miss' });
  first?.release();
  first?.release();
  expect(inner.dispose).not.toHaveBeenCalled();
  second?.release();
  second?.release();
  host.dispose();
  expect(inner.dispose).toHaveBeenCalledOnce();
});

it('silences retired public subscriptions while retained storage still emits events', () => {
  let affected: Parameters<CacheHost['onOpsAffected']>[0] | undefined;
  let changed: Parameters<CacheHost['onCacheChanged']>[0] | undefined;
  let generation:
    | Parameters<CacheHost['onCacheGenerationChanged']>[0]
    | undefined;
  let settled: Parameters<CacheHost['onMutationSettled']>[0] | undefined;
  let channel: Parameters<CacheHost['onChannelChanged']>[0] | undefined;
  const inner = {
    ...createNoopCacheHost(),
    disabled: false,
    dispose: vi.fn(),
    onOpsAffected: (cb: Parameters<CacheHost['onOpsAffected']>[0]) => {
      affected = cb;
      return () => {};
    },
    onCacheChanged: (cb: Parameters<CacheHost['onCacheChanged']>[0]) => {
      changed = cb;
      return () => {};
    },
    onCacheGenerationChanged: (
      cb: Parameters<CacheHost['onCacheGenerationChanged']>[0]
    ) => {
      generation = cb;
      return () => {};
    },
    onMutationSettled: (cb: Parameters<CacheHost['onMutationSettled']>[0]) => {
      settled = cb;
      return () => {};
    },
    onChannelChanged: (cb: Parameters<CacheHost['onChannelChanged']>[0]) => {
      channel = cb;
      return () => {};
    },
  };
  const host = createRetirableCacheHost(inner);
  const callbacks = [vi.fn(), vi.fn(), vi.fn(), vi.fn(), vi.fn()];
  host.onOpsAffected(callbacks[0]);
  host.onCacheChanged(callbacks[1]);
  host.onCacheGenerationChanged(callbacks[2]);
  host.onMutationSettled(callbacks[3]);
  host.onChannelChanged(callbacks[4]);
  const retained = retainCacheHost(host);
  affected?.([1]);
  expect(callbacks[0]).toHaveBeenCalledOnce();
  callbacks[0].mockClear();
  host.dispose();
  affected?.([2]);
  changed?.(INITIAL_CACHE_REVISION);
  generation?.({ storage: 'preserved', queue: 'preserved' });
  settled?.({ transactionId: 'draft', status: 'committed' });
  channel?.({ channelId: 'c1', kind: 'changed' });
  for (const callback of callbacks) expect(callback).not.toHaveBeenCalled();
  expect(inner.dispose).not.toHaveBeenCalled();
  retained?.release();
  expect(inner.dispose).toHaveBeenCalledOnce();
});
