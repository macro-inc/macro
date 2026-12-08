import { match } from 'ts-pattern';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  TEST_AUTHORITY_GENERATION,
  testAuthority,
  withoutAuthorityEnvelope,
} from '../authority-fixture';
import {
  type CacheRequest,
  type ChannelChange,
  type ChannelCommitArgs,
  type EntityFilterCacheArgs,
  INITIAL_CACHE_REVISION,
  parseCacheRevision,
} from '../protocol';

const loadCacheWasmMock = vi.hoisted(() => vi.fn());

vi.mock('./wasm-module', () => ({
  loadCacheWasm: async () => {
    const module = await loadCacheWasmMock();
    const wrap = (engine: object) => ({
      currentAuthority: async (identity: string) => testAuthority(identity),
      onChannelsChanged: async () => undefined,
      ...engine,
    });
    const result = { ...module };
    for (const name of [
      'openCache',
      'openCacheWithOutcome',
      'openCacheForRecovery',
      'openCacheForRecoveryWithOutcome',
    ]) {
      if (module[name])
        result[name] = async (...args: unknown[]) => {
          const opened = await module[name](...args);
          return opened && 'engine' in opened
            ? { ...opened, engine: wrap(opened.engine) }
            : wrap(opened);
        };
    }
    return result;
  },
}));

import { cacheDatabaseIdentity } from './coordinator-protocol';
import { CacheWorkerCore } from './worker-core';

describe('CacheWorkerCore', () => {
  it('pushes the channels a transaction changed to every port', async () => {
    let report: ((changes: ChannelChange[]) => void) | undefined;
    loadCacheWasmMock.mockResolvedValue({
      openCache: async () => ({
        onChannelsChanged: async (callback: typeof report) => {
          report = callback;
        },
      }),
    });
    const ports = [{ postMessage: vi.fn() }, { postMessage: vi.fn() }];
    const core = new CacheWorkerCore();
    for (const port of ports) core.addPort(port);
    await core.handleRequest(ports[0], {
      id: 1,
      kind: 'init',
      scope: 'profile',
    });
    const changes: ChannelChange[] = [{ channelId: 'c1', kind: 'changed' }];
    report?.(changes);
    for (const port of ports)
      expect(port.postMessage).toHaveBeenLastCalledWith(
        expect.objectContaining({ kind: 'channels-changed', changes })
      );
  });

  it('uses the owner stamp for warm reads and refreshes it after a clear', async () => {
    let generation = TEST_AUTHORITY_GENERATION;
    const currentAuthority = vi.fn(async (identity: string) => ({
      ...testAuthority(identity),
      generation,
    }));
    loadCacheWasmMock.mockResolvedValue({
      openCache: async () => ({
        currentAuthority,
        readQuery: async () => ({ kind: 'miss' }),
        clear: async () => {
          generation = crypto.randomUUID();
          return '1';
        },
      }),
    });
    const port = { postMessage: vi.fn() };
    const core = new CacheWorkerCore();
    core.addPort(port);
    await core.handleRequest(port, { id: 1, kind: 'init', scope: 'profile' });
    for (let id = 2; id < 5; id++)
      await core.handleRequest(port, {
        id,
        kind: 'read',
        query: '{ user { id } }',
      });
    expect(currentAuthority).toHaveBeenCalledTimes(1);
    await core.handleRequest(port, { id: 5, kind: 'clear' });
    await core.handleRequest(port, {
      id: 6,
      kind: 'read',
      query: '{ user { id } }',
    });
    expect(port.postMessage).toHaveBeenLastCalledWith(
      expect.objectContaining({
        id: 6,
        ok: true,
        authorityGeneration: generation,
      })
    );
    expect(currentAuthority).toHaveBeenCalledTimes(3);
  });

  it('rejects an omitted snapshot generation in protocol 18', async () => {
    const writeQuery = vi.fn();
    loadCacheWasmMock.mockResolvedValue({
      openCache: async () => ({ writeQuery }),
    });
    const port = { postMessage: vi.fn() };
    const core = new CacheWorkerCore();
    core.addPort(port);
    await core.handleRequest(port, { id: 1, kind: 'init', scope: 'profile' });
    await core.handleRequest(port, {
      id: 2,
      kind: 'write',
      query: '{ user { id } }',
      data: { user: { id: 'viewer' } },
    });
    expect(writeQuery).not.toHaveBeenCalled();
    expect(port.postMessage).toHaveBeenLastCalledWith(
      expect.objectContaining({
        id: 2,
        ok: false,
        error: 'cache response belongs to an older session generation',
      })
    );
  });

  it('rejects an unstamped request of a kind it does not know as a stale write', async () => {
    loadCacheWasmMock.mockResolvedValue({ openCache: async () => ({}) });
    const port = { postMessage: vi.fn() };
    const core = new CacheWorkerCore();
    core.addPort(port);
    await core.handleRequest(port, { id: 1, kind: 'init', scope: 'profile' });
    await core.handleRequest(port, {
      id: 2,
      kind: 'a-later-write',
    } as unknown as CacheRequest);
    expect(port.postMessage).toHaveBeenLastCalledWith(
      expect.objectContaining({
        id: 2,
        ok: false,
        error: 'cache response belongs to an older session generation',
      })
    );
  });

  it('broadcasts implicit retirement recovery to every tab before an ordinary read completes', async () => {
    const next = '00000000-0000-4000-8000-000000000099';
    let generation = TEST_AUTHORITY_GENERATION;
    let unfinished = false;
    const writeQuery = vi.fn();
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        currentAuthority: async (identity: string) => {
          if (unfinished) {
            generation = next;
            unfinished = false;
          }
          return { ...testAuthority(identity), generation };
        },
        transitionAuthority: async () => {
          unfinished = true;
          throw new Error('cleanup interrupted after its durable marker');
        },
        readQuery: vi.fn().mockResolvedValue({ kind: 'miss' }),
        writeQuery,
      }),
    });
    const first = { postMessage: vi.fn() };
    const second = { postMessage: vi.fn() };
    const core = new CacheWorkerCore();
    core.addPort(first);
    core.addPort(second);
    await core.handleRequest(first, {
      id: 1,
      kind: 'init',
      scope: 'shared-profile',
    });
    await core.handleRequest(first, {
      id: 2,
      kind: 'transition-authority',
      identity: 'shared-profile',
      expected: generation,
      policy: 'team:denied',
    });
    first.postMessage.mockClear();
    second.postMessage.mockClear();
    await core.handleRequest(second, {
      id: 3,
      kind: 'read',
      query: '{ user { id } }',
    });
    for (const port of [first, second])
      expect(port.postMessage.mock.calls[0]?.[0]).toMatchObject({
        kind: 'authority-changed',
        authority: { generation: next },
      });
    await core.handleRequest(first, {
      id: 4,
      kind: 'write',
      query: '{ user { id } }',
      data: { user: { id: 'viewer' } },
      generation: TEST_AUTHORITY_GENERATION,
    });
    expect(writeQuery).not.toHaveBeenCalled();
    expect(first.postMessage).toHaveBeenCalledWith(
      expect.objectContaining({ id: 4, ok: false })
    );
  });

  it('publishes first account binding from a person-context update to other tabs', async () => {
    const next = '00000000-0000-4000-8000-000000000099';
    let generation = TEST_AUTHORITY_GENERATION;
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        currentAuthority: async (identity: string) => ({
          ...testAuthority(identity),
          generation,
        }),
        peopleContext: vi.fn(),
        peopleSearch: vi.fn(),
        peopleUpdate: async () => {
          generation = next;
          return { revision: '1', revisionAdvanced: true };
        },
      }),
    });
    const first = { postMessage: vi.fn() };
    const second = { postMessage: vi.fn() };
    const core = new CacheWorkerCore();
    core.addPort(first);
    core.addPort(second);
    await core.handleRequest(first, {
      id: 1,
      kind: 'init',
      scope: 'shared-profile',
    });
    await core.handleRequest(first, {
      id: 2,
      kind: 'people-update',
      generation,
      update: {
        scope: {
          identity: 'viewer',
          storageGeneration: TEST_AUTHORITY_GENERATION,
        },
        epoch: TEST_AUTHORITY_GENERATION,
        action: { kind: 'begin', previousEpoch: null },
      },
    });
    expect(second.postMessage).toHaveBeenCalledWith(
      expect.objectContaining({
        kind: 'authority-changed',
        authority: expect.objectContaining({ generation: next }),
      })
    );
  });

  it('rejects a delayed write from another tab after the shared owner retires its generation', async () => {
    const started = Promise.withResolvers<void>();
    const cleanup = Promise.withResolvers<void>();
    const next = '00000000-0000-4000-8000-000000000099';
    let generation = TEST_AUTHORITY_GENERATION;
    const written = {
      revision: INITIAL_CACHE_REVISION,
      changed: [],
      affectedOps: [],
      reset: false,
    };
    const writeQuery = vi.fn().mockResolvedValue(written);
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        currentAuthority: async (identity: string) => ({
          ...testAuthority(identity),
          generation,
        }),
        transitionAuthority: async (identity: string) => {
          generation = next;
          started.resolve();
          await cleanup.promise;
          return {
            ...written,
            changed: true,
            authority: { ...testAuthority(identity), generation },
          };
        },
        writeQuery,
      }),
    });
    const first = { postMessage: vi.fn() };
    const second = { postMessage: vi.fn() };
    const core = new CacheWorkerCore();
    await core.handleRequest(first, {
      id: 1,
      kind: 'init',
      scope: 'shared-profile',
    });
    const transition = core.handleRequest(second, {
      id: 2,
      kind: 'transition-authority',
      identity: 'shared-profile',
      expected: generation,
      policy: '00000000-0000-4000-8000-000000000001:denied',
    });
    await started.promise;
    const write = {
      id: 3,
      kind: 'write' as const,
      query: '{ user { id } }',
      data: { user: { id: 'viewer' } },
    };
    const delayed = core.handleRequest(first, {
      ...write,
      generation: TEST_AUTHORITY_GENERATION,
    });
    cleanup.resolve();
    await Promise.all([transition, delayed]);
    expect(writeQuery).not.toHaveBeenCalled();
    expect(first.postMessage).toHaveBeenCalledWith(
      expect.objectContaining({
        id: 3,
        ok: false,
        error: 'cache response belongs to an older session generation',
      })
    );
    await core.handleRequest(first, { ...write, id: 4, generation: next });
    expect(writeQuery).toHaveBeenCalledOnce();
  });

  it('uses GraphQL JSON variable semantics for every WASM query and mutation path', async () => {
    const written = {
      revision: INITIAL_CACHE_REVISION,
      changed: [],
      affectedOps: [],
      reset: false,
      revalidations: [],
    };
    const engine = {
      readQuery: vi.fn().mockResolvedValue({ kind: 'miss' }),
      watchQuery: vi.fn().mockResolvedValue({ kind: 'miss', ...written }),
      writeQuery: vi.fn().mockResolvedValue(written),
      hydrateQuery: vi.fn().mockResolvedValue({ ...written, data: null }),
      enqueueOptimisticMutation: vi.fn().mockResolvedValue({
        ...written,
        transactionId: '1',
        upsertKind: { kind: 'inserted' },
        initialClaim: { kind: 'not-runnable' },
      }),
      commitOptimisticWrite: vi.fn().mockResolvedValue({
        ...written,
        kind: 'committed',
      }),
      inspectQuery: vi.fn().mockResolvedValue([]),
    };
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue(engine),
    });
    const messages: unknown[] = [];
    const port = {
      postMessage: (message: unknown) =>
        messages.push(withoutAuthorityEnvelope(message)),
    };
    const core = new CacheWorkerCore();
    await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });

    const variables = {
      useDefault: undefined,
      input: {
        groupBy: { field: 'PROPERTY', entityType: undefined },
        cleared: null,
        values: [undefined, null, { omitted: undefined, value: 'kept' }],
      },
    };
    const expected = {
      input: {
        groupBy: { field: 'PROPERTY' },
        cleared: null,
        values: [null, null, { value: 'kept' }],
      },
    };
    const query = 'query Test($input: GroupedSoupInput!) { user { id } }';
    const payload = { query, variables, data: { user: { id: 'user' } } };
    const requests: CacheRequest[] = [
      { id: 2, kind: 'read', query, variables },
      { id: 3, kind: 'read', query, variables, opId: 'watch', watch: {} },
      {
        generation: TEST_AUTHORITY_GENERATION,
        id: 4,
        kind: 'write',
        ...payload,
      },
      {
        generation: TEST_AUTHORITY_GENERATION,
        id: 5,
        kind: 'hydrate',
        ...payload,
      },
      {
        generation: TEST_AUTHORITY_GENERATION,
        id: 6,
        kind: 'enqueue-optimistic-mutation',
        ...payload,
        uuid: 'mutation',
        createdAtMs: 0,
        owner: 'runner',
        nowMs: 0,
        leaseExpiresAtMs: 1000,
      },
      {
        generation: TEST_AUTHORITY_GENERATION,
        id: 7,
        kind: 'commit-optimistic-write',
        ...payload,
        transactionId: '1',
        leaseOwner: 'runner',
        leaseGeneration: '1',
      },
      {
        id: 8,
        kind: 'inspect-query',
        query,
        path: [{ field: 'user' }],
        variableFilters: [variables],
      },
    ];
    for (const request of requests) await core.handleRequest(port, request);

    for (const [method, variableIndex] of [
      ['readQuery', 3],
      ['watchQuery', 3],
      ['writeQuery', 3],
      ['hydrateQuery', 2],
      ['enqueueOptimisticMutation', 4],
      ['commitOptimisticWrite', 5],
    ] as const) {
      expect(engine[method]).toHaveBeenCalledOnce();
      expect(engine[method].mock.calls[0][variableIndex]).toStrictEqual(
        expected
      );
    }
    expect(engine.inspectQuery.mock.calls[0][3]).toStrictEqual([expected]);
    expect(messages).not.toContainEqual(expect.objectContaining({ ok: false }));
    // Normalization must not modify the query caller's objects.
    expect(Object.hasOwn(variables, 'useDefault')).toBe(true);
    expect(Object.hasOwn(variables.input.groupBy, 'entityType')).toBe(true);
  });

  it.each([
    { errorCode: undefined, superseded: false },
    { errorCode: 'DRAFT_ALREADY_SENT', superseded: false },
    { errorCode: 'INTERNAL', superseded: false },
    { errorCode: 'DRAFT_ALREADY_SENT', superseded: true },
  ])(
    'preserves rollback codes only for permanent settlement: %j',
    async ({ errorCode, superseded }) => {
      const rollbackOptimisticWrite = vi.fn().mockResolvedValue({
        kind: superseded ? 'discarded-superseded' : 'rolled-back',
        ...(superseded ? { replacementTransactionId: '2' } : {}),
        mutationUuid: 'draft-handle',
        revision: INITIAL_CACHE_REVISION,
        changed: [],
        affectedOps: [],
        reset: false,
        revalidations: [],
      });
      loadCacheWasmMock.mockResolvedValue({
        openCache: vi.fn().mockResolvedValue({ rollbackOptimisticWrite }),
      });
      const messages: unknown[] = [];
      const port = {
        postMessage: (message: unknown) =>
          messages.push(withoutAuthorityEnvelope(message)),
      };
      const core = new CacheWorkerCore();
      core.addPort(port);
      await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });
      await core.handleRequest(port, {
        id: 2,
        kind: 'rollback-optimistic-write',
        transactionId: '1',
        leaseOwner: 'runner',
        leaseGeneration: '1',
        error: 'rejected',
        errorCode,
      });
      expect(rollbackOptimisticWrite).toHaveBeenCalledWith('1', 'runner', '1');
      expect(messages).toContainEqual({
        kind: 'mutation-settled',
        settlement: {
          transactionId: '1',
          mutationUuid: 'draft-handle',
          ...(superseded
            ? { status: 'superseded', replacementTransactionId: '2' }
            : {
                status: 'permanently-failed',
                error: 'rejected',
                ...(errorCode === undefined ? {} : { errorCode }),
              }),
        },
      });
    }
  );

  beforeEach(() => {
    vi.clearAllMocks();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('obtains durable generations from the engine on every request', async () => {
    const before = '00000000-0000-4000-8000-000000000001';
    const after = '00000000-0000-4000-8000-000000000002';
    const currentStorageGeneration = vi
      .fn()
      .mockResolvedValueOnce(before)
      .mockResolvedValueOnce(after);
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({ currentStorageGeneration }),
    });
    const messages: unknown[] = [];
    const port = {
      postMessage: (message: unknown) =>
        messages.push(withoutAuthorityEnvelope(message)),
    };
    const core = new CacheWorkerCore();
    await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });
    await core.handleRequest(port, {
      id: 2,
      kind: 'current-storage-generation',
    });
    await core.handleRequest(port, {
      id: 3,
      kind: 'current-storage-generation',
    });
    expect(messages).toContainEqual({ id: 2, ok: true, result: before });
    expect(messages).toContainEqual({ id: 3, ok: true, result: after });
    expect(currentStorageGeneration).toHaveBeenCalledTimes(2);
  });

  it('dispatches explicit-key projection to the wasm engine', async () => {
    const records = [
      {
        recordKey: 'GraphqlSoupDocument:item-1',
        record: { id: 'item-1' },
      },
    ];
    const selectionResult = {
      revision: INITIAL_CACHE_REVISION,
      records,
    };
    const readRecordsByKeys = vi.fn().mockResolvedValue(selectionResult);
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({ readRecordsByKeys }),
    });
    const messages: unknown[] = [];
    const port = {
      postMessage: (message: unknown) =>
        messages.push(withoutAuthorityEnvelope(message)),
    };
    const core = new CacheWorkerCore();

    await core.handleRequest(port, {
      id: 1,
      kind: 'init',
      scope: 'scope-1',
    });
    await core.handleRequest(port, {
      id: 2,
      kind: 'read-records-by-keys',
      document: 'fragment Item on GraphqlSoupDocument { id }',
      fragmentName: 'Item',
      keys: ['GraphqlSoupDocument:item-1'],
    });

    expect(readRecordsByKeys).toHaveBeenCalledWith(
      'fragment Item on GraphqlSoupDocument { id }',
      'Item',
      ['GraphqlSoupDocument:item-1']
    );
    expect(messages.at(-1)).toEqual({
      id: 2,
      ok: true,
      result: selectionResult,
    });
  });

  it('dispatches bounded search to the wasm compact projection', async () => {
    const page = {
      documents: [
        {
          profile: 'quick-access-v1' as const,
          recordKey: 'GraphqlSoupDocument:d1',
          bucket: 'document',
          searchText: 'quarterly plan',
          timestampMs: 123,
          sourceHash: 'abc',
        },
      ],
      nextCursor: null,
    };
    const search = vi.fn().mockResolvedValue(page);
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({ search }),
    });
    const messages: unknown[] = [];
    const port = {
      postMessage: (message: unknown) =>
        messages.push(withoutAuthorityEnvelope(message)),
    };
    const core = new CacheWorkerCore();

    await core.handleRequest(port, {
      id: 1,
      kind: 'init',
      scope: 'scope-1',
    });
    const request = {
      profile: 'quick-access-v1' as const,
      buckets: ['document'],
      query: 'plan',
      limit: 20,
      nowMs: 456,
    };
    await core.handleRequest(port, { id: 2, kind: 'search', request });

    expect(search).toHaveBeenCalledWith(request);
    expect(messages.at(-1)).toEqual({ id: 2, ok: true, result: page });
  });

  it.each([
    {
      outcome: {
        kind: 'committed',
        identityErrors: ['missing identity response object'],
      },
      settlement: { status: 'committed' },
    },
    {
      outcome: {
        kind: 'committed-superseded',
        replacementTransactionId: '2',
        identityErrors: ['missing identity response object'],
      },
      settlement: { status: 'superseded', replacementTransactionId: '2' },
    },
    {
      outcome: { kind: 'failed', error: 'missing identity response id' },
      settlement: {
        status: 'permanently-failed',
        error: 'missing identity response id',
        errorCode: 'LOCAL_COMMIT_FAILED',
      },
    },
    {
      outcome: {
        kind: 'failed',
        error: 'missing identity response id',
        replacementTransactionId: '2',
      },
      settlement: { status: 'superseded', replacementTransactionId: '2' },
    },
  ])(
    'publishes commit settlement $settlement',
    async ({ outcome, settlement }) => {
      const commitOptimisticWrite = vi.fn().mockResolvedValue({
        ...outcome,
        revision: INITIAL_CACHE_REVISION,
        changed: [],
        affectedOps: [],
        reset: false,
        revalidations: [],
      });
      loadCacheWasmMock.mockResolvedValue({
        openCache: vi.fn().mockResolvedValue({ commitOptimisticWrite }),
      });
      const messages: unknown[] = [];
      const port = {
        postMessage: (message: unknown) =>
          messages.push(withoutAuthorityEnvelope(message)),
      };
      const core = new CacheWorkerCore();
      core.addPort(port);
      await core.handleRequest(port, {
        id: 1,
        kind: 'init',
        scope: 'scope-1',
      });
      messages.length = 0;

      await core.handleRequest(port, {
        generation: TEST_AUTHORITY_GENERATION,
        id: 2,
        kind: 'commit-optimistic-write',
        transactionId: '1',
        leaseOwner: 'runner',
        leaseGeneration: '1',
        query: 'mutation Update { update }',
        data: { update: true },
      });

      expect(messages).toContainEqual({
        kind: 'mutation-settled',
        settlement: {
          transactionId: '1',
          ...settlement,
        },
      });
    }
  );

  it('finishes the initial claim before pushes or queued reads run', async () => {
    const order: string[] = [];
    let resolveEnqueue!: (result: {
      transactionId: string;
      revision: typeof INITIAL_CACHE_REVISION;
      changed: string[];
      affectedOps: string[];
      reset: false;
      upsertKind: {
        kind: 'replaced-pending';
        removedTransactionId: string;
      };
      initialClaim: { kind: 'not-runnable' };
    }) => void;
    const enqueueOptimisticMutation = vi.fn(() => {
      order.push('enqueue:start');
      return new Promise<{
        transactionId: string;
        revision: typeof INITIAL_CACHE_REVISION;
        changed: string[];
        affectedOps: string[];
        reset: false;
        upsertKind: {
          kind: 'replaced-pending';
          removedTransactionId: string;
        };
        initialClaim: { kind: 'not-runnable' };
      }>((resolve) => {
        resolveEnqueue = (result) => {
          order.push('enqueue:resolved');
          resolve(result);
        };
      });
    });
    const readQuery = vi.fn(async () => {
      order.push('read');
      return { kind: 'miss' as const };
    });
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        enqueueOptimisticMutation,
        readQuery,
      }),
    });
    const messages: unknown[] = [];
    const port = {
      postMessage: (message: unknown) =>
        messages.push(withoutAuthorityEnvelope(message)),
    };
    const core = new CacheWorkerCore();
    core.addPort(port);
    await core.handleRequest(port, {
      id: 1,
      kind: 'init',
      scope: 'scope-1',
    });
    messages.length = 0;

    const enqueue = core.handleRequest(port, {
      generation: TEST_AUTHORITY_GENERATION,
      id: 2,
      kind: 'enqueue-optimistic-mutation',
      uuid: '00000000-0000-4000-8000-000000000007',
      query: 'mutation Update { update }',
      data: { update: true },
      createdAtMs: 10,
      owner: 'runner',
      nowMs: 10,
      leaseExpiresAtMs: 1_010,
    });
    await vi.waitFor(() =>
      expect(enqueueOptimisticMutation).toHaveBeenCalled()
    );
    const read = core.handleRequest(port, {
      id: 3,
      kind: 'read',
      opId: 'client:query',
      query: 'query Read { value }',
      priority: 'user-visible',
    });

    expect(readQuery).not.toHaveBeenCalled();
    expect(messages).not.toContainEqual(
      expect.objectContaining({
        kind: 'ops-affected',
      })
    );
    resolveEnqueue({
      transactionId: '1',
      revision: INITIAL_CACHE_REVISION,
      changed: ['Thing:1'],
      affectedOps: ['client:query'],
      reset: false,
      upsertKind: {
        kind: 'replaced-pending',
        removedTransactionId: '0',
      },
      initialClaim: { kind: 'not-runnable' },
    });
    await Promise.all([enqueue, read]);

    expect(order).toEqual(['enqueue:start', 'enqueue:resolved', 'read']);
    expect(messages).toContainEqual({
      kind: 'ops-affected',
      opIds: ['client:query'],
      keys: ['Thing:1'],
    });
    expect(messages).toContainEqual({
      kind: 'mutation-settled',
      settlement: {
        transactionId: '0',
        status: 'superseded',
        mutationUuid: '00000000-0000-4000-8000-000000000007',
        replacementTransactionId: '1',
      },
    });
  });

  it.each([undefined, false, true])(
    'forwards server-failure accounting to wasm: %s',
    async (serverFailure) => {
      const deferOptimisticWrite = vi.fn(async () => ({ kind: 'deferred' }));
      loadCacheWasmMock.mockResolvedValue({
        openCache: vi.fn().mockResolvedValue({ deferOptimisticWrite }),
      });
      const port = { postMessage: vi.fn() };
      const core = new CacheWorkerCore();
      await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });
      await core.handleRequest(port, {
        id: 2,
        kind: 'defer-optimistic-write',
        transactionId: '1',
        leaseOwner: 'runner',
        leaseGeneration: '2',
        nextAttemptAtMs: 100,
        error: 'failed',
        serverFailure,
      });
      expect(deferOptimisticWrite).toHaveBeenCalledExactlyOnceWith(
        '1',
        'runner',
        '2',
        100,
        'failed',
        serverFailure ?? false
      );
    }
  );

  it('runs standalone claims ahead of queued observational reads', async () => {
    const order: string[] = [];
    let releaseBlocker!: () => void;
    let markBlockerStarted!: () => void;
    const blocker = new Promise<void>((resolve) => {
      releaseBlocker = resolve;
    });
    const blockerStarted = new Promise<void>((resolve) => {
      markBlockerStarted = resolve;
    });
    const readQuery = vi.fn(async (opId: string | undefined) => {
      order.push(`read:${opId}`);
      if (opId === 'client:blocker') {
        markBlockerStarted();
        await blocker;
      }
      return { kind: 'miss' as const };
    });
    const claimNextMutation = vi.fn(async () => {
      order.push('claim');
      return undefined;
    });
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        readQuery,
        claimNextMutation,
      }),
    });
    const port = { postMessage: vi.fn() };
    const core = new CacheWorkerCore();
    await core.handleRequest(port, {
      id: 1,
      kind: 'init',
      scope: 'scope-1',
    });

    const running = core.handleRequest(port, {
      id: 2,
      kind: 'read',
      opId: 'client:blocker',
      query: 'query Blocker { blocker }',
    });
    await blockerStarted;
    const read = core.handleRequest(port, {
      id: 3,
      kind: 'read',
      opId: 'client:visible',
      query: 'query Visible { visible }',
      priority: 'user-visible',
    });
    const claim = core.handleRequest(port, {
      id: 4,
      kind: 'claim-next-mutation',
      owner: 'runner',
      nowMs: 10,
      leaseExpiresAtMs: 1_010,
    });

    releaseBlocker();
    await Promise.all([running, read, claim]);
    expect(order).toEqual([
      'read:client:blocker',
      'claim',
      'read:client:visible',
    ]);
  });

  it('runs foreground cache reads ahead of queued background hydration', async () => {
    const order: string[] = [];
    let releaseBlocker!: () => void;
    let markBlockerStarted!: () => void;
    const blocker = new Promise<void>((resolve) => {
      releaseBlocker = resolve;
    });
    const blockerStarted = new Promise<void>((resolve) => {
      markBlockerStarted = resolve;
    });
    const readQuery = vi.fn(async (opId: string | undefined) => {
      order.push(`read:${opId}`);
      if (opId === 'client:blocker') {
        markBlockerStarted();
        await blocker;
      }
      return { kind: 'miss' as const };
    });
    const entityFilter = vi.fn(async () => {
      order.push('entity-filter');
      return { kind: 'incomplete' as const };
    });
    const hydrateQuery = vi.fn(async () => {
      order.push('hydrate');
      return { kind: 'none' as const };
    });
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        readQuery,
        entityFilter,
        hydrateQuery,
      }),
    });
    const port = { postMessage: vi.fn() };
    const core = new CacheWorkerCore();
    await core.handleRequest(port, {
      id: 1,
      kind: 'init',
      scope: 'scope-1',
    });

    const running = core.handleRequest(port, {
      id: 2,
      kind: 'read',
      opId: 'client:blocker',
      query: 'query Blocker { blocker }',
    });
    await blockerStarted;
    const hydration = core.handleRequest(port, {
      generation: TEST_AUTHORITY_GENERATION,
      id: 3,
      kind: 'hydrate',
      query: 'query Backfill { backfill }',
      data: { backfill: true },
    });
    const filter = core.handleRequest(port, {
      id: 4,
      kind: 'entity-filter',
      request: {
        filters: {},
        sortMethod: 'UPDATED_AT',
        sortDirection: 'DESC',
        limit: 20,
      },
    });
    const visibleRead = core.handleRequest(port, {
      id: 5,
      kind: 'read',
      opId: 'client:visible',
      query: 'query Visible { visible }',
      priority: 'user-visible',
    });

    releaseBlocker();
    await Promise.all([running, hydration, filter, visibleRead]);

    expect(order).toEqual([
      'read:client:blocker',
      'read:client:visible',
      'entity-filter',
      'hydrate',
    ]);
  });

  it('keeps a calendar commit behind the hydration it covers and fans out its deletions', async () => {
    const order: string[] = [];
    let releaseBlocker!: () => void;
    let markBlockerStarted!: () => void;
    const blocker = new Promise<void>((resolve) => {
      releaseBlocker = resolve;
    });
    const blockerStarted = new Promise<void>((resolve) => {
      markBlockerStarted = resolve;
    });
    const range = {
      kind: 'range' as const,
      revision: '1',
      occurrenceKeys: [],
      gaps: [],
      freshness: 'fresh' as const,
      uncertainEventKeys: [],
      optimistic: false,
      watermark: null,
    };
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        readQuery: vi.fn(async () => {
          order.push('read');
          markBlockerStarted();
          await blocker;
          return { kind: 'miss' as const };
        }),
        hydrateQuery: vi.fn(async () => {
          order.push('hydrate');
          return {
            revision: '1',
            revisionAdvanced: true,
            changed: [],
            affectedOps: [],
            reset: false,
            data: null,
          };
        }),
        calendarRange: vi.fn(async () => {
          order.push('calendar-range');
          return range;
        }),
        calendarCommit: vi.fn(async () => {
          order.push('calendar-commit');
          return {
            revision: '2',
            revisionAdvanced: true,
            changed: ['GraphqlCalendarOccurrence:e1:k'],
            affectedOps: ['client:7'],
            reset: false,
            searchChangedBuckets: [],
          };
        }),
      }),
    });
    const messages: unknown[] = [];
    const port = {
      postMessage: vi.fn((message) =>
        messages.push(withoutAuthorityEnvelope(message))
      ),
    };
    const core = new CacheWorkerCore();
    core.addPort(port);
    await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });

    const running = core.handleRequest(port, {
      id: 2,
      kind: 'read',
      query: 'query Blocker { blocker }',
    });
    await blockerStarted;
    const hydration = core.handleRequest(port, {
      generation: TEST_AUTHORITY_GENERATION,
      id: 3,
      kind: 'hydrate',
      query: 'query CalendarOccurrences { occurrences }',
      data: { occurrences: [] },
    });
    const commit = core.handleRequest(port, {
      generation: TEST_AUTHORITY_GENERATION,
      id: 4,
      kind: 'calendar-commit',
      commit: {
        coverage: [{ kind: 'timed', start: 0, end: 10 }],
        deletedEventKeys: ['GraphqlCalendarEvent:e1'],
      },
    });
    const read = core.handleRequest(port, {
      id: 5,
      kind: 'calendar-range',
      request: { startMs: 0, endMs: 10, startDay: 0, endDay: 1 },
    });
    releaseBlocker();
    await Promise.all([running, hydration, commit, read]);

    expect(order).toEqual([
      'read',
      'calendar-range',
      'hydrate',
      'calendar-commit',
    ]);
    expect(messages).toContainEqual({ id: 5, ok: true, result: range });
    expect(messages).toContainEqual({
      kind: 'ops-affected',
      opIds: ['client:7'],
      keys: ['GraphqlCalendarOccurrence:e1:k'],
    });
    expect(messages).toContainEqual({
      kind: 'cache-changed',
      revision: '2',
      searchChangedBuckets: [],
    });
    expect(messages).toContainEqual({
      id: 4,
      ok: true,
      result: {
        kind: 'committed',
        revision: '2',
        changed: ['GraphqlCalendarOccurrence:e1:k'],
      },
    });
  });

  it('keeps a channel commit behind the hydration it covers and reports the sequence', async () => {
    const order: string[] = [];
    let releaseBlocker!: () => void;
    let markBlockerStarted!: () => void;
    const blocker = new Promise<void>((resolve) => {
      releaseBlocker = resolve;
    });
    const blockerStarted = new Promise<void>((resolve) => {
      markBlockerStarted = resolve;
    });
    const page = {
      kind: 'page' as const,
      revision: '1',
      covered: false,
      keys: [],
      olderCursor: null,
      newerCursor: null,
      seq: null,
      optimistic: false,
    };
    const write = {
      revisionAdvanced: true,
      affectedOps: [],
      reset: false,
      searchChangedBuckets: [],
    };
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        readQuery: vi.fn(async () => {
          order.push('read');
          markBlockerStarted();
          await blocker;
          return { kind: 'miss' as const };
        }),
        hydrateQuery: vi.fn(async () => {
          order.push('hydrate');
          return { ...write, revision: '1', changed: [], data: null };
        }),
        channelTimeline: vi.fn(async () => {
          order.push('channel-timeline');
          return page;
        }),
        channelTimelineCommit: vi.fn(async () => {
          order.push('channel-timeline-commit');
          return {
            ...write,
            revision: '2',
            changed: ['GraphqlChannelMessage:m1'],
            channel: { channelId: 'c1', seq: '9', outcome: 'applied' as const },
          };
        }),
        channelTimelineEvict: vi.fn(async () => {
          order.push('channel-timeline-evict');
          return {
            ...write,
            revision: '3',
            changed: ['GraphqlChannelMessage:m2'],
            channelIds: ['c2'],
            hasMore: true,
          };
        }),
        channelTimelineStats: vi.fn(async () => ({ channels: 1, entries: 4 })),
      }),
    });
    const messages: unknown[] = [];
    const port = {
      postMessage: vi.fn((message) =>
        messages.push(withoutAuthorityEnvelope(message))
      ),
    };
    const core = new CacheWorkerCore();
    core.addPort(port);
    await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });

    const running = core.handleRequest(port, {
      id: 2,
      kind: 'read',
      query: 'query Blocker { blocker }',
    });
    await blockerStarted;
    const eviction = core.handleRequest(port, {
      id: 3,
      kind: 'channel-timeline-evict',
      eviction: { touchedBeforeMs: 5, maxChannels: 10 },
    });
    const hydration = core.handleRequest(port, {
      generation: TEST_AUTHORITY_GENERATION,
      id: 4,
      kind: 'hydrate',
      query: 'query ChannelTimeline { entries }',
      data: { entries: [] },
    });
    const commit = core.handleRequest(port, {
      generation: TEST_AUTHORITY_GENERATION,
      id: 5,
      kind: 'channel-timeline-commit',
      commit: {
        channelId: 'c1',
        coverage: [{ start: 'k1', end: '\u{10FFFF}' }],
        seq: '9',
        watermark: { kind: 'lower' },
      },
    });
    const read = core.handleRequest(port, {
      id: 6,
      kind: 'channel-timeline',
      request: { channelId: 'c1', limit: 50 },
    });
    releaseBlocker();
    await Promise.all([running, eviction, hydration, commit, read]);
    await core.handleRequest(port, { id: 7, kind: 'channel-timeline-stats' });

    expect(order).toEqual([
      'read',
      'channel-timeline',
      'channel-timeline-evict',
      'hydrate',
      'channel-timeline-commit',
    ]);
    expect(messages).toContainEqual({ id: 6, ok: true, result: page });
    expect(messages).toContainEqual({
      id: 5,
      ok: true,
      result: {
        kind: 'committed',
        revision: '2',
        changed: ['GraphqlChannelMessage:m1'],
        channel: { channelId: 'c1', seq: '9', outcome: 'applied' },
      },
    });
    expect(messages).toContainEqual({
      id: 3,
      ok: true,
      result: {
        kind: 'evicted',
        revision: '3',
        changed: ['GraphqlChannelMessage:m2'],
        channelIds: ['c2'],
        hasMore: true,
      },
    });
    expect(messages).toContainEqual({
      kind: 'cache-changed',
      revision: '2',
      searchChangedBuckets: [],
    });
    expect(messages).toContainEqual({
      id: 7,
      ok: true,
      result: { kind: 'stats', channels: 1, entries: 4 },
    });
  });

  it('does not let stale hydration overwrite a newer queued write', async () => {
    let releaseBlocker!: () => void;
    let markBlockerStarted!: () => void;
    const blocker = new Promise<void>((resolve) => {
      releaseBlocker = resolve;
    });
    const blockerStarted = new Promise<void>((resolve) => {
      markBlockerStarted = resolve;
    });
    const record = { id: 'doc-1', title: 'initial' };
    const mergeDocument = (data: unknown) => {
      Object.assign(
        record,
        (data as { document: { id: string; title: string } }).document
      );
    };
    const readQuery = vi.fn(async () => {
      markBlockerStarted();
      await blocker;
      return { kind: 'miss' as const };
    });
    const hydrateQuery = vi.fn(async (...args: unknown[]) => {
      mergeDocument(args[3]);
      return { changed: [], affectedOps: [], reset: false, data: null };
    });
    const writeQuery = vi.fn(async (...args: unknown[]) => {
      mergeDocument(args[4]);
      return { changed: [], affectedOps: [], reset: false };
    });
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        readQuery,
        hydrateQuery,
        writeQuery,
      }),
    });
    const port = { postMessage: vi.fn() };
    const core = new CacheWorkerCore();
    await core.handleRequest(port, {
      id: 1,
      kind: 'init',
      scope: 'scope-1',
    });

    const running = core.handleRequest(port, {
      id: 2,
      kind: 'read',
      query: 'query Blocker { blocker }',
    });
    await blockerStarted;
    const hydration = core.handleRequest(port, {
      generation: TEST_AUTHORITY_GENERATION,
      id: 3,
      kind: 'hydrate',
      query: 'query Backfill { document { id title } }',
      data: { document: { id: 'doc-1', title: 'stale' } },
    });
    const write = core.handleRequest(port, {
      generation: TEST_AUTHORITY_GENERATION,
      id: 4,
      kind: 'write',
      query: 'query Current { document { id title } }',
      data: { document: { id: 'doc-1', title: 'newer' } },
    });

    releaseBlocker();
    await Promise.all([running, hydration, write]);

    expect(record).toEqual({ id: 'doc-1', title: 'newer' });
    expect(hydrateQuery).toHaveBeenCalledBefore(writeQuery);
  });

  it.each(['commit', 'delete'] as const)(
    'preserves a %s after older hydration queued behind a busy worker',
    async (action) => {
      const blocker = Promise.withResolvers<void>();
      const started = Promise.withResolvers<void>();
      let title: string | undefined = 'initial';
      const written = {
        revision: INITIAL_CACHE_REVISION,
        changed: [],
        affectedOps: [],
        reset: false,
      };
      loadCacheWasmMock.mockResolvedValue({
        openCache: vi.fn().mockResolvedValue({
          readQuery: async () => {
            started.resolve();
            await blocker.promise;
            return { kind: 'miss' };
          },
          hydrateQuery: async () => {
            title = 'stale';
            return { ...written, kind: 'data', data: null };
          },
          commitOptimisticWrite: async () => {
            title = 'committed';
            return { ...written, kind: 'committed' };
          },
          deleteKeys: async () => {
            title = undefined;
            return written;
          },
        }),
      });
      const port = { postMessage: vi.fn() };
      const core = new CacheWorkerCore();
      await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });
      const running = core.handleRequest(port, {
        id: 2,
        kind: 'read',
        query: 'query Blocker { blocker }',
      });
      await started.promise;
      const hydration = core.handleRequest(port, {
        generation: TEST_AUTHORITY_GENERATION,
        id: 3,
        kind: 'hydrate',
        query: 'query Old { document { title } }',
        data: { document: { title: 'stale' } },
      });
      const write = core.handleRequest(
        port,
        action === 'commit'
          ? {
              generation: TEST_AUTHORITY_GENERATION,
              id: 4,
              kind: 'commit-optimistic-write',
              transactionId: 'txn',
              leaseOwner: 'runner',
              leaseGeneration: '1',
              query: 'mutation Save { document { title } }',
              data: { document: { title: 'committed' } },
            }
          : {
              generation: TEST_AUTHORITY_GENERATION,
              id: 4,
              kind: 'delete-records',
              keys: ['Document:doc-1'],
            }
      );
      blocker.resolve();
      await Promise.all([running, hydration, write]);
      expect(title).toBe(action === 'commit' ? 'committed' : undefined);
      expect(port.postMessage).not.toHaveBeenCalledWith(
        expect.objectContaining({ ok: false })
      );
    }
  );

  it('checks storage generation after earlier hydration before later foreground reads', async () => {
    const order: string[] = [];
    const blocker = Promise.withResolvers<void>();
    const started = Promise.withResolvers<void>();
    const generation = '00000000-0000-4000-8000-000000000001';
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        readQuery: async (opId: string) => {
          order.push(opId);
          if (opId === 'blocker') {
            started.resolve();
            await blocker.promise;
          }
          return { kind: 'miss' };
        },
        hydrateQuery: async () => {
          order.push('hydrate');
          return { changed: [], affectedOps: [], reset: false, data: null };
        },
        currentStorageGeneration: async () => {
          order.push('generation');
          return generation;
        },
      }),
    });
    const port = { postMessage: vi.fn() };
    const core = new CacheWorkerCore();
    await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });
    const running = core.handleRequest(port, {
      id: 2,
      kind: 'read',
      opId: 'blocker',
      query: 'query Blocker { blocker }',
    });
    await started.promise;
    const hydration = core.handleRequest(port, {
      generation: TEST_AUTHORITY_GENERATION,
      id: 3,
      kind: 'hydrate',
      query: 'query Backfill { backfill }',
      data: { backfill: true },
    });
    const proof = core.handleRequest(port, {
      id: 4,
      kind: 'current-storage-generation',
    });
    const visible = core.handleRequest(port, {
      id: 5,
      kind: 'read',
      opId: 'visible',
      query: 'query Visible { visible }',
      priority: 'user-visible',
    });
    blocker.resolve();
    await Promise.all([running, hydration, proof, visible]);
    expect(order).toEqual(['blocker', 'hydrate', 'generation', 'visible']);
  });

  it('runs a typed search ahead of the backlog replayed after a restart, but never past a clear', async () => {
    const order: string[] = [];
    const blocker = Promise.withResolvers<void>();
    const started = Promise.withResolvers<void>();
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        readQuery: async (opId: string) => {
          order.push(`read:${opId}`);
          if (opId === 'blocker') {
            started.resolve();
            await blocker.promise;
          }
          return { kind: 'miss' };
        },
        hydrateQuery: async () => {
          order.push('hydrate');
          return { changed: [], affectedOps: [], reset: false, data: null };
        },
        currentStorageGeneration: async () => {
          order.push('generation');
          return '00000000-0000-4000-8000-000000000001';
        },
        teardownOperation: async () => {
          order.push('teardown');
        },
        search: async (request: { query: string }) => {
          order.push(`search:${request.query}`);
          return { documents: [], nextCursor: null };
        },
        clear: async () => {
          order.push('clear');
          return { changed: [], affectedOps: [], reset: true };
        },
      }),
    });
    const port = { postMessage: vi.fn() };
    const core = new CacheWorkerCore();
    await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });
    const search = (id: number, query: string) =>
      core.handleRequest(port, {
        id,
        kind: 'search',
        request: {
          profile: 'quick-access-v1',
          buckets: ['document'],
          query,
          limit: 20,
          nowMs: 1,
        },
      });
    const running = core.handleRequest(port, {
      id: 2,
      kind: 'read',
      opId: 'blocker',
      query: 'query Blocker { blocker }',
    });
    await started.promise;
    const queued = [
      core.handleRequest(port, {
        generation: TEST_AUTHORITY_GENERATION,
        id: 3,
        kind: 'hydrate',
        query: 'query Backfill { backfill }',
        data: { backfill: true },
      }),
      core.handleRequest(port, { id: 4, kind: 'current-storage-generation' }),
      core.handleRequest(port, {
        id: 5,
        kind: 'read',
        opId: 'visible',
        query: 'query Visible { visible }',
        priority: 'user-visible',
      }),
      core.handleRequest(port, { id: 6, kind: 'teardown', opId: 'visible' }),
      search(7, ''),
      search(8, 'todo'),
      core.handleRequest(port, { id: 9, kind: 'clear' }),
      search(10, 'after clear'),
    ];
    blocker.resolve();
    await Promise.all([running, ...queued]);
    expect(order).toEqual([
      'read:blocker',
      'search:todo',
      'hydrate',
      'generation',
      'read:visible',
      'teardown',
      'search:',
      'clear',
      'search:after clear',
    ]);
  });

  it('runs a typed search past a permission transition that repeats the settled policy, and behind one that changes it', async () => {
    const searchAround = async (policy: string) => {
      const order: string[] = [];
      const blocker = Promise.withResolvers<void>();
      const started = Promise.withResolvers<void>();
      loadCacheWasmMock.mockResolvedValue({
        openCache: vi.fn().mockResolvedValue({
          readQuery: async (opId: string) => {
            order.push(`read:${opId}`);
            started.resolve();
            await blocker.promise;
            return { kind: 'miss' };
          },
          writeQuery: async () => {
            order.push('write');
            return {
              revision: INITIAL_CACHE_REVISION,
              changed: [],
              affectedOps: [],
              reset: false,
            };
          },
          transitionAuthority: async (identity: string) => {
            order.push('transition');
            return {
              authority: testAuthority(identity),
              revision: INITIAL_CACHE_REVISION,
              changed: false,
              affectedOps: [],
            };
          },
          search: async (request: { query: string }) => {
            order.push(`search:${request.query}`);
            return { documents: [], nextCursor: null };
          },
        }),
      });
      const port = { postMessage: vi.fn() };
      const core = new CacheWorkerCore();
      await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });
      const running = core.handleRequest(port, {
        id: 2,
        kind: 'read',
        opId: 'blocker',
        query: 'query Blocker { blocker }',
      });
      await started.promise;
      const queued = [
        core.handleRequest(port, {
          generation: TEST_AUTHORITY_GENERATION,
          id: 3,
          kind: 'write',
          query: 'query List { list }',
          data: { list: true },
        }),
        core.handleRequest(port, {
          id: 4,
          kind: 'transition-authority',
          identity: 'scope-1',
          expected: TEST_AUTHORITY_GENERATION,
          policy,
        }),
        core.handleRequest(port, {
          id: 5,
          kind: 'search',
          request: {
            profile: 'quick-access-v1',
            buckets: ['document'],
            query: 'todo',
            limit: 20,
            nowMs: 1,
          },
        }),
      ];
      blocker.resolve();
      await Promise.all([running, ...queued]);
      return order;
    };

    // `testAuthority` settles the policy `none`.
    expect(await searchAround('none')).toEqual([
      'read:blocker',
      'search:todo',
      'write',
      'transition',
    ]);
    expect(await searchAround('team:denied')).toEqual([
      'read:blocker',
      'write',
      'transition',
      'search:todo',
    ]);
  });

  it('keeps a typed search behind a repeated permission transition once a transition failed', async () => {
    const order: string[] = [];
    const blocker = Promise.withResolvers<void>();
    const started = Promise.withResolvers<void>();
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        readQuery: async (opId: string) => {
          order.push(`read:${opId}`);
          started.resolve();
          await blocker.promise;
          return { kind: 'miss' };
        },
        // A failed retirement may leave its closed marker, which the next
        // request's authority read resumes.
        transitionAuthority: async (
          identity: string,
          _expected: string,
          policy: string
        ) => {
          order.push(`transition:${policy}`);
          if (policy !== 'none') throw new Error('retirement interrupted');
          return {
            authority: testAuthority(identity),
            revision: INITIAL_CACHE_REVISION,
            changed: false,
            affectedOps: [],
          };
        },
        search: async (request: { query: string }) => {
          order.push(`search:${request.query}`);
          return { documents: [], nextCursor: null };
        },
      }),
    });
    const port = { postMessage: vi.fn() };
    const core = new CacheWorkerCore();
    await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });
    const running = core.handleRequest(port, {
      id: 2,
      kind: 'read',
      opId: 'blocker',
      query: 'query Blocker { blocker }',
    });
    await started.promise;
    const transition = (id: number, policy: string) =>
      core.handleRequest(port, {
        id,
        kind: 'transition-authority',
        identity: 'scope-1',
        expected: TEST_AUTHORITY_GENERATION,
        policy,
      });
    const queued = [
      transition(3, 'team:denied'),
      transition(4, 'none'),
      core.handleRequest(port, {
        id: 5,
        kind: 'search',
        request: {
          profile: 'quick-access-v1',
          buckets: ['document'],
          query: 'todo',
          limit: 20,
          nowMs: 1,
        },
      }),
    ];
    blocker.resolve();
    await Promise.all([running, ...queued]);

    expect(order).toEqual([
      'read:blocker',
      'transition:team:denied',
      'transition:none',
      'search:todo',
    ]);
  });

  it('runs a typed search past a fence, but not past a local change queued ahead of it', async () => {
    const order: string[] = [];
    const blocker = Promise.withResolvers<void>();
    const started = Promise.withResolvers<void>();
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        readQuery: async (opId: string) => {
          order.push(`read:${opId}`);
          if (opId === 'blocker') {
            started.resolve();
            await blocker.promise;
          }
          return { kind: 'miss' };
        },
        currentStorageGeneration: async () => {
          order.push('generation');
          return '00000000-0000-4000-8000-000000000001';
        },
        commitOptimisticWrite: async () => {
          order.push('commit-optimistic');
          return {
            revision: INITIAL_CACHE_REVISION,
            changed: [],
            affectedOps: [],
            reset: false,
            kind: 'committed',
          };
        },
        search: async (request: { query: string }) => {
          order.push(`search:${request.query}`);
          return { documents: [], nextCursor: null };
        },
      }),
    });
    const port = { postMessage: vi.fn() };
    const core = new CacheWorkerCore();
    await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });
    const running = core.handleRequest(port, {
      id: 2,
      kind: 'read',
      opId: 'blocker',
      query: 'query Blocker { blocker }',
    });
    await started.promise;
    const queued = [
      core.handleRequest(port, { id: 3, kind: 'current-storage-generation' }),
      core.handleRequest(port, {
        generation: TEST_AUTHORITY_GENERATION,
        id: 4,
        kind: 'commit-optimistic-write',
        transactionId: '1',
        leaseOwner: 'runner',
        leaseGeneration: '1',
        query: 'mutation Update { update }',
        data: { update: true },
      }),
      core.handleRequest(port, {
        id: 5,
        kind: 'search',
        request: {
          profile: 'quick-access-v1',
          buckets: ['document'],
          query: 'todo',
          limit: 20,
          nowMs: 1,
        },
      }),
    ];
    blocker.resolve();
    await Promise.all([running, ...queued]);
    expect(order).toEqual([
      'read:blocker',
      'generation',
      'commit-optimistic',
      'search:todo',
    ]);
  });

  it('runs the rows of a typed search ahead of queued reads and their fences, past network results, but not past a local change', async () => {
    const order: string[] = [];
    const blocker = Promise.withResolvers<void>();
    const started = Promise.withResolvers<void>();
    const written = { changed: [], affectedOps: [], reset: false };
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        readQuery: async (opId: string) => {
          order.push(`read:${opId}`);
          if (opId === 'blocker') {
            started.resolve();
            await blocker.promise;
          }
          return { kind: 'miss' };
        },
        currentStorageGeneration: async () => {
          order.push('generation');
          return '00000000-0000-4000-8000-000000000001';
        },
        teardownOperation: async () => {
          order.push('teardown');
        },
        writeQuery: async () => {
          order.push('write');
          return { ...written, revision: INITIAL_CACHE_REVISION };
        },
        enqueueOptimisticMutation: async () => {
          order.push('local-change');
          return {
            ...written,
            revision: INITIAL_CACHE_REVISION,
            revalidations: [],
            transactionId: '1',
            upsertKind: { kind: 'inserted' },
            initialClaim: { kind: 'not-runnable' },
          };
        },
        readRecordsByKeys: async (
          _document: string,
          _fragment: string,
          keys: string[]
        ) => {
          order.push(`rows:${keys[0]}`);
          return { revision: INITIAL_CACHE_REVISION, records: [] };
        },
      }),
    });
    const port = { postMessage: vi.fn() };
    const core = new CacheWorkerCore();
    await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });
    const rows = (id: number, key: string, typed: boolean) =>
      core.handleRequest(port, {
        id,
        kind: 'read-records-by-keys',
        document: 'fragment Item on GraphqlSoupDocument { id }',
        fragmentName: 'Item',
        keys: [`GraphqlSoupDocument:${key}`],
        ...(typed ? { priority: 'typed-search' as const } : {}),
      });
    const running = core.handleRequest(port, {
      id: 2,
      kind: 'read',
      opId: 'blocker',
      query: 'query Blocker { blocker }',
    });
    await started.promise;
    const queued = [
      core.handleRequest(port, {
        id: 3,
        kind: 'read',
        opId: 'visible',
        query: 'query Visible { visible }',
        priority: 'user-visible',
      }),
      core.handleRequest(port, { id: 4, kind: 'current-storage-generation' }),
      rows(5, 'plain', false),
      rows(6, 'typed', true),
      core.handleRequest(port, { id: 7, kind: 'teardown', opId: 'visible' }),
      core.handleRequest(port, {
        generation: TEST_AUTHORITY_GENERATION,
        id: 8,
        kind: 'write',
        query: 'query Current { document { id } }',
        data: { document: { id: 'doc-1' } },
      }),
      rows(9, 'typed-after-network-write', true),
      core.handleRequest(port, {
        generation: TEST_AUTHORITY_GENERATION,
        id: 10,
        kind: 'enqueue-optimistic-mutation',
        uuid: '00000000-0000-4000-8000-000000000009',
        query: 'mutation Update { update }',
        data: { update: true },
        createdAtMs: 10,
        owner: 'runner',
        nowMs: 10,
        leaseExpiresAtMs: 1_010,
      }),
      core.handleRequest(port, { id: 11, kind: 'current-storage-generation' }),
      core.handleRequest(port, {
        id: 12,
        kind: 'read',
        opId: 'later',
        query: 'query Later { later }',
        priority: 'user-visible',
      }),
      rows(13, 'typed-after-local-change', true),
    ];
    blocker.resolve();
    await Promise.all([running, ...queued]);
    expect(order).toEqual([
      'read:blocker',
      'rows:GraphqlSoupDocument:typed',
      'rows:GraphqlSoupDocument:typed-after-network-write',
      'read:visible',
      'generation',
      // A local change runs ahead of reads, and a network result after them.
      'local-change',
      'rows:GraphqlSoupDocument:plain',
      'teardown',
      'write',
      'generation',
      'read:later',
      'rows:GraphqlSoupDocument:typed-after-local-change',
    ]);
  });

  it("ranks a filter read over a typed search's rows with that search, but not behind a local change", async () => {
    const order: string[] = [];
    const blocker = Promise.withResolvers<void>();
    const started = Promise.withResolvers<void>();
    const written = { changed: [], affectedOps: [], reset: false };
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        readQuery: async (opId: string) => {
          order.push(`read:${opId}`);
          if (opId === 'blocker') {
            started.resolve();
            await blocker.promise;
          }
          return { kind: 'miss' };
        },
        entityFilter: async (request: EntityFilterCacheArgs) => {
          order.push(`filter:${request.limit}`);
          return { kind: 'unsupported' };
        },
        enqueueOptimisticMutation: async () => {
          order.push('local-change');
          return {
            ...written,
            revision: INITIAL_CACHE_REVISION,
            revalidations: [],
            transactionId: '1',
            upsertKind: { kind: 'inserted' },
            initialClaim: { kind: 'not-runnable' },
          };
        },
      }),
    });
    const port = { postMessage: vi.fn() };
    const core = new CacheWorkerCore();
    await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });
    const filter = (id: number, limit: number, typed: boolean) =>
      core.handleRequest(port, {
        id,
        kind: 'entity-filter',
        request: {
          filters: {},
          sortMethod: 'UPDATED_AT',
          sortDirection: 'DESC',
          limit,
        },
        ...(typed ? { priority: 'typed-search' as const } : {}),
      });
    const running = core.handleRequest(port, {
      id: 2,
      kind: 'read',
      opId: 'blocker',
      query: 'query Blocker { blocker }',
    });
    await started.promise;
    const queued = [
      core.handleRequest(port, {
        id: 3,
        kind: 'read',
        opId: 'visible',
        query: 'query Visible { visible }',
        priority: 'user-visible',
      }),
      filter(4, 1, false),
      filter(5, 2, true),
      core.handleRequest(port, {
        generation: TEST_AUTHORITY_GENERATION,
        id: 6,
        kind: 'enqueue-optimistic-mutation',
        uuid: '00000000-0000-4000-8000-000000000009',
        query: 'mutation Update { update }',
        data: { update: true },
        createdAtMs: 10,
        owner: 'runner',
        nowMs: 10,
        leaseExpiresAtMs: 1_010,
      }),
      filter(7, 3, true),
    ];
    blocker.resolve();
    await Promise.all([running, ...queued]);
    expect(order).toEqual([
      'read:blocker',
      // A local change outranks every read, the search's rows included.
      'local-change',
      'filter:2',
      'read:visible',
      'filter:1',
      // Behind that change it orders like any other read.
      'filter:3',
    ]);
  });

  it('runs a typed search ahead of writes queued past a teardown, as when the teardown ended the segment', async () => {
    type Queued =
      | 'teardown'
      | 'write'
      | 'registering write'
      | 'generation'
      | 'search';
    const run = async (queue: Queued[]) => {
      const order: string[] = [];
      const blocker = Promise.withResolvers<void>();
      const started = Promise.withResolvers<void>();
      const written = { changed: [], affectedOps: [], reset: false };
      loadCacheWasmMock.mockResolvedValue({
        openCache: vi.fn().mockResolvedValue({
          readQuery: async (opId: string) => {
            order.push(`read:${opId}`);
            if (opId === 'blocker') {
              started.resolve();
              await blocker.promise;
            }
            return { kind: 'miss' };
          },
          currentStorageGeneration: async () => {
            order.push('generation');
            return '00000000-0000-4000-8000-000000000001';
          },
          teardownOperation: async () => {
            order.push('teardown');
          },
          writeQuery: async () => {
            order.push('write');
            return { ...written, revision: INITIAL_CACHE_REVISION };
          },
          readRecordsByKeys: async (
            _document: string,
            _fragment: string,
            keys: string[]
          ) => {
            order.push(`rows:${keys[0]}`);
            return { revision: INITIAL_CACHE_REVISION, records: [] };
          },
        }),
      });
      const port = { postMessage: vi.fn() };
      const core = new CacheWorkerCore();
      await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });
      const running = core.handleRequest(port, {
        id: 2,
        kind: 'read',
        opId: 'blocker',
        query: 'query Blocker { blocker }',
      });
      await started.promise;
      const write = (id: number) =>
        core.handleRequest(port, {
          generation: TEST_AUTHORITY_GENERATION,
          id,
          kind: 'write',
          query: 'query Current { document { id } }',
          data: { document: { id: `doc-${id}` } },
        });
      const queued = queue.map((kind, i) =>
        match(kind)
          .with('teardown', () =>
            core.handleRequest(port, {
              id: 3 + i,
              kind: 'teardown',
              opId: 'gone',
            })
          )
          .with('write', () => write(3 + i))
          .with('registering write', () =>
            core.handleRequest(port, {
              generation: TEST_AUTHORITY_GENERATION,
              id: 3 + i,
              kind: 'write',
              query: 'query Gone { gone }',
              data: { gone: true },
              registration: { opId: 'gone' },
            })
          )
          .with('generation', () =>
            core.handleRequest(port, {
              id: 3 + i,
              kind: 'current-storage-generation',
            })
          )
          .with('search', () =>
            core.handleRequest(port, {
              id: 3 + i,
              kind: 'read-records-by-keys',
              document: 'fragment Item on GraphqlSoupDocument { id }',
              fragmentName: 'Item',
              keys: ['GraphqlSoupDocument:typed'],
              priority: 'typed-search',
            })
          )
          .exhaustive()
      );
      blocker.resolve();
      await Promise.all([running, ...queued]);
      return order.slice(1);
    };

    expect(
      await run(['teardown', 'write', 'write', 'write', 'generation', 'search'])
    ).toEqual([
      'rows:GraphqlSoupDocument:typed',
      // Network writes run after the teardown, which ranks as a read.
      'teardown',
      'write',
      'write',
      'write',
      'generation',
    ]);
    // Already first among the requests ahead of the teardown.
    expect(await run(['search', 'teardown', 'write'])).toEqual([
      'rows:GraphqlSoupDocument:typed',
      'teardown',
      'write',
    ]);
    // The write waits for the teardown, which the search still beats.
    expect(await run(['teardown', 'registering write', 'search'])).toEqual([
      'rows:GraphqlSoupDocument:typed',
      'teardown',
      'write',
    ]);
  });

  it('collects the requests already sent before starting one, so a typed search is not run in arrival order', async () => {
    const order: string[] = [];
    const resumes: (() => void)[] = [];
    let holdArrivals = false;
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        readQuery: async (opId: string) => {
          order.push(`read:${opId}`);
          return { kind: 'miss' };
        },
        search: async (request: { query: string }) => {
          order.push(`search:${request.query}`);
          return { documents: [], nextCursor: null };
        },
      }),
    });
    const port = { postMessage: vi.fn() };
    const core = new CacheWorkerCore({
      afterArrivedMessages: (resume) => {
        if (holdArrivals) resumes.push(resume);
        else queueMicrotask(resume);
      },
    });
    await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });
    // Let the engine finish releasing `init` before the next message.
    await new Promise<void>((resolve) => setImmediate(resolve));
    holdArrivals = true;

    // The browser delivers one message per task: the replayed read first.
    const replayed = core.handleRequest(port, {
      id: 2,
      kind: 'read',
      opId: 'replayed',
      query: 'query Replayed { replayed }',
      priority: 'user-visible',
    });
    expect(order).toEqual([]);
    // The search is delivered in the task the worker yielded to.
    const search = core.handleRequest(port, {
      id: 3,
      kind: 'search',
      request: {
        profile: 'quick-access-v1',
        buckets: ['document'],
        query: 'todo',
        limit: 20,
        nowMs: 1,
      },
    });
    resumes.shift()?.();
    // Something arrived during that yield, so it yields once more.
    expect(order).toEqual([]);
    resumes.shift()?.();
    await search;
    expect(order).toEqual(['search:todo']);

    await vi.waitFor(() => expect(resumes).toHaveLength(1));
    resumes.shift()?.();
    await replayed;
    expect(order).toEqual(['search:todo', 'read:replayed']);

    // A typed search that arrives alone starts at once.
    const alone = core.handleRequest(port, {
      id: 4,
      kind: 'search',
      request: {
        profile: 'quick-access-v1',
        buckets: ['document'],
        query: 'alone',
        limit: 20,
        nowMs: 1,
      },
    });
    expect(resumes).toHaveLength(0);
    await alone;
    expect(order.at(-1)).toBe('search:alone');
  });

  it('keeps the queue moving when it cannot yield between requests', async () => {
    const order: string[] = [];
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        readQuery: async (opId: string) => {
          order.push(opId);
          return { kind: 'miss' };
        },
      }),
    });
    const port = { postMessage: vi.fn() };
    const core = new CacheWorkerCore({
      afterArrivedMessages: () => {
        throw new Error('MessageChannel is not available');
      },
    });
    await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });
    await Promise.all(
      ['first', 'second', 'third'].map((opId, index) =>
        core.handleRequest(port, {
          id: index + 2,
          kind: 'read',
          opId,
          query: 'query Read { read }',
        })
      )
    );
    expect(order).toEqual(['first', 'second', 'third']);
  });

  it('coalesces queued affected rereads and runs them ahead of incidental reads', async () => {
    const order: string[] = [];
    let releaseBlocker!: () => void;
    let markBlockerStarted!: () => void;
    const blocker = new Promise<void>((resolve) => {
      releaseBlocker = resolve;
    });
    const blockerStarted = new Promise<void>((resolve) => {
      markBlockerStarted = resolve;
    });
    const readQuery = vi.fn(async (opId: string | undefined) => {
      order.push(`read:${opId}`);
      if (opId === 'client:blocker') {
        markBlockerStarted();
        await blocker;
      }
      return { kind: 'hit' as const, data: { opId } };
    });
    const enqueueOptimisticMutation = vi.fn(
      async (_originOpId: string | undefined, _uuid: string, query: string) => {
        order.push(`enqueue:${query}`);
        return {
          transactionId: query,
          revision: INITIAL_CACHE_REVISION,
          changed: [],
          affectedOps: [],
          reset: false,
          upsertKind: { kind: 'inserted' as const },
          initialClaim: { kind: 'not-runnable' as const },
        };
      }
    );
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        readQuery,
        enqueueOptimisticMutation,
      }),
    });
    const messages: unknown[] = [];
    const port = {
      postMessage: (message: unknown) =>
        messages.push(withoutAuthorityEnvelope(message)),
    };
    const core = new CacheWorkerCore();
    await core.handleRequest(port, {
      id: 1,
      kind: 'init',
      scope: 'scope-1',
    });

    const running = core.handleRequest(port, {
      id: 2,
      kind: 'read',
      opId: 'client:blocker',
      query: 'query Blocker { blocker }',
    });
    await blockerStarted;
    const ordinaryDuplicate = core.handleRequest(port, {
      id: 3,
      kind: 'read',
      opId: 'client:group-soup',
      query: 'query GroupSoup { groupSoup }',
      variables: { input: { limit: 20 } },
    });
    const incidental = core.handleRequest(port, {
      id: 4,
      kind: 'read',
      opId: 'client:child',
      query: 'query Child { child }',
    });
    const firstEnqueue = core.handleRequest(port, {
      generation: TEST_AUTHORITY_GENERATION,
      id: 5,
      kind: 'enqueue-optimistic-mutation',
      uuid: '00000000-0000-4000-8000-000000000008',
      query: 'mutation First { first }',
      data: { first: true },
      createdAtMs: 1,
      owner: 'runner',
      nowMs: 1,
      leaseExpiresAtMs: 1_001,
    });
    const secondEnqueue = core.handleRequest(port, {
      generation: TEST_AUTHORITY_GENERATION,
      id: 6,
      kind: 'enqueue-optimistic-mutation',
      uuid: '00000000-0000-4000-8000-000000000009',
      query: 'mutation Second { second }',
      data: { second: true },
      createdAtMs: 2,
      owner: 'runner',
      nowMs: 2,
      leaseExpiresAtMs: 1_002,
    });
    const affectedDuplicate = core.handleRequest(port, {
      id: 7,
      kind: 'read',
      opId: 'client:group-soup',
      query: 'query GroupSoup { groupSoup }',
      variables: { input: { limit: 20 } },
      priority: 'user-visible',
    });

    releaseBlocker();
    await Promise.all([
      running,
      ordinaryDuplicate,
      incidental,
      firstEnqueue,
      secondEnqueue,
      affectedDuplicate,
    ]);

    expect(order).toEqual([
      'read:client:blocker',
      'enqueue:mutation First { first }',
      'enqueue:mutation Second { second }',
      'read:client:group-soup',
      'read:client:child',
    ]);
    // Two read RPCs for the same active operation require one WASM call, so
    // the full denormalization and its storage batch read run once.
    expect(
      readQuery.mock.calls.filter(([opId]) => opId === 'client:group-soup')
    ).toHaveLength(1);
    expect(messages).toContainEqual({
      id: 3,
      ok: true,
      result: {
        kind: 'hit',
        data: { opId: 'client:group-soup' },
      },
    });
    expect(messages).toContainEqual({
      id: 7,
      ok: true,
      result: {
        kind: 'hit',
        data: { opId: 'client:group-soup' },
      },
    });
  });

  it('does not coalesce reads with different entity resolver semantics', async () => {
    let releaseBlocker!: () => void;
    let markBlockerStarted!: () => void;
    const blocker = new Promise<void>((resolve) => {
      releaseBlocker = resolve;
    });
    const blockerStarted = new Promise<void>((resolve) => {
      markBlockerStarted = resolve;
    });
    const readQuery = vi.fn(
      async (
        opId: string | undefined,
        _query?: string,
        _operationName?: string,
        _variables?: Record<string, unknown>,
        _entityResolvers?: readonly unknown[]
      ) => {
        if (opId === 'client:blocker') {
          markBlockerStarted();
          await blocker;
        }
        return { kind: 'miss' as const };
      }
    );
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({ readQuery }),
    });
    const port = { postMessage: vi.fn() };
    const core = new CacheWorkerCore();
    await core.handleRequest(port, {
      id: 1,
      kind: 'init',
      scope: 'scope-1',
    });

    const running = core.handleRequest(port, {
      id: 2,
      kind: 'read',
      opId: 'client:blocker',
      query: 'query Blocker { blocker }',
    });
    await blockerStarted;
    const firstResolvers = [
      {
        parentType: 'GraphqlUser',
        fieldName: 'emailThread',
        targetType: 'GraphqlSoupEmailThread',
        argumentPath: ['input', 'threadId'],
      },
    ];
    const secondResolvers = [
      {
        parentType: 'GraphqlUser',
        fieldName: 'emailThread',
        targetType: 'GraphqlSoupDocument',
        argumentPath: ['input', 'threadId'],
      },
    ];
    const first = core.handleRequest(port, {
      id: 3,
      kind: 'read',
      opId: 'client:entity',
      query: 'query Entity { entity }',
      entityResolvers: firstResolvers,
    });
    const second = core.handleRequest(port, {
      id: 4,
      kind: 'read',
      opId: 'client:entity',
      query: 'query Entity { entity }',
      entityResolvers: secondResolvers,
    });

    releaseBlocker();
    await Promise.all([running, first, second]);
    const entityCalls = readQuery.mock.calls.filter(
      ([opId]) => opId === 'client:entity'
    );
    expect(entityCalls).toHaveLength(2);
    expect(entityCalls.map((call) => call[4])).toEqual([
      firstResolvers,
      secondResolvers,
    ]);
  });

  it('does not reorder or coalesce reads across operation teardown', async () => {
    const order: string[] = [];
    let releaseBlocker!: () => void;
    let markBlockerStarted!: () => void;
    const blocker = new Promise<void>((resolve) => {
      releaseBlocker = resolve;
    });
    const blockerStarted = new Promise<void>((resolve) => {
      markBlockerStarted = resolve;
    });
    const readQuery = vi.fn(async (opId: string | undefined) => {
      order.push(`read:${opId}`);
      if (opId === 'client:blocker') {
        markBlockerStarted();
        await blocker;
      }
      return { kind: 'miss' as const };
    });
    const teardownOperation = vi.fn(async (opId: string) => {
      order.push(`teardown:${opId}`);
    });
    const enqueueOptimisticMutation = vi.fn(async () => {
      order.push('enqueue');
      return {
        transactionId: '1',
        revision: INITIAL_CACHE_REVISION,
        changed: [],
        affectedOps: [],
        reset: false,
        upsertKind: { kind: 'inserted' as const },
        initialClaim: { kind: 'not-runnable' as const },
      };
    });
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        readQuery,
        teardownOperation,
        enqueueOptimisticMutation,
      }),
    });
    const port = { postMessage: vi.fn() };
    const core = new CacheWorkerCore();
    await core.handleRequest(port, {
      id: 1,
      kind: 'init',
      scope: 'scope-1',
    });

    const running = core.handleRequest(port, {
      id: 2,
      kind: 'read',
      opId: 'client:blocker',
      query: 'query Blocker { blocker }',
    });
    await blockerStarted;
    const readBeforeTeardown = core.handleRequest(port, {
      id: 3,
      kind: 'read',
      opId: 'client:group-soup',
      query: 'query GroupSoup { groupSoup }',
    });
    const teardown = core.handleRequest(port, {
      id: 4,
      kind: 'teardown',
      opId: 'client:group-soup',
    });
    const enqueue = core.handleRequest(port, {
      generation: TEST_AUTHORITY_GENERATION,
      id: 5,
      kind: 'enqueue-optimistic-mutation',
      uuid: '00000000-0000-4000-8000-000000000010',
      query: 'mutation Update { update }',
      data: { update: true },
      createdAtMs: 1,
      owner: 'runner',
      nowMs: 1,
      leaseExpiresAtMs: 1_001,
    });
    const readAfterTeardown = core.handleRequest(port, {
      id: 6,
      kind: 'read',
      opId: 'client:group-soup',
      query: 'query GroupSoup { groupSoup }',
      priority: 'user-visible',
    });

    releaseBlocker();
    await Promise.all([
      running,
      readBeforeTeardown,
      teardown,
      enqueue,
      readAfterTeardown,
    ]);

    expect(order).toEqual([
      'read:client:blocker',
      // The local change concerns no operation, so the teardown doesn't hold it.
      'enqueue',
      'read:client:group-soup',
      'teardown:client:group-soup',
      'read:client:group-soup',
    ]);
    expect(
      readQuery.mock.calls.filter(([opId]) => opId === 'client:group-soup')
    ).toHaveLength(2);
  });

  it('dispatches variables-only inspection to the wasm engine', async () => {
    const variants = [{ variables: { input: { initial: { limit: 20 } } } }];
    const inspectQueryVariants = vi.fn().mockResolvedValue(variants);
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({ inspectQueryVariants }),
    });
    const messages: unknown[] = [];
    const port = {
      postMessage: (message: unknown) =>
        messages.push(withoutAuthorityEnvelope(message)),
    };
    const core = new CacheWorkerCore();
    const query =
      'query Views($input: GroupedSoupInput!) { user { groupSoup(input: $input) { bins { key } } } }';
    const path = [{ field: 'user' }, { field: 'groupSoup' }];

    await core.handleRequest(port, {
      id: 1,
      kind: 'init',
      scope: 'scope-1',
    });
    await core.handleRequest(port, {
      id: 2,
      kind: 'inspect-query-variants',
      query,
      operationName: 'Views',
      path,
    });

    expect(inspectQueryVariants).toHaveBeenCalledWith(query, 'Views', path);
    expect(messages.at(-1)).toEqual({ id: 2, ok: true, result: variants });
  });

  it('fails a request kind from a newer page instead of answering it', async () => {
    const messages: unknown[] = [];
    const port = {
      postMessage: (message: unknown) =>
        messages.push(withoutAuthorityEnvelope(message)),
    };
    const core = new CacheWorkerCore();
    const fromNewerPage = JSON.parse('{"id":1,"kind":"future-request"}');

    await core.handleRequest(port, fromNewerPage);

    expect(messages).toEqual([expect.objectContaining({ id: 1, ok: false })]);
  });

  it('pushes cache changes even without affected operations', async () => {
    const writeResult = {
      revision: INITIAL_CACHE_REVISION,
      revisionAdvanced: true,
      changed: ['GraphqlSoupDocument:doc-1'],
      affectedOps: [],
      reset: false,
    };
    const writeQuery = vi.fn().mockResolvedValue(writeResult);
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({ writeQuery }),
    });
    const messages: unknown[] = [];
    const port = {
      postMessage: (message: unknown) =>
        messages.push(withoutAuthorityEnvelope(message)),
    };
    const core = new CacheWorkerCore();
    core.addPort(port);

    await core.handleRequest(port, {
      id: 1,
      kind: 'init',
      scope: 'scope-1',
    });
    await core.handleRequest(port, {
      generation: TEST_AUTHORITY_GENERATION,
      id: 2,
      kind: 'write',
      originOpId: 'client:7',
      registration: {
        opId: 'client:7',
        entityResolvers: [],
      },
      query: 'query { user { id } }',
      data: { user: { id: 'user-1' } },
    });

    expect(writeQuery).toHaveBeenCalledWith(
      {
        originOpId: 'client:7',
        registration: { opId: 'client:7', entityResolvers: [] },
      },
      'query { user { id } }',
      undefined,
      undefined,
      { user: { id: 'user-1' } },
      undefined
    );
    expect(messages).toContainEqual({
      kind: 'cache-changed',
      revision: INITIAL_CACHE_REVISION,
    });
  });

  it.each([
    { searchChangedBuckets: [], unchangedViews: [], reset: false },
    {
      searchChangedBuckets: ['note'],
      unchangedViews: ['view-1'],
      reset: false,
    },
    { searchChangedBuckets: [], unchangedViews: ['view-1'], reset: true },
  ])(
    'scopes ordinary writes but not resets: %j',
    async ({ searchChangedBuckets, unchangedViews, reset }) => {
      loadCacheWasmMock.mockResolvedValue({
        openCache: vi.fn().mockResolvedValue({
          writeQuery: vi.fn().mockResolvedValue({
            revision: INITIAL_CACHE_REVISION,
            revisionAdvanced: true,
            changed: ['GraphqlUser:viewer'],
            affectedOps: [],
            reset,
            searchChangedBuckets,
            unchangedViews,
          }),
        }),
      });
      const messages: unknown[] = [];
      const port = {
        postMessage: (message: unknown) =>
          messages.push(withoutAuthorityEnvelope(message)),
      };
      const core = new CacheWorkerCore();
      core.addPort(port);
      await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });
      await core.handleRequest(port, {
        generation: TEST_AUTHORITY_GENERATION,
        id: 2,
        kind: 'write',
        query: '{ user { id } }',
        data: { user: { id: 'viewer' } },
      });
      expect(messages).toContainEqual({
        kind: 'cache-changed',
        revision: INITIAL_CACHE_REVISION,
        ...(reset ? { reset: true } : { searchChangedBuckets, unchangedViews }),
      });
    }
  );

  it('does not push cache changes for no-op writes', async () => {
    const writeResult = {
      revision: INITIAL_CACHE_REVISION,
      revisionAdvanced: false,
      changed: [],
      affectedOps: [],
      reset: false,
    };
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        writeQuery: vi.fn().mockResolvedValue(writeResult),
      }),
    });
    const messages: unknown[] = [];
    const port = {
      postMessage: (message: unknown) =>
        messages.push(withoutAuthorityEnvelope(message)),
    };
    const core = new CacheWorkerCore();
    core.addPort(port);

    await core.handleRequest(port, {
      id: 1,
      kind: 'init',
      scope: 'scope-1',
    });
    await core.handleRequest(port, {
      generation: TEST_AUTHORITY_GENERATION,
      id: 2,
      kind: 'write',
      query: 'subscription { soupUpdates { __typename } }',
      data: { soupUpdates: [] },
    });

    expect(messages).not.toContainEqual({
      kind: 'cache-changed',
      revision: INITIAL_CACHE_REVISION,
    });
  });

  it.each([true, false])(
    'notifies only hydration listeners when its revision advances (%s)',
    async (revisionAdvanced) => {
      const hydrateQuery = vi.fn().mockResolvedValue({
        revision: INITIAL_CACHE_REVISION,
        changed: ['GraphqlSoupDocument:doc-1'],
        affectedOps: ['client:7'],
        reset: false,
        data: { cursor: 'next' },
        revisionAdvanced,
        searchChangedBuckets: ['note'],
      });
      loadCacheWasmMock.mockResolvedValue({
        openCache: vi.fn().mockResolvedValue({ hydrateQuery }),
      });
      const messages: unknown[] = [];
      const port = {
        postMessage: (message: unknown) =>
          messages.push(withoutAuthorityEnvelope(message)),
      };
      const core = new CacheWorkerCore();
      core.addPort(port);

      await core.handleRequest(port, {
        id: 1,
        kind: 'init',
        scope: 'scope-1',
      });
      await core.handleRequest(port, {
        generation: TEST_AUTHORITY_GENERATION,
        id: 2,
        kind: 'hydrate',
        query: 'query Backfill { cursor }',
        data: { cursor: 'next' },
      });

      expect(messages).not.toContainEqual(
        expect.objectContaining({ kind: 'ops-affected' })
      );
      expect(messages).not.toContainEqual(
        expect.objectContaining({ kind: 'cache-changed' })
      );
      expect(
        messages.filter(
          (message) =>
            typeof message === 'object' &&
            message !== null &&
            'kind' in message &&
            message.kind === 'cache-hydrated'
        )
      ).toEqual(
        revisionAdvanced
          ? [
              {
                kind: 'cache-hydrated',
                revision: INITIAL_CACHE_REVISION,
                searchChangedBuckets: ['note'],
              },
            ]
          : []
      );
      expect(messages.at(-1)).toEqual({
        id: 2,
        ok: true,
        result: {
          kind: 'data',
          data: { cursor: 'next' },
          revision: INITIAL_CACHE_REVISION,
          reset: false,
        },
      });
    }
  );

  it('drains earlier request responses before consuming close and rejects later admission', async () => {
    const order: string[] = [];
    let releaseRead!: () => void;
    let markReadStarted!: () => void;
    const readStarted = new Promise<void>((resolve) => {
      markReadStarted = resolve;
    });
    const blocker = new Promise<void>((resolve) => {
      releaseRead = resolve;
    });
    const readQuery = vi.fn(async () => {
      order.push('read:start');
      markReadStarted();
      await blocker;
      order.push('read:done');
      return { kind: 'miss' as const };
    });
    const close = vi.fn(async () => {
      order.push('close');
    });
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({ readQuery, close }),
    });
    const messages: unknown[] = [];
    const port = {
      postMessage: (message: unknown) => {
        messages.push(withoutAuthorityEnvelope(message));
        if ((message as { id?: number }).id === 2) order.push('response');
      },
    };
    const core = new CacheWorkerCore();
    await core.handleRequest(port, {
      id: 1,
      kind: 'init',
      scope: 'scope-1',
    });

    const read = core.handleRequest(port, {
      id: 2,
      kind: 'read',
      query: 'query Read { value }',
    });
    await readStarted;
    const drain = core.drain();
    await core.handleRequest(port, {
      id: 3,
      kind: 'clear',
    });
    expect(messages).toContainEqual({
      id: 3,
      ok: false,
      error: 'cache engine is draining',
    });
    expect(close).not.toHaveBeenCalled();

    releaseRead();
    await Promise.all([read, drain]);
    expect(order).toEqual(['read:start', 'read:done', 'response', 'close']);
  });

  it.each([
    [false, 'openCacheWithOutcome'],
    [true, 'openCacheForRecoveryWithOutcome'],
  ] as const)(
    'asks for the storage grant from inside the WASM open (recovery: %s)',
    async (recoveryOpen, openName) => {
      const order: string[] = [];
      const open = vi.fn(
        async (
          _scope: string,
          _hotCapacity: number | undefined,
          grant?: () => Promise<void>
        ) => {
          order.push('owner-lock');
          await grant?.();
          order.push('storage');
          return { engine: {}, outcome: 'opened-existing' };
        }
      );
      loadCacheWasmMock.mockResolvedValue({ [openName]: open });
      const messages: unknown[] = [];
      const core = new CacheWorkerCore({
        recoveryOpen,
        onOwnerLockAcquired: async () => {
          order.push('grant');
        },
      });

      await core.handleRequest(
        {
          postMessage: (message: unknown) =>
            messages.push(withoutAuthorityEnvelope(message)),
        },
        { id: 1, kind: 'init', scope: 'scope-1' }
      );

      expect(order).toEqual(['owner-lock', 'grant', 'storage']);
      expect(messages).toEqual([{ id: 1, ok: true, result: null }]);
    }
  );

  it('refuses a WASM open that never asked for the storage grant', async () => {
    loadCacheWasmMock.mockResolvedValue({
      openCacheWithOutcome: vi.fn(async () => ({
        engine: {},
        outcome: 'opened-existing',
      })),
    });
    const messages: unknown[] = [];
    const core = new CacheWorkerCore({
      onOwnerLockAcquired: async () => undefined,
    });

    await core.handleRequest(
      {
        postMessage: (message: unknown) =>
          messages.push(withoutAuthorityEnvelope(message)),
      },
      { id: 1, kind: 'init', scope: 'scope-1' }
    );

    expect(messages).toEqual([
      {
        id: 1,
        ok: false,
        error: 'cache WASM does not support the owner-lock grant',
      },
    ]);
  });

  const busyOwnerLock = () =>
    Object.assign(new Error('owner lock is held by another context'), {
      cacheOwnerLockUnavailable: true,
    });

  const initMessages = async (core: CacheWorkerCore): Promise<unknown[]> => {
    const messages: unknown[] = [];
    await core.handleRequest(
      {
        postMessage: (message: unknown) =>
          messages.push(withoutAuthorityEnvelope(message)),
      },
      { id: 1, kind: 'init', scope: 'scope-1' }
    );
    return messages;
  };

  it.each([
    [false, 'openCacheWithOutcome'],
    [true, 'openCacheForRecoveryWithOutcome'],
  ] as const)(
    'opens only a free owner lock, asking before each retry (recovery: %s)',
    async (recoveryOpen, openName) => {
      const open = vi
        .fn()
        .mockRejectedValueOnce(busyOwnerLock())
        .mockRejectedValueOnce(busyOwnerLock())
        .mockImplementation(
          async (
            _scope: string,
            _hotCapacity: number | undefined,
            grant?: () => Promise<void>
          ) => {
            await grant?.();
            return { engine: {}, outcome: 'opened-existing' };
          }
        );
      loadCacheWasmMock.mockResolvedValue({
        [openName]: open,
        cacheDatabaseIdentity,
      });
      const onOwnerLockBusy = vi.fn(async (_attempt: number) => undefined);
      const core = new CacheWorkerCore({
        recoveryOpen,
        onOwnerLockAcquired: async () => undefined,
        onOwnerLockBusy,
      });

      expect(await initMessages(core)).toEqual([
        { id: 1, ok: true, result: null },
      ]);
      expect(onOwnerLockBusy.mock.calls).toEqual([[1], [2]]);
      // Every attempt declines to queue behind another holder.
      expect(open.mock.calls.map((call) => call[3])).toEqual([
        true,
        true,
        true,
      ]);
    }
  );

  it('gives up on a busy owner lock when told to stop retrying', async () => {
    const open = vi.fn().mockRejectedValue(busyOwnerLock());
    loadCacheWasmMock.mockResolvedValue({
      openCacheWithOutcome: open,
      cacheDatabaseIdentity,
    });
    const core = new CacheWorkerCore({
      onOwnerLockAcquired: async () => undefined,
      onOwnerLockBusy: async () => {
        throw new Error('owner lock stayed unavailable');
      },
    });

    expect(await initMessages(core)).toEqual([
      { id: 1, ok: false, error: 'owner lock stayed unavailable' },
    ]);
    expect(open).toHaveBeenCalledOnce();
  });

  it.each([
    [
      'predates storage versions',
      {},
      'cache WASM predates storage-versioned databases; rebuild it',
    ],
    [
      'names another version',
      { cacheDatabaseIdentity: () => 'graphql-cache:scope-1:s0.v0.t0' },
      'cache WASM storage version does not match this build',
    ],
  ])(
    'refuses a WASM build that %s before opening anything',
    async (_label, identity, error) => {
      const open = vi.fn();
      loadCacheWasmMock.mockResolvedValue({
        openCacheWithOutcome: open,
        ...identity,
      });
      const core = new CacheWorkerCore({
        onOwnerLockAcquired: async () => undefined,
        onOwnerLockBusy: async () => undefined,
      });

      expect(await initMessages(core)).toEqual([{ id: 1, ok: false, error }]);
      expect(open).not.toHaveBeenCalled();
    }
  );

  it('uses atomic recovery-open instead of opening before a reset', async () => {
    const openCache = vi.fn();
    const openCacheForRecovery = vi.fn().mockResolvedValue({});
    loadCacheWasmMock.mockResolvedValue({
      openCache,
      openCacheForRecovery,
    });
    const messages: unknown[] = [];
    const core = new CacheWorkerCore({ recoveryOpen: true });

    await core.handleRequest(
      {
        postMessage: (message: unknown) =>
          messages.push(withoutAuthorityEnvelope(message)),
      },
      { id: 1, kind: 'init', scope: 'scope-1', hotCapacity: 17 }
    );

    expect(openCache).not.toHaveBeenCalled();
    expect(openCacheForRecovery).toHaveBeenCalledWith('scope-1', 17);
    expect(messages).toEqual([{ id: 1, ok: true, result: null }]);
  });

  it('rejects repeated init scope and exact optional capacity mismatches', async () => {
    const openCache = vi.fn().mockResolvedValue({});
    loadCacheWasmMock.mockResolvedValue({ openCache });
    const messages: unknown[] = [];
    const port = {
      postMessage: (message: unknown) =>
        messages.push(withoutAuthorityEnvelope(message)),
    };
    const core = new CacheWorkerCore();

    await core.handleRequest(port, {
      id: 1,
      kind: 'init',
      scope: 'scope-1',
    });
    await core.handleRequest(port, {
      id: 2,
      kind: 'init',
      scope: 'scope-1',
    });
    await core.handleRequest(port, {
      id: 3,
      kind: 'init',
      scope: 'scope-2',
    });
    await core.handleRequest(port, {
      id: 4,
      kind: 'init',
      scope: 'scope-1',
      hotCapacity: 1,
    });

    expect(openCache).toHaveBeenCalledOnce();
    expect(messages).toEqual([
      { id: 1, ok: true, result: null },
      { id: 2, ok: true, result: null },
      {
        id: 3,
        ok: false,
        error:
          'cache worker already initialized for scope scope-1, got scope-2',
      },
      {
        id: 4,
        ok: false,
        error:
          'cache worker already initialized with hot capacity undefined, got 1',
      },
    ]);

    const capacityMessages: unknown[] = [];
    const capacityCore = new CacheWorkerCore();
    await capacityCore.handleRequest(
      { postMessage: (message: unknown) => capacityMessages.push(message) },
      { id: 5, kind: 'init', scope: 'scope-1', hotCapacity: 2 }
    );
    await capacityCore.handleRequest(
      { postMessage: (message: unknown) => capacityMessages.push(message) },
      { id: 6, kind: 'init', scope: 'scope-1' }
    );
    expect(capacityMessages.at(-1)).toEqual({
      id: 6,
      ok: false,
      error:
        'cache worker already initialized with hot capacity 2, got undefined',
    });
  });

  it('refreshes queue diagnostics only at bounded checkpoints and recalculates cached age on heartbeat/drain', async () => {
    let monotonicNow = 0;
    let wallClockNow = 1_000;
    const queueDiagnostics = vi.fn().mockResolvedValue({
      availability: 'available',
      depth: '2',
      oldestCreatedAtMs: '900',
    });
    const close = vi.fn().mockResolvedValue(undefined);
    const writeQuery = vi.fn().mockResolvedValue({
      revision: INITIAL_CACHE_REVISION,
      changed: [],
      affectedOps: [],
      reset: false,
    });
    loadCacheWasmMock.mockResolvedValue({
      openCacheWithOutcome: vi.fn().mockResolvedValue({
        engine: { queueDiagnostics, close, writeQuery },
        outcome: 'opened-new',
      }),
    });
    const observations: Array<Record<string, unknown>> = [];
    const core = new CacheWorkerCore({
      monotonicNow: () => monotonicNow,
      wallClockNow: () => wallClockNow,
      queueDiagnosticsIntervalMs: 60_000,
      telemetry: {
        record: (observation) => observations.push(observation),
        flush: vi.fn(),
      },
    });
    const port = { postMessage: vi.fn() };
    await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });
    monotonicNow = 1;
    await core.handleRequest(port, {
      generation: TEST_AUTHORITY_GENERATION,
      id: 2,
      kind: 'write',
      query: 'query Read { value }',
      data: { value: true },
    });
    await Promise.resolve();
    expect(queueDiagnostics).toHaveBeenCalledTimes(1);

    wallClockNow = 1_500;
    core.recordCachedQueueDiagnostics();
    expect(queueDiagnostics).toHaveBeenCalledTimes(1);
    monotonicNow = 60_001;
    await core.handleRequest(port, {
      generation: TEST_AUTHORITY_GENERATION,
      id: 3,
      kind: 'write',
      query: 'query Read { value }',
      data: { value: false },
    });
    await vi.waitFor(() =>
      expect(
        observations.filter(
          (observation) =>
            observation.name === 'graphql_cache.queue_diagnostics' &&
            observation.outcome === 'success'
        )
      ).toHaveLength(3)
    );
    wallClockNow = 2_000;
    await core.drain();
    expect(queueDiagnostics).toHaveBeenCalledTimes(2);
    expect(
      observations
        .filter(
          (observation) =>
            observation.name === 'graphql_cache.queue_diagnostics' &&
            observation.outcome === 'success'
        )
        .map(({ queueDepth, oldestAgeMs, queueDiagnosticsAvailability }) => ({
          queueDepth,
          oldestAgeMs,
          queueDiagnosticsAvailability,
        }))
    ).toEqual([
      {
        queueDepth: 2,
        oldestAgeMs: 100,
        queueDiagnosticsAvailability: 'available',
      },
      {
        queueDepth: 2,
        oldestAgeMs: 600,
        queueDiagnosticsAvailability: 'available',
      },
      {
        queueDepth: 2,
        oldestAgeMs: 600,
        queueDiagnosticsAvailability: 'available',
      },
      {
        queueDepth: 2,
        oldestAgeMs: 1_100,
        queueDiagnosticsAvailability: 'available',
      },
    ]);
  });

  it('reports a request answered a second after it arrived, split into its wait and its run', async () => {
    let monotonicNow = 0;
    let finishWrite!: () => void;
    const writeQuery = vi.fn(
      () =>
        new Promise((resolve) => {
          finishWrite = () =>
            resolve({
              revision: INITIAL_CACHE_REVISION,
              changed: [],
              affectedOps: [],
              reset: false,
            });
        })
    );
    const readQuery = vi.fn(async (opId: string) => {
      if (opId === 'op-3') monotonicNow += 300;
      return { kind: 'miss' };
    });
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({ writeQuery, readQuery }),
    });
    const observations: Array<Record<string, unknown>> = [];
    const core = new CacheWorkerCore({
      monotonicNow: () => monotonicNow,
      telemetry: {
        record: (observation) => observations.push(observation),
        flush: vi.fn(),
      },
    });
    const port = { postMessage: vi.fn() };
    await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });

    const write = core.handleRequest(port, {
      generation: TEST_AUTHORITY_GENERATION,
      id: 2,
      kind: 'write',
      query: 'query Read { value }',
      data: { value: true },
    });
    await vi.waitFor(() => expect(writeQuery).toHaveBeenCalledOnce());
    const readOp = (id: number, opId: string) =>
      core.handleRequest(port, {
        id,
        kind: 'read',
        opId,
        query: 'query Read { value }',
      });
    monotonicNow = 200;
    const read = readOp(3, 'op-1');
    // Joins the queued op-1 read, so its wait counts from 200.
    monotonicNow = 400;
    const duplicate = readOp(4, 'op-1');
    monotonicNow = 700;
    const behind = readOp(5, 'op-2');
    monotonicNow = 1_700;
    finishWrite();
    await Promise.all([write, read, duplicate, behind]);
    // Ran 300 ms: not reported.
    monotonicNow = 2_000;
    await readOp(6, 'op-3');

    expect(readQuery.mock.calls.map(([opId]) => opId)).toEqual([
      'op-1',
      'op-2',
      'op-3',
    ]);
    for (const id of [3, 4, 5, 6]) {
      expect(port.postMessage).toHaveBeenCalledWith(
        expect.objectContaining({ id, ok: true })
      );
    }
    expect(
      observations.filter(
        (observation) => observation.name === 'graphql_cache.slow_request'
      )
    ).toEqual([
      {
        name: 'graphql_cache.slow_request',
        operationCategory: 'write',
        requestKind: 'write',
        outcome: 'success',
        errorCode: 'none',
        queueWaitMs: 0,
        durationMs: 1_700,
        queueDepth: 0,
      },
      {
        name: 'graphql_cache.slow_request',
        operationCategory: 'read',
        requestKind: 'read',
        outcome: 'success',
        errorCode: 'none',
        queueWaitMs: 1_500,
        durationMs: 0,
        queueDepth: 1,
      },
      {
        name: 'graphql_cache.slow_request',
        operationCategory: 'read',
        requestKind: 'read',
        outcome: 'success',
        errorCode: 'none',
        queueWaitMs: 1_000,
        durationMs: 0,
        queueDepth: 0,
      },
    ]);
  });

  it('reports how long a slow write spent on its view proof', async () => {
    let monotonicNow = 0;
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        writeQuery: async () => {
          monotonicNow += 1_500;
          return {
            revision: '2',
            revisionAdvanced: true,
            changed: [],
            affectedOps: [],
            reset: false,
            revalidations: [],
            unchangedViews: ['view-1'],
            proofMs: 40,
          };
        },
      }),
    });
    const observations: Array<Record<string, unknown>> = [];
    const core = new CacheWorkerCore({
      monotonicNow: () => monotonicNow,
      telemetry: {
        record: (observation) => observations.push(observation),
        flush: vi.fn(),
      },
    });
    const port = { postMessage: vi.fn() };
    await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });
    await core.handleRequest(port, {
      generation: TEST_AUTHORITY_GENERATION,
      id: 2,
      kind: 'write',
      query: 'query Read { value }',
      data: { value: true },
    });

    expect(
      observations.filter(
        (observation) => observation.name === 'graphql_cache.slow_request'
      )
    ).toEqual([
      expect.objectContaining({
        requestKind: 'write',
        outcome: 'success',
        durationMs: 1_500,
        proofMs: 40,
      }),
    ]);
  });

  it('reports a failed view proof even on a fast write', async () => {
    let monotonicNow = 0;
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        writeQuery: async () => {
          monotonicNow += 5;
          return {
            revision: '2',
            revisionAdvanced: true,
            changed: [],
            affectedOps: [],
            reset: false,
            revalidations: [],
            proofMs: 3,
            proofFailed: true,
          };
        },
      }),
    });
    const observations: Array<Record<string, unknown>> = [];
    const core = new CacheWorkerCore({
      monotonicNow: () => monotonicNow,
      telemetry: {
        record: (observation) => observations.push(observation),
        flush: vi.fn(),
      },
    });
    const port = { postMessage: vi.fn() };
    await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });
    await core.handleRequest(port, {
      generation: TEST_AUTHORITY_GENERATION,
      id: 2,
      kind: 'write',
      query: 'query Read { value }',
      data: { value: true },
    });

    expect(
      observations.filter(
        (observation) => observation.name === 'graphql_cache.slow_request'
      )
    ).toEqual([
      expect.objectContaining({
        requestKind: 'write',
        outcome: 'success',
        durationMs: 5,
        proofMs: 3,
        proofFailed: true,
      }),
    ]);
  });

  it('reports a slow request that failed with its error class', async () => {
    let monotonicNow = 0;
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        readQuery: async () => {
          monotonicNow += 1_200;
          throw new Error('OPFS read failed');
        },
      }),
    });
    const observations: Array<Record<string, unknown>> = [];
    const core = new CacheWorkerCore({
      monotonicNow: () => monotonicNow,
      telemetry: {
        record: (observation) => observations.push(observation),
        flush: vi.fn(),
      },
    });
    const port = { postMessage: vi.fn() };
    await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });
    await core.handleRequest(port, {
      id: 2,
      kind: 'read',
      opId: 'op-1',
      query: 'query Read { value }',
    });

    expect(port.postMessage).toHaveBeenLastCalledWith(
      expect.objectContaining({ id: 2, ok: false })
    );
    expect(
      observations.filter(
        (observation) => observation.name === 'graphql_cache.slow_request'
      )
    ).toEqual([
      expect.objectContaining({
        requestKind: 'read',
        outcome: 'error',
        errorCode: 'opfs-io',
        queueWaitMs: 0,
        durationMs: 1_200,
      }),
    ]);
  });

  it('marks compatibility diagnostics unavailable instead of authoritative empty', async () => {
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({ close: vi.fn() }),
    });
    const observations: Array<Record<string, unknown>> = [];
    const core = new CacheWorkerCore({
      telemetry: {
        record: (observation) => observations.push(observation),
        flush: vi.fn(),
      },
    });
    await core.handleRequest(
      { postMessage: vi.fn() },
      { id: 1, kind: 'init', scope: 'compatibility' }
    );
    expect(observations).toContainEqual(
      expect.objectContaining({
        name: 'graphql_cache.queue_diagnostics',
        outcome: 'success',
        queueDiagnosticsAvailability: 'unavailable',
      })
    );
    expect(observations).not.toContainEqual(
      expect.objectContaining({
        name: 'graphql_cache.queue_diagnostics',
        queueDepth: 0,
      })
    );
  });

  it('serializes a hanging refresh away from correctness and bounds it without changing results', async () => {
    vi.useFakeTimers();
    let monotonicNow = 0;
    const queueDiagnostics = vi
      .fn()
      .mockResolvedValueOnce({
        availability: 'available',
        depth: '1',
        oldestCreatedAtMs: '10',
      })
      .mockImplementation(() => new Promise(() => {}));
    const readQuery = vi.fn().mockResolvedValue({ kind: 'miss' });
    const writeQuery = vi.fn().mockResolvedValue({
      revision: INITIAL_CACHE_REVISION,
      changed: [],
      affectedOps: [],
      reset: false,
    });
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        queueDiagnostics,
        readQuery,
        writeQuery,
        close: vi.fn(),
      }),
    });
    const observations: Array<Record<string, unknown>> = [];
    const port = { postMessage: vi.fn() };
    const core = new CacheWorkerCore({
      monotonicNow: () => monotonicNow,
      queueDiagnosticsIntervalMs: 0,
      queueDiagnosticsTimeoutMs: 20,
      telemetry: {
        record: (observation) => observations.push(observation),
        flush: vi.fn(),
      },
    });
    await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope' });
    monotonicNow = 1;
    await core.handleRequest(port, {
      generation: TEST_AUTHORITY_GENERATION,
      id: 2,
      kind: 'write',
      query: 'query Read { value }',
      data: { value: true },
    });
    await vi.waitFor(() => expect(queueDiagnostics).toHaveBeenCalledTimes(2));
    const read = core.handleRequest(port, {
      id: 3,
      kind: 'read',
      query: 'query Read { value }',
    });
    // The read is only picked up a task later; it must still be held then.
    await new Promise<void>((resolve) => {
      const { port1, port2 } = new MessageChannel();
      port1.onmessage = () => {
        port1.close();
        resolve();
      };
      port2.postMessage(undefined);
    });
    expect(readQuery).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(20);
    await read;
    expect(readQuery).toHaveBeenCalledOnce();
    expect(port.postMessage).toHaveBeenCalledWith({
      authorityGeneration: TEST_AUTHORITY_GENERATION,
      id: 3,
      ok: true,
      result: { kind: 'miss' },
    });
    expect(observations).toContainEqual(
      expect.objectContaining({
        name: 'graphql_cache.queue_diagnostics',
        outcome: 'error',
        errorCode: 'timeout',
      })
    );
  });

  it('keeps the latest snapshot after diagnostic errors and cancels hangs before drain', async () => {
    const resetError = Object.assign(new Error('diagnostic reset marker'), {
      cacheStorageResetRequired: true as const,
    });
    const queueDiagnostics = vi
      .fn()
      .mockResolvedValueOnce({
        availability: 'available',
        depth: '3',
        oldestCreatedAtMs: '100',
      })
      .mockRejectedValueOnce(resetError)
      .mockImplementation(() => new Promise(() => {}));
    const writeQuery = vi.fn().mockResolvedValue({
      revision: INITIAL_CACHE_REVISION,
      changed: [],
      affectedOps: [],
      reset: false,
    });
    const close = vi.fn().mockResolvedValue(undefined);
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        queueDiagnostics,
        writeQuery,
        close,
      }),
    });
    const onStorageResetRequired = vi.fn();
    const observations: Array<Record<string, unknown>> = [];
    const core = new CacheWorkerCore({
      queueDiagnosticsIntervalMs: 0,
      queueDiagnosticsTimeoutMs: 30_000,
      wallClockNow: () => 200,
      onStorageResetRequired,
      telemetry: {
        record: (observation) => observations.push(observation),
        flush: vi.fn(),
      },
    });
    const port = { postMessage: vi.fn() };
    await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope' });
    await core.handleRequest(port, {
      generation: TEST_AUTHORITY_GENERATION,
      id: 2,
      kind: 'write',
      query: 'query Read { value }',
      data: { value: true },
    });
    await vi.waitFor(() =>
      expect(observations).toContainEqual(
        expect.objectContaining({
          name: 'graphql_cache.queue_diagnostics',
          outcome: 'error',
        })
      )
    );
    core.recordCachedQueueDiagnostics();
    expect(onStorageResetRequired).not.toHaveBeenCalled();
    expect(observations).toContainEqual(
      expect.objectContaining({
        name: 'graphql_cache.queue_diagnostics',
        outcome: 'error',
      })
    );
    expect(observations.at(-1)).toMatchObject({
      name: 'graphql_cache.queue_diagnostics',
      outcome: 'success',
      queueDiagnosticsAvailability: 'available',
      queueDepth: 3,
      oldestAgeMs: 100,
    });

    await core.handleRequest(port, {
      generation: TEST_AUTHORITY_GENERATION,
      id: 3,
      kind: 'write',
      query: 'query Read { value }',
      data: { value: false },
    });
    await vi.waitFor(() => expect(queueDiagnostics).toHaveBeenCalledTimes(3));
    await expect(core.drain()).resolves.toBeUndefined();
    expect(close).toHaveBeenCalledOnce();
    expect(onStorageResetRequired).not.toHaveBeenCalled();
  });

  it('forwards person context through the worker without foreground invalidation or stale-write publication', async () => {
    const engine = {
      peopleContext: vi.fn().mockResolvedValue({ kind: 'missing' }),
      peopleSearch: vi.fn().mockResolvedValue({ kind: 'contextPending' }),
      peopleUpdate: vi
        .fn()
        .mockResolvedValue({ revision: '9', revisionAdvanced: true }),
    };
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue(engine),
    });
    const port = { postMessage: vi.fn() };
    const core = new CacheWorkerCore();
    core.addPort(port);
    await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });
    const scope = {
      identity: 'macro|viewer@example.com',
      storageGeneration: '00000000-0000-4000-8000-000000000001',
    };
    const update = {
      scope,
      epoch: '00000000-0000-4000-8000-000000000002',
      action: { kind: 'commit' },
    } as const;
    await core.handleRequest(port, { id: 2, kind: 'people-context', scope });
    expect(engine.peopleContext).toHaveBeenCalledWith(scope);
    await core.handleRequest(port, {
      generation: TEST_AUTHORITY_GENERATION,
      id: 3,
      kind: 'people-update',
      update,
    });
    expect(engine.peopleUpdate).toHaveBeenCalledWith(update);
    expect(port.postMessage).toHaveBeenCalledWith({
      authorityGeneration: TEST_AUTHORITY_GENERATION,
      kind: 'cache-hydrated',
      revision: '9',
      searchChangedBuckets: ['person'],
    });
    expect(port.postMessage).not.toHaveBeenCalledWith(
      expect.objectContaining({ kind: 'cache-changed' })
    );
    port.postMessage.mockClear();
    engine.peopleUpdate.mockRejectedValue(
      new Error('cache hydration scope changed')
    );
    await core.handleRequest(port, {
      generation: TEST_AUTHORITY_GENERATION,
      id: 4,
      kind: 'people-update',
      update,
    });
    expect(port.postMessage).not.toHaveBeenCalledWith(
      expect.objectContaining({ kind: 'cache-hydrated' })
    );
    expect(port.postMessage).toHaveBeenCalledWith(
      expect.objectContaining({
        id: 4,
        ok: false,
        error: 'cache hydration scope changed',
      })
    );
  });

  it.each(['write', 'hydrate'] as const)(
    'stores a channel commit with the %s it describes and answers what it did',
    async (kind) => {
      const channel = { channelId: 'c1', seq: '9', outcome: 'applied' };
      const answer = {
        revision: INITIAL_CACHE_REVISION,
        revisionAdvanced: true,
        changed: [],
        affectedOps: [],
        reset: false,
        channel,
      };
      const writeQuery = vi.fn().mockResolvedValue(answer);
      const hydrateQuery = vi.fn().mockResolvedValue(answer);
      loadCacheWasmMock.mockResolvedValue({
        openCache: vi.fn().mockResolvedValue({ writeQuery, hydrateQuery }),
      });
      const port = { postMessage: vi.fn() };
      const core = new CacheWorkerCore();
      core.addPort(port);
      await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });
      const channelCommit: ChannelCommitArgs = {
        channelId: 'c1',
        seq: '9',
        watermark: { kind: 'lower' },
      };
      await core.handleRequest(port, {
        generation: TEST_AUTHORITY_GENERATION,
        id: 2,
        kind,
        query: '{ user { id } }',
        data: {},
        channelCommit,
      });

      const engineArgs = (kind === 'write' ? writeQuery : hydrateQuery).mock
        .calls[0];
      expect(
        kind === 'write' ? engineArgs?.[0]?.channelCommit : engineArgs?.at(-1)
      ).toEqual(channelCommit);
      expect(port.postMessage).toHaveBeenCalledWith(
        expect.objectContaining({
          id: 2,
          ok: true,
          result: expect.objectContaining({ channel }),
        })
      );
    }
  );

  it('forwards a guarded hydration and publishes nothing on scope rejection', async () => {
    const hydrateQuery = vi
      .fn()
      .mockRejectedValue(new Error('cache hydration scope changed'));
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({ hydrateQuery }),
    });
    const port = { postMessage: vi.fn() };
    const core = new CacheWorkerCore();
    core.addPort(port);
    await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });
    port.postMessage.mockClear();
    const scope = {
      identity: 'viewer',
      storageGeneration: '00000000-0000-4000-8000-000000000001',
    };
    await core.handleRequest(port, {
      generation: TEST_AUTHORITY_GENERATION,
      id: 2,
      kind: 'hydrate',
      query: '{ user { id } }',
      data: {},
      identity: 'viewer',
      hydrationScope: scope,
    });
    expect(hydrateQuery).toHaveBeenCalledWith(
      '{ user { id } }',
      undefined,
      undefined,
      {},
      'viewer',
      scope,
      undefined
    );
    expect(port.postMessage).not.toHaveBeenCalledWith(
      expect.objectContaining({ kind: 'cache-hydrated' })
    );
    expect(port.postMessage).not.toHaveBeenCalledWith(
      expect.objectContaining({ kind: 'cache-changed' })
    );
  });

  it('records and broadcasts identity-changing hydration as a logical reset', async () => {
    const hydrateQuery = vi.fn().mockResolvedValue({
      revision: INITIAL_CACHE_REVISION,
      revisionAdvanced: true,
      changed: ['GraphqlUser:user-1'],
      affectedOps: ['client:7'],
      reset: true,
      data: { cursor: 'next' },
    });
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({ hydrateQuery }),
    });
    const observations: Array<Record<string, unknown>> = [];
    const port = { postMessage: vi.fn() };
    const core = new CacheWorkerCore({
      telemetry: {
        record: (observation) => observations.push(observation),
        flush: vi.fn(),
      },
    });
    core.addPort(port);
    await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });

    await core.handleRequest(port, {
      generation: TEST_AUTHORITY_GENERATION,
      id: 2,
      kind: 'hydrate',
      query: 'query Backfill { cursor }',
      data: { cursor: 'next' },
      identity: 'user-2',
    });

    expect(observations).toContainEqual(
      expect.objectContaining({
        name: 'graphql_cache.logical_reset',
        resetReason: 'identity-change',
      })
    );
    expect(port.postMessage).toHaveBeenCalledWith({
      authorityGeneration: TEST_AUTHORITY_GENERATION,
      kind: 'ops-affected',
      opIds: ['client:7'],
      keys: ['GraphqlUser:user-1'],
    });
    expect(port.postMessage).toHaveBeenCalledWith({
      authorityGeneration: TEST_AUTHORITY_GENERATION,
      kind: 'cache-changed',
      revision: INITIAL_CACHE_REVISION,
      reset: true,
    });
    expect(port.postMessage).toHaveBeenLastCalledWith({
      authorityGeneration: TEST_AUTHORITY_GENERATION,
      id: 2,
      ok: true,
      result: {
        kind: 'data',
        data: { cursor: 'next' },
        revision: INITIAL_CACHE_REVISION,
        reset: true,
      },
    });
  });

  it('reports the initialization outcome but leaves every reset phase to the coordinator', async () => {
    const observations: Array<Record<string, unknown>> = [];
    loadCacheWasmMock.mockResolvedValue({
      openCacheWithOutcome: vi.fn().mockResolvedValue({
        engine: {
          queueDiagnostics: vi.fn().mockResolvedValue({
            availability: 'available',
            depth: '0',
            oldestCreatedAtMs: null,
          }),
        },
        outcome: 'reset-corrupt',
      }),
    });
    const onInitializationOutcome = vi.fn();
    const core = new CacheWorkerCore({
      onInitializationOutcome,
      telemetry: {
        record: (observation) => observations.push(observation),
        flush: vi.fn(),
      },
    });
    await core.handleRequest(
      { postMessage: vi.fn() },
      { id: 1, kind: 'init', scope: 'scope-1' }
    );

    expect(onInitializationOutcome).toHaveBeenCalledOnce();
    expect(onInitializationOutcome).toHaveBeenCalledWith(
      'reset-corrupt',
      'reset'
    );
    expect(
      observations.filter((observation) =>
        [
          'graphql_cache.storage_reset_required',
          'graphql_cache.logical_reset',
          'graphql_cache.reset_wipe',
        ].includes(String(observation.name))
      )
    ).toEqual([]);
    expect(observations).toContainEqual(
      expect.objectContaining({
        name: 'graphql_cache.schema_init',
        openOutcome: 'reset-corrupt',
      })
    );
  });

  it('records what bringing the opened records to the schema did', async () => {
    const observations: Array<Record<string, unknown>> = [];
    loadCacheWasmMock.mockResolvedValue({
      openCacheWithOutcome: vi.fn().mockResolvedValue({
        engine: {
          queueDiagnostics: vi.fn().mockResolvedValue({
            availability: 'available',
            depth: '0',
            oldestCreatedAtMs: null,
          }),
        },
        outcome: 'opened-existing',
        schemaChange: {
          change: 'types',
          changedTypes: 2,
          droppedRecords: 40,
          incompleteDocuments: 0,
          retiredOverlays: 1,
          adoptMs: 12.5,
        },
      }),
    });
    const core = new CacheWorkerCore({
      telemetry: {
        record: (observation) => observations.push(observation),
        flush: vi.fn(),
      },
    });
    await core.handleRequest(
      { postMessage: vi.fn() },
      { id: 1, kind: 'init', scope: 'scope-1' }
    );

    expect(observations).toContainEqual(
      expect.objectContaining({
        name: 'graphql_cache.schema_init',
        openOutcome: 'opened-existing',
        schemaChange: 'types',
        schemaChangedTypes: 2,
        schemaDroppedRecords: 40,
        schemaIncompleteDocuments: 0,
        schemaRetiredOverlays: 1,
        schemaAdoptMs: 12.5,
      })
    );
  });

  it('tells the engine that a lost queue was told of, when it can be', async () => {
    const queueLossTold = vi.fn().mockResolvedValue(undefined);
    for (const engine of [{}, { queueLossTold }]) {
      loadCacheWasmMock.mockResolvedValue({
        openCacheWithOutcome: vi.fn().mockResolvedValue({
          engine,
          outcome: 'opened-existing',
          queue: { outcome: 'unreadable', kept: 0, dropped: 1 },
        }),
      });
      const core = new CacheWorkerCore();
      await core.queueLossTold();
      await core.handleRequest(
        { postMessage: vi.fn() },
        { id: 1, kind: 'init', scope: 'scope-1' }
      );

      expect(queueLossTold).not.toHaveBeenCalled();
      await core.queueLossTold();
    }

    expect(queueLossTold).toHaveBeenCalledExactlyOnceWith();
  });

  it.each([
    ['opened-existing', undefined, 'preserved'],
    ['opened-existing', 'none', 'preserved'],
    ['opened-existing', 'kept', 'preserved'],
    ['opened-existing', 'partial', 'reset'],
    ['opened-existing', 'abandoned', 'reset'],
    ['opened-new', 'none', 'reset'],
    ['reset-storage-uncertain', undefined, 'reset'],
    ['reset-storage-uncertain', 'none', 'reset'],
    ['reset-storage-uncertain', 'kept', 'preserved'],
    ['reset-corrupt', 'partial', 'reset'],
    ['reset-corrupt', 'unreadable', 'reset'],
    ['reset-incompatible', 'abandoned', 'reset'],
  ])(
    'after %s with a queue %s reports the queue %s',
    async (outcome, crossing, queue) => {
      const observations: Array<Record<string, unknown>> = [];
      loadCacheWasmMock.mockResolvedValue({
        openCacheWithOutcome: vi.fn().mockResolvedValue({
          engine: {},
          outcome,
          ...(crossing === undefined
            ? {}
            : { queue: { outcome: crossing, kept: 2, dropped: 1 } }),
        }),
      });
      const onInitializationOutcome = vi.fn();
      const core = new CacheWorkerCore({
        onInitializationOutcome,
        telemetry: {
          record: (observation) => observations.push(observation),
          flush: vi.fn(),
        },
      });
      await core.handleRequest(
        { postMessage: vi.fn() },
        { id: 1, kind: 'init', scope: 'scope-1' }
      );

      expect(onInitializationOutcome).toHaveBeenCalledExactlyOnceWith(
        outcome,
        queue
      );
      expect(
        observations.filter(({ queueOutcome }) => queueOutcome !== undefined)
      ).toEqual(
        crossing === undefined || crossing === 'none'
          ? []
          : [
              expect.objectContaining({
                name: 'graphql_cache.schema_init',
                openOutcome: outcome,
                queueOutcome: crossing,
                queueKept: 2,
                queueDropped: 1,
              }),
            ]
      );
    }
  );

  it.each([
    // A Reset tier keeps the queue in its own database.
    ['opened-existing', 'reset', undefined],
    // A file that could not take the schema is wiped keeping its queue.
    ['reset-corrupt', 'types', 'kept'],
  ] as const)(
    'after %s whose schema change was %s, the queue crossing %s, reports both and keeps the queue',
    async (outcome, change, crossing) => {
      const observations: Array<Record<string, unknown>> = [];
      loadCacheWasmMock.mockResolvedValue({
        openCacheWithOutcome: vi.fn().mockResolvedValue({
          engine: {},
          outcome,
          schemaChange: {
            change,
            ...(change === 'reset' ? { resetReason: 'unreadable' } : {}),
            changedTypes: change === 'types' ? 1 : 0,
            droppedRecords: 40,
            incompleteDocuments: 0,
            retiredOverlays: 1,
            adoptMs: 12.5,
          },
          ...(crossing === undefined
            ? {}
            : { queue: { outcome: crossing, kept: 1, dropped: 0 } }),
        }),
      });
      const onInitializationOutcome = vi.fn();
      const core = new CacheWorkerCore({
        onInitializationOutcome,
        telemetry: {
          record: (observation) => observations.push(observation),
          flush: vi.fn(),
        },
      });
      await core.handleRequest(
        { postMessage: vi.fn() },
        { id: 1, kind: 'init', scope: 'scope-1' }
      );

      expect(onInitializationOutcome).toHaveBeenCalledExactlyOnceWith(
        outcome,
        'preserved'
      );
      expect(
        observations.filter(({ name }) => name === 'graphql_cache.schema_init')
      ).toEqual([
        expect.objectContaining({
          openOutcome: outcome,
          schemaChange: change,
          schemaRetiredOverlays: 1,
          ...(change === 'reset' ? { schemaResetReason: 'unreadable' } : {}),
          ...(crossing === undefined
            ? {}
            : { queueOutcome: crossing, queueKept: 1, queueDropped: 0 }),
        }),
      ]);
    }
  );

  it('times each step of a queue that crosses', async () => {
    const observations: Array<Record<string, unknown>> = [];
    loadCacheWasmMock.mockResolvedValue({
      openCacheForRecoveryWithOutcome: vi.fn().mockResolvedValue({
        engine: {},
        outcome: 'reset-storage-uncertain',
        queue: {
          outcome: 'kept',
          kept: 2,
          dropped: 0,
          readMs: 40,
          wipeMs: 5,
          importMs: 7,
        },
      }),
    });
    const core = new CacheWorkerCore({
      recoveryOpen: true,
      telemetry: {
        record: (observation) => observations.push(observation),
        flush: vi.fn(),
      },
    });
    await core.handleRequest(
      { postMessage: vi.fn() },
      { id: 1, kind: 'init', scope: 'scope-1' }
    );

    const step = {
      openOutcome: 'reset-storage-uncertain',
      queueOutcome: 'kept',
    };
    expect(
      observations.filter(
        ({ name, queueOutcome }) =>
          queueOutcome !== undefined && name !== 'graphql_cache.schema_init'
      )
    ).toEqual([
      expect.objectContaining({
        ...step,
        name: 'graphql_cache.queue_read',
        durationMs: 40,
      }),
      expect.objectContaining({
        ...step,
        name: 'graphql_cache.recovery_wipe',
        durationMs: 5,
      }),
      expect.objectContaining({
        ...step,
        name: 'graphql_cache.queue_import',
        durationMs: 7,
      }),
    ]);
  });

  it.each([
    ['unreadable', 'error', 'integrity'],
    ['abandoned', 'success', 'none'],
    ['partial', 'success', 'none'],
  ])(
    'records a %s queue as read with %s',
    async (queue, outcome, errorCode) => {
      const observations: Array<Record<string, unknown>> = [];
      loadCacheWasmMock.mockResolvedValue({
        openCacheForRecoveryWithOutcome: vi.fn().mockResolvedValue({
          engine: {},
          outcome: 'reset-storage-uncertain',
          queue: { outcome: queue, kept: 0, dropped: 1, readMs: 40, wipeMs: 5 },
        }),
      });
      const core = new CacheWorkerCore({
        recoveryOpen: true,
        telemetry: {
          record: (observation) => observations.push(observation),
          flush: vi.fn(),
        },
      });
      await core.handleRequest(
        { postMessage: vi.fn() },
        { id: 1, kind: 'init', scope: 'scope-1' }
      );
      expect(
        observations
          .filter(({ name }) =>
            [
              'graphql_cache.queue_read',
              'graphql_cache.recovery_wipe',
            ].includes(String(name))
          )
          .map(({ name, ...step }) => [name, step.outcome, step.errorCode])
      ).toEqual([
        ['graphql_cache.queue_read', outcome, errorCode],
        ['graphql_cache.recovery_wipe', 'success', 'none'],
      ]);
    }
  );

  it('leaves recovery-open wipe authority with the coordinator', async () => {
    const observations: Array<Record<string, unknown>> = [];
    loadCacheWasmMock.mockResolvedValue({
      openCacheForRecoveryWithOutcome: vi.fn().mockResolvedValue({
        engine: {
          queueDiagnostics: vi.fn().mockResolvedValue({
            availability: 'available',
            depth: '0',
            oldestCreatedAtMs: null,
          }),
        },
        outcome: 'reset-storage-uncertain',
      }),
    });
    const onInitializationOutcome = vi.fn();
    const core = new CacheWorkerCore({
      recoveryOpen: true,
      onInitializationOutcome,
      telemetry: {
        record: (observation) => observations.push(observation),
        flush: vi.fn(),
      },
    });
    await core.handleRequest(
      { postMessage: vi.fn() },
      { id: 1, kind: 'init', scope: 'scope-1' }
    );
    expect(onInitializationOutcome).toHaveBeenCalledWith(
      'reset-storage-uncertain',
      'reset'
    );
    expect(
      observations.filter((observation) =>
        [
          'graphql_cache.storage_reset_required',
          'graphql_cache.logical_reset',
          'graphql_cache.reset_wipe',
        ].includes(String(observation.name))
      )
    ).toEqual([]);
  });

  it('reports a latched storage-reset marker once before returning failures', async () => {
    const resetError = Object.assign(
      new Error('cache storage reset required'),
      {
        cacheStorageResetRequired: true as const,
      }
    );
    const readQuery = vi.fn().mockRejectedValue(resetError);
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({ readQuery }),
    });
    const onStorageResetRequired = vi.fn();
    const observations: Array<Record<string, unknown>> = [];
    const messages: unknown[] = [];
    const port = {
      postMessage: (message: unknown) =>
        messages.push(withoutAuthorityEnvelope(message)),
    };
    const core = new CacheWorkerCore({
      onStorageResetRequired,
      telemetry: {
        record: (observation) => observations.push(observation),
        flush: vi.fn(),
      },
    });
    await core.handleRequest(port, {
      id: 1,
      kind: 'init',
      scope: 'scope-1',
    });

    await core.handleRequest(port, {
      id: 2,
      kind: 'read',
      query: 'query Read { value }',
    });
    await core.handleRequest(port, {
      id: 3,
      kind: 'read',
      query: 'query ReadAgain { value }',
    });

    expect(onStorageResetRequired).toHaveBeenCalledTimes(1);
    expect(onStorageResetRequired).toHaveBeenCalledWith(resetError);
    expect(
      observations.filter((observation) =>
        [
          'graphql_cache.storage_reset_required',
          'graphql_cache.reset_wipe',
        ].includes(String(observation.name))
      )
    ).toEqual([]);
    expect(messages.slice(-2)).toEqual([
      { id: 2, ok: false, error: 'cache storage reset required' },
      { id: 3, ok: false, error: 'cache storage reset required' },
    ]);
  });

  function quietTimer() {
    const timers: { run: () => void; cancelled: boolean }[] = [];
    const afterQuiet = vi.fn((run: () => void) => {
      const timer = { run, cancelled: false };
      timers.push(timer);
      return () => {
        timer.cancelled = true;
      };
    });
    return {
      afterQuiet,
      armed: () => timers.filter((timer) => !timer.cancelled).length,
      /** Ends the quiet period of every wait still armed. */
      elapse: () => {
        const live = timers.filter((timer) => !timer.cancelled);
        timers.length = 0;
        for (const timer of live) timer.run();
      },
    };
  }

  function delayTimer() {
    const timers: { run: () => void; ms: number; cancelled: boolean }[] = [];
    const afterDelay = vi.fn((run: () => void, ms: number) => {
      const timer = { run, ms, cancelled: false };
      timers.push(timer);
      return () => {
        timer.cancelled = true;
      };
    });
    const live = () => timers.filter((timer) => !timer.cancelled);
    return {
      afterDelay,
      armed: () => live().map((timer) => timer.ms),
      elapse: () => {
        const due = live();
        timers.length = 0;
        for (const timer of due) timer.run();
      },
    };
  }

  function walFlushEngine(order: string[], flushWal?: () => Promise<boolean>) {
    return {
      readQuery: async (opId: string) => {
        order.push(`read:${opId}`);
        return { kind: 'miss' };
      },
      currentStorageGeneration: async () => {
        order.push('generation');
        return '00000000-0000-4000-8000-000000000001';
      },
      writeQuery: async () => {
        order.push('write');
        return {
          revision: INITIAL_CACHE_REVISION,
          revisionAdvanced: false,
          changed: [],
          affectedOps: [],
          reset: false,
        };
      },
      ...(flushWal ? { flushWal } : {}),
    };
  }

  function walFlushRequests(core: CacheWorkerCore) {
    const port = { postMessage: vi.fn() };
    let id = 1;
    return {
      init: () =>
        core.handleRequest(port, { id: id++, kind: 'init', scope: 'scope-1' }),
      read: (opId: string) =>
        core.handleRequest(port, {
          id: id++,
          kind: 'read',
          opId,
          query: 'query Read { read }',
        }),
      generation: () =>
        core.handleRequest(port, {
          id: id++,
          kind: 'current-storage-generation',
        }),
      write: () =>
        core.handleRequest(port, {
          generation: TEST_AUTHORITY_GENERATION,
          id: id++,
          kind: 'write',
          query: 'query { user { id } }',
          data: { user: { id: 'user-1' } },
        }),
    };
  }

  /** Lets a request's settlement (its `finally`) run after its answer. */
  const settle = () => new Promise<void>((resolve) => setImmediate(resolve));

  /** Opens the cache and runs the flush its open leaves due. */
  async function openAndFlush(
    requests: ReturnType<typeof walFlushRequests>,
    delay: ReturnType<typeof delayTimer>,
    flushWal: ReturnType<typeof vi.fn>,
    order: string[]
  ) {
    await requests.init();
    await settle();
    delay.elapse();
    await vi.waitFor(() => expect(flushWal).toHaveBeenCalledOnce());
    await settle();
    flushWal.mockClear();
    order.length = 0;
  }

  it('flushes the WAL once, 250 ms after the last of a burst of writes', async () => {
    const order: string[] = [];
    const flushWal = vi.fn(async () => {
      order.push('flush');
      return true;
    });
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue(walFlushEngine(order, flushWal)),
    });
    const delay = delayTimer();
    const core = new CacheWorkerCore({
      monotonicNow: () => 0,
      afterArrivedMessages: (resume) => queueMicrotask(resume),
      afterDelay: delay.afterDelay,
    });
    const requests = walFlushRequests(core);
    await openAndFlush(requests, delay, flushWal, order);

    // A read leaves nothing to flush.
    await requests.read('alone');
    await settle();
    expect(delay.armed()).toEqual([]);

    // Each write re-arms the one wait.
    await requests.write();
    await requests.write();
    await requests.read('after');
    await settle();
    expect(delay.armed()).toEqual([250]);
    expect(flushWal).not.toHaveBeenCalled();

    delay.elapse();
    await vi.waitFor(() =>
      expect(order).toEqual([
        'read:alone',
        'write',
        'write',
        'read:after',
        'flush',
      ])
    );
    await requests.read('flushed');
    await settle();
    expect(delay.armed()).toEqual([]);
    expect(flushWal).toHaveBeenCalledOnce();
  });

  it('restarts the quiet wait before a WAL flush when a request runs', async () => {
    const order: string[] = [];
    const flushWal = vi.fn(async () => {
      order.push('flush');
      return true;
    });
    let hold = false;
    let finishWrite: (() => void) | undefined;
    const engine = walFlushEngine(order, flushWal);
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        ...engine,
        writeQuery: async () => {
          if (hold) {
            await new Promise<void>((resolve) => {
              finishWrite = resolve;
            });
          }
          return engine.writeQuery();
        },
      }),
    });
    const delay = delayTimer();
    const core = new CacheWorkerCore({
      monotonicNow: () => 0,
      afterArrivedMessages: (resume) => queueMicrotask(resume),
      afterDelay: delay.afterDelay,
    });
    const requests = walFlushRequests(core);
    await openAndFlush(requests, delay, flushWal, order);

    await requests.write();
    await settle();
    expect(delay.armed()).toEqual([250]);
    hold = true;
    const second = requests.write();
    await vi.waitFor(() => expect(finishWrite).toBeDefined());
    // The running request took the wait down; nothing flushes under it.
    expect(delay.armed()).toEqual([]);
    finishWrite?.();
    await second;
    await settle();
    expect(order).toEqual(['write', 'write']);
    expect(delay.armed()).toEqual([250]);
    delay.elapse();
    await vi.waitFor(() => expect(order).toEqual(['write', 'write', 'flush']));
  });

  it('flushes the WAL between requests 2 s after its first write when writes never stop', async () => {
    const order: string[] = [];
    const flushWal = vi.fn(async () => {
      order.push('flush');
      return true;
    });
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue(walFlushEngine(order, flushWal)),
    });
    let now = 0;
    const delay = delayTimer();
    const core = new CacheWorkerCore({
      monotonicNow: () => now,
      afterArrivedMessages: (resume) => queueMicrotask(resume),
      afterDelay: delay.afterDelay,
    });
    const requests = walFlushRequests(core);
    await openAndFlush(requests, delay, flushWal, order);

    await requests.write();
    await settle();
    expect(delay.armed()).toEqual([250]);
    // Near the cap the wait shrinks to what is left of it.
    now = 1_900;
    await requests.write();
    await settle();
    expect(delay.armed()).toEqual([100]);
    // Past the cap the flush runs before the next request.
    now = 2_100;
    await Promise.all([requests.write(), requests.read('next')]);
    await settle();
    expect(order).toEqual(['write', 'write', 'flush', 'read:next', 'write']);
    expect(flushWal).toHaveBeenCalledOnce();

    // The cap counts from the first write after the flush.
    now = 2_200;
    await requests.write();
    await settle();
    expect(delay.armed()).toEqual([250]);
  });

  it('cancels the quiet wait when a WAL flush runs because it is overdue', async () => {
    const order: string[] = [];
    let hold = false;
    let release: (() => void) | undefined;
    const flushWal = vi.fn(async () => {
      if (hold) await new Promise<void>((resolve) => (release = resolve));
      order.push('flush');
      return true;
    });
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue(walFlushEngine(order, flushWal)),
    });
    let now = 0;
    const delay = delayTimer();
    const core = new CacheWorkerCore({
      monotonicNow: () => now,
      afterArrivedMessages: (resume) => queueMicrotask(resume),
      afterDelay: delay.afterDelay,
    });
    const requests = walFlushRequests(core);
    await openAndFlush(requests, delay, flushWal, order);

    await requests.write();
    await settle();
    now = 1_900;
    await requests.write();
    await settle();
    expect(delay.armed()).toEqual([100]);

    hold = true;
    now = 2_100;
    const read = requests.read('next');
    await vi.waitFor(() => expect(release).toBeDefined());
    expect(delay.armed()).toEqual([]);
    release?.();
    await read;
    await settle();
    delay.elapse();
    await settle();
    expect(order).toEqual(['write', 'write', 'flush', 'read:next']);
    expect(flushWal).toHaveBeenCalledOnce();
  });

  it('flushes the WAL before it reads the storage generation back', async () => {
    const order: string[] = [];
    const flushWal = vi.fn(async () => {
      order.push('flush');
      return true;
    });
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue(walFlushEngine(order, flushWal)),
    });
    const delay = delayTimer();
    const core = new CacheWorkerCore({
      afterArrivedMessages: (resume) => queueMicrotask(resume),
      afterDelay: delay.afterDelay,
    });
    const requests = walFlushRequests(core);
    await openAndFlush(requests, delay, flushWal, order);

    // Nothing to flush: the generation answers at once.
    await requests.generation();
    await requests.write();
    await settle();
    expect(delay.armed()).toEqual([250]);
    // A hydration checkpoint saved after this read must not outlive the write.
    await requests.generation();
    await settle();
    expect(order).toEqual(['generation', 'write', 'flush', 'generation']);
    expect(delay.armed()).toEqual([]);
  });

  it('flushes the WAL before a generation read that is still queued when the worker drains', async () => {
    const order: string[] = [];
    let releaseWrite: (() => void) | undefined;
    let holdWrite = false;
    const flushWal = vi.fn(async () => {
      order.push('flush');
      return true;
    });
    const engine = walFlushEngine(order, flushWal);
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        ...engine,
        writeQuery: async () => {
          if (holdWrite) {
            await new Promise<void>((resolve) => {
              releaseWrite = resolve;
            });
          }
          return engine.writeQuery();
        },
        close: async () => {
          order.push('close');
        },
      }),
    });
    const delay = delayTimer();
    const core = new CacheWorkerCore({
      afterArrivedMessages: (resume) => queueMicrotask(resume),
      afterDelay: delay.afterDelay,
    });
    const requests = walFlushRequests(core);
    await openAndFlush(requests, delay, flushWal, order);

    holdWrite = true;
    const write = requests.write();
    await vi.waitFor(() => expect(releaseWrite).toBeDefined());
    const generation = requests.generation();
    const drained = core.drain();
    releaseWrite?.();
    await Promise.all([write, generation, drained]);
    expect(order).toEqual(['write', 'flush', 'generation', 'close']);
  });

  it('runs a typed search queued behind a generation read before the flush that read waits for', async () => {
    const order: string[] = [];
    const resumes: (() => void)[] = [];
    let holdArrivals = false;
    const flushWal = vi.fn(async () => {
      order.push('flush');
      return true;
    });
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        ...walFlushEngine(order, flushWal),
        search: async (request: { query: string }) => {
          order.push(`search:${request.query}`);
          return { documents: [], nextCursor: null };
        },
      }),
    });
    const delay = delayTimer();
    const core = new CacheWorkerCore({
      afterArrivedMessages: (resume) => {
        if (holdArrivals) resumes.push(resume);
        else queueMicrotask(resume);
      },
      afterDelay: delay.afterDelay,
    });
    const requests = walFlushRequests(core);
    await openAndFlush(requests, delay, flushWal, order);
    await requests.write();
    await settle();

    holdArrivals = true;
    const generation = requests.generation();
    const search = core.handleRequest(
      { postMessage: vi.fn() },
      {
        id: 100,
        kind: 'search',
        request: {
          profile: 'quick-access-v1',
          buckets: ['document'],
          query: 'todo',
          limit: 20,
          nowMs: 1,
        },
      }
    );
    holdArrivals = false;
    while (resumes.length > 0) resumes.shift()?.();
    await Promise.all([generation, search]);
    expect(order).toEqual(['write', 'search:todo', 'flush', 'generation']);
  });

  it('arms no WAL flush when the engine flushes in every COMMIT', async () => {
    const order: string[] = [];
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue(walFlushEngine(order)),
    });
    const delay = delayTimer();
    const core = new CacheWorkerCore({
      afterArrivedMessages: (resume) => queueMicrotask(resume),
      afterDelay: delay.afterDelay,
    });
    const requests = walFlushRequests(core);
    await requests.init();
    await requests.write();
    await settle();
    expect(delay.afterDelay).not.toHaveBeenCalled();
  });

  it('records a failed WAL flush and reports the reset it latched', async () => {
    const order: string[] = [];
    const flushWal = vi.fn(async (): Promise<boolean> => true);
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue(walFlushEngine(order, flushWal)),
    });
    const record = vi.fn();
    const onStorageResetRequired = vi.fn();
    const delay = delayTimer();
    const core = new CacheWorkerCore({
      onStorageResetRequired,
      telemetry: { record, flush: vi.fn() },
      afterArrivedMessages: (resume) => queueMicrotask(resume),
      afterDelay: delay.afterDelay,
    });
    const requests = walFlushRequests(core);
    await openAndFlush(requests, delay, flushWal, order);
    const flushError = Object.assign(new Error('opfs flush failed'), {
      cacheStorageResetRequired: true,
    });
    flushWal.mockRejectedValueOnce(flushError);

    await requests.write();
    await settle();
    delay.elapse();
    await vi.waitFor(() =>
      expect(record).toHaveBeenCalledWith(
        expect.objectContaining({
          name: 'graphql_cache.wal_flush',
          operationCategory: 'storage',
          outcome: 'error',
        })
      )
    );
    expect(onStorageResetRequired).toHaveBeenCalledExactlyOnceWith(flushError);
  });

  it('flushes a streamed sync page after the quiet wait, and reports the reset a failed flush latched', async () => {
    const order: string[] = [];
    const flushWal = vi.fn(async (): Promise<boolean> => {
      order.push('flush');
      return true;
    });
    const syncResult = {
      reason: 'complete',
      durationMs: 1,
      bytes: 3,
      lanes: [{ id: 'tasks', pages: 1, items: 1, writeMs: 1, done: true }],
    };
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        ...walFlushEngine(order, flushWal),
        syncBegin: vi.fn().mockResolvedValue('{"lanes":[]}'),
        syncFeed: vi.fn().mockResolvedValue(1),
        syncApplyNext: vi.fn(async () => {
          order.push('sync-page');
          return {
            kind: 'hydrated',
            lane: 'tasks',
            write: {
              revision: '2',
              revisionAdvanced: true,
              searchChangedBuckets: [],
              changed: [],
              affectedOps: [],
              reset: false,
              revalidations: [],
            },
          };
        }),
        syncFinish: vi.fn().mockResolvedValue({ ok: true, result: syncResult }),
        syncAbort: vi.fn(),
      }),
    });
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response('{}\n'))
    );
    const record = vi.fn();
    const onStorageResetRequired = vi.fn();
    const delay = delayTimer();
    const core = new CacheWorkerCore({
      onStorageResetRequired,
      telemetry: { record, flush: vi.fn() },
      afterArrivedMessages: (resume) => queueMicrotask(resume),
      afterDelay: delay.afterDelay,
    });
    const requests = walFlushRequests(core);
    await openAndFlush(requests, delay, flushWal, order);
    const port = { postMessage: vi.fn() };
    const sync = () =>
      core.handleRequest(port, {
        id: 100 + flushWal.mock.calls.length,
        kind: 'sync-start',
        args: {
          url: 'https://api.example.test/items/soup/graphql/stream',
          headers: {},
          pass: 'first' as const,
          queries: {},
        },
      });

    try {
      // A page the sync wrote waits for the quiet wait, as any cache write.
      await sync();
      await settle();
      expect(order).toContain('sync-page');
      expect(order).not.toContain('flush');
      expect(delay.armed()).toEqual([250]);
      delay.elapse();
      await vi.waitFor(() => expect(order.at(-1)).toBe('flush'));
      await settle();

      // The flush after the next page fails: its reset is reported.
      const flushError = Object.assign(new Error('opfs flush failed'), {
        cacheStorageResetRequired: true,
      });
      flushWal.mockRejectedValueOnce(flushError);
      await sync();
      await settle();
      expect(delay.armed()).toEqual([250]);
      delay.elapse();
      await vi.waitFor(() =>
        expect(onStorageResetRequired).toHaveBeenCalledExactlyOnceWith(
          flushError
        )
      );
      expect(record).toHaveBeenCalledWith(
        expect.objectContaining({
          name: 'graphql_cache.wal_flush',
          outcome: 'error',
        })
      );
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it('flushes a sync page an overdue flush ran before, while the stream waits for more', async () => {
    const order: string[] = [];
    const flushWal = vi.fn(async (): Promise<boolean> => {
      order.push('flush');
      return true;
    });
    let now = 0;
    let pages = 0;
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        ...walFlushEngine(order, flushWal),
        syncBegin: vi.fn().mockResolvedValue('{"lanes":[]}'),
        // One chunk carries two pages.
        syncFeed: vi.fn().mockResolvedValue(2),
        syncApplyNext: vi.fn(async () => {
          pages += 1;
          order.push(`sync-page-${pages}`);
          // The first page takes the oldest unflushed write past 2 s, so
          // the flush runs before the second page, not after it.
          if (pages === 1) now = 2_100;
          return {
            kind: 'hydrated',
            lane: 'tasks',
            write: {
              revision: String(pages + 1),
              revisionAdvanced: true,
              searchChangedBuckets: [],
              changed: [],
              affectedOps: [],
              reset: false,
              revalidations: [],
            },
          };
        }),
        syncFinish: vi.fn().mockResolvedValue({
          ok: true,
          result: { reason: 'complete', durationMs: 1, bytes: 3, lanes: [] },
        }),
        syncAbort: vi.fn(),
      }),
    });
    // The stream sends that chunk and stays open: no later step runs.
    let body!: ReadableStreamDefaultController<Uint8Array>;
    vi.stubGlobal(
      'fetch',
      vi.fn(
        async () =>
          new Response(
            new ReadableStream<Uint8Array>({
              start(controller) {
                body = controller;
                controller.enqueue(new TextEncoder().encode('{}\n'));
              },
            })
          )
      )
    );
    const delay = delayTimer();
    const core = new CacheWorkerCore({
      monotonicNow: () => now,
      afterArrivedMessages: (resume) => queueMicrotask(resume),
      afterDelay: delay.afterDelay,
    });
    const requests = walFlushRequests(core);
    await openAndFlush(requests, delay, flushWal, order);
    const port = { postMessage: vi.fn() };
    const run = core.handleRequest(port, {
      id: 100,
      kind: 'sync-start',
      args: {
        url: 'https://api.example.test/items/soup/graphql/stream',
        headers: {},
        pass: 'first' as const,
        queries: {},
      },
    });

    try {
      await vi.waitFor(() => expect(order).toContain('sync-page-2'));
      await settle();
      expect(order).toEqual(['sync-page-1', 'flush', 'sync-page-2']);
      // The second page arms the quiet wait itself, and is flushed by it.
      expect(delay.armed()).toEqual([250]);
      delay.elapse();
      await vi.waitFor(() => expect(order.at(-1)).toBe('flush'));
    } finally {
      body.close();
      await run;
      vi.unstubAllGlobals();
    }
  });

  it('reports a WAL flush of 200 ms or more, and no faster one', async () => {
    const order: string[] = [];
    let now = 0;
    let flushTakes = 0;
    let flushed = true;
    const flushWal = vi.fn(async () => {
      now += flushTakes;
      return flushed;
    });
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue(walFlushEngine(order, flushWal)),
    });
    const record = vi.fn();
    const delay = delayTimer();
    const core = new CacheWorkerCore({
      monotonicNow: () => now,
      telemetry: { record, flush: vi.fn() },
      afterArrivedMessages: (resume) => queueMicrotask(resume),
      afterDelay: delay.afterDelay,
    });
    const requests = walFlushRequests(core);
    await openAndFlush(requests, delay, flushWal, order);
    const flushes = () =>
      record.mock.calls.filter(
        ([observation]) => observation.name === 'graphql_cache.wal_flush'
      );

    flushTakes = 199;
    await requests.write();
    await settle();
    delay.elapse();
    await vi.waitFor(() => expect(flushWal).toHaveBeenCalledTimes(1));
    await settle();
    expect(flushes()).toEqual([]);

    flushTakes = 200;
    await requests.write();
    await settle();
    delay.elapse();
    await vi.waitFor(() => expect(flushes()).toHaveLength(1));
    expect(flushes()[0]?.[0]).toEqual({
      name: 'graphql_cache.wal_flush',
      operationCategory: 'storage',
      outcome: 'success',
      durationMs: 200,
    });

    // A slow call that found nothing to flush is not a slow flush.
    flushTakes = 300;
    flushed = false;
    await requests.write();
    await settle();
    delay.elapse();
    await vi.waitFor(() => expect(flushWal).toHaveBeenCalledTimes(3));
    await settle();
    expect(flushes()).toHaveLength(1);
  });

  it('runs an idle WAL copy that fell due during a WAL flush once the flush ends', async () => {
    const order: string[] = [];
    let finishFlush: (() => void) | undefined;
    let hold = false;
    const flushWal = vi.fn(async () => {
      order.push('flush');
      if (hold) {
        await new Promise<void>((resolve) => {
          finishFlush = resolve;
        });
      }
      return true;
    });
    const checkpointIfDue = vi.fn(async () => {
      order.push('copy');
      return { ran: false, backfilledFrames: 0, walFrames: 0 };
    });
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        ...walFlushEngine(order, flushWal),
        checkpointIfDue,
      }),
    });
    const delay = delayTimer();
    const quiet = quietTimer();
    const core = new CacheWorkerCore({
      monotonicNow: () => 0,
      afterArrivedMessages: (resume) => queueMicrotask(resume),
      afterDelay: delay.afterDelay,
      afterQuiet: quiet.afterQuiet,
    });
    const requests = walFlushRequests(core);
    await requests.init();
    await settle();
    quiet.elapse();
    await vi.waitFor(() => expect(checkpointIfDue).toHaveBeenCalledOnce());
    delay.elapse();
    await vi.waitFor(() => expect(flushWal).toHaveBeenCalledOnce());
    await settle();
    quiet.elapse();
    order.length = 0;
    checkpointIfDue.mockClear();
    hold = true;

    await requests.write();
    await settle();
    delay.elapse();
    await vi.waitFor(() => expect(finishFlush).toBeDefined());
    // The copy's quiet ends while the flush holds the engine: it waits.
    quiet.elapse();
    expect(checkpointIfDue).not.toHaveBeenCalled();
    finishFlush?.();
    await vi.waitFor(() => expect(quiet.armed()).toBe(1));
    quiet.elapse();
    await vi.waitFor(() => expect(order).toEqual(['write', 'flush', 'copy']));
  });

  it('cancels a pending WAL flush on drain', async () => {
    const order: string[] = [];
    const flushWal = vi.fn(async () => true);
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        ...walFlushEngine(order, flushWal),
        close: vi.fn().mockResolvedValue(undefined),
      }),
    });
    const delay = delayTimer();
    const core = new CacheWorkerCore({
      afterArrivedMessages: (resume) => queueMicrotask(resume),
      afterDelay: delay.afterDelay,
    });
    const requests = walFlushRequests(core);
    await openAndFlush(requests, delay, flushWal, order);
    await requests.write();
    await settle();
    expect(delay.armed()).toEqual([250]);
    await core.drain();
    expect(delay.armed()).toEqual([]);
    expect(flushWal).not.toHaveBeenCalled();
  });

  it('checkpoints the WAL once quiet after a write, after the requests that follow it', async () => {
    const order: string[] = [];
    const checkpointIfDue = vi.fn(async () => {
      order.push('checkpoint');
      return { ran: true, walFrames: 640, backfilledFrames: 640 };
    });
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        readQuery: async (opId: string) => {
          order.push(`read:${opId}`);
          return { kind: 'miss' };
        },
        writeQuery: async () => {
          order.push('write');
          return {
            revision: INITIAL_CACHE_REVISION,
            revisionAdvanced: false,
            changed: [],
            affectedOps: [],
            reset: false,
          };
        },
        checkpointIfDue,
      }),
    });
    const record = vi.fn();
    const port = { postMessage: vi.fn() };
    const quiet = quietTimer();
    const core = new CacheWorkerCore({
      telemetry: { record, flush: vi.fn() },
      afterArrivedMessages: (resume) => queueMicrotask(resume),
      afterQuiet: quiet.afterQuiet,
    });
    const read = (id: number, opId: string) =>
      core.handleRequest(port, {
        id,
        kind: 'read',
        opId,
        query: 'query Read { read }',
      });

    // Opening may leave a WAL from the last session; the boot reads that
    // follow run first and re-arm the wait.
    await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });
    await new Promise<void>((resolve) => setImmediate(resolve));
    expect(quiet.armed()).toBe(1);
    await read(2, 'boot');
    await new Promise<void>((resolve) => setImmediate(resolve));
    expect(quiet.armed()).toBe(1);
    quiet.elapse();
    await vi.waitFor(() => expect(order).toEqual(['read:boot', 'checkpoint']));

    // A read writes nothing, so it leaves nothing to copy.
    await read(3, 'alone');
    await new Promise<void>((resolve) => setImmediate(resolve));
    expect(quiet.armed()).toBe(0);

    await core.handleRequest(port, {
      generation: TEST_AUTHORITY_GENERATION,
      id: 4,
      kind: 'write',
      query: 'query { user { id } }',
      data: { user: { id: 'user-1' } },
    });
    await read(5, 'after-write');
    expect(order.slice(3)).toEqual(['write', 'read:after-write']);
    await new Promise<void>((resolve) => setImmediate(resolve));
    expect(quiet.armed()).toBe(1);
    quiet.elapse();
    await vi.waitFor(() =>
      expect(order.slice(3)).toEqual([
        'write',
        'read:after-write',
        'checkpoint',
      ])
    );
    expect(checkpointIfDue).toHaveBeenCalledTimes(2);
    expect(record).toHaveBeenCalledWith(
      expect.objectContaining({
        name: 'graphql_cache.wal_checkpoint',
        operationCategory: 'storage',
        outcome: 'success',
        count: 640,
        walFrames: 640,
      })
    );
  });

  it('copies no WAL while a request runs, and waits for the next quiet period', async () => {
    let finishRead!: () => void;
    const readQuery = vi.fn(
      () =>
        new Promise<{ kind: 'miss' }>((resolve) => {
          finishRead = () => resolve({ kind: 'miss' });
        })
    );
    const checkpointIfDue = vi
      .fn()
      .mockResolvedValue({ ran: true, walFrames: 600, backfilledFrames: 600 });
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({ readQuery, checkpointIfDue }),
    });
    const quiet = quietTimer();
    const port = { postMessage: vi.fn() };
    const core = new CacheWorkerCore({
      afterArrivedMessages: (resume) => queueMicrotask(resume),
      afterQuiet: quiet.afterQuiet,
    });
    await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });
    const read = core.handleRequest(port, {
      id: 2,
      kind: 'read',
      opId: 'slow',
      query: 'query Read { read }',
    });
    await vi.waitFor(() => expect(readQuery).toHaveBeenCalledTimes(1));
    quiet.elapse();
    await new Promise<void>((resolve) => setImmediate(resolve));
    expect(checkpointIfDue).not.toHaveBeenCalled();

    finishRead();
    await read;
    await new Promise<void>((resolve) => setImmediate(resolve));
    expect(quiet.armed()).toBe(1);
    quiet.elapse();
    await vi.waitFor(() => expect(checkpointIfDue).toHaveBeenCalledTimes(1));
  });

  it('keeps the engine healthy when a WAL checkpoint fails and retries it after the next request', async () => {
    const checkpointIfDue = vi
      .fn()
      .mockRejectedValueOnce(new Error('cache turso database error'))
      .mockResolvedValue({ ran: false, walFrames: 12, backfilledFrames: 0 });
    const readQuery = vi.fn().mockResolvedValue({ kind: 'miss' });
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({ readQuery, checkpointIfDue }),
    });
    const record = vi.fn();
    const onStorageResetRequired = vi.fn();
    const port = { postMessage: vi.fn() };
    const quiet = quietTimer();
    const core = new CacheWorkerCore({
      telemetry: { record, flush: vi.fn() },
      onStorageResetRequired,
      afterArrivedMessages: (resume) => queueMicrotask(resume),
      afterQuiet: quiet.afterQuiet,
    });
    await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });
    await new Promise<void>((resolve) => setImmediate(resolve));
    expect(quiet.armed()).toBe(1);
    quiet.elapse();
    await vi.waitFor(() =>
      expect(record).toHaveBeenCalledWith(
        expect.objectContaining({
          name: 'graphql_cache.wal_checkpoint',
          outcome: 'error',
        })
      )
    );

    // The next request runs, even a read, and the quiet after it tries again.
    await core.handleRequest(port, {
      id: 2,
      kind: 'read',
      opId: 'after-failure',
      query: 'query Read { read }',
    });
    expect(port.postMessage).toHaveBeenLastCalledWith(
      expect.objectContaining({ id: 2, ok: true })
    );
    await new Promise<void>((resolve) => setImmediate(resolve));
    expect(quiet.armed()).toBe(1);
    quiet.elapse();
    await vi.waitFor(() => expect(checkpointIfDue).toHaveBeenCalledTimes(2));
    expect(onStorageResetRequired).not.toHaveBeenCalled();
    // A checkpoint with nothing due records nothing, and is not retried.
    expect(
      record.mock.calls.filter(
        ([event]) => event.name === 'graphql_cache.wal_checkpoint'
      )
    ).toHaveLength(1);
    await core.handleRequest(port, {
      id: 3,
      kind: 'read',
      opId: 'later',
      query: 'query Read { read }',
    });
    await new Promise<void>((resolve) => setImmediate(resolve));
    expect(quiet.armed()).toBe(0);
  });

  it('reports a WAL checkpoint that found the database files busy', async () => {
    const busyError = Object.assign(
      new Error('OPFS sync handle open failed (NoModificationAllowedError)'),
      { cacheStorageBusy: true as const }
    );
    const checkpointIfDue = vi.fn().mockRejectedValue(busyError);
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({ checkpointIfDue }),
    });
    const onStorageBusy = vi.fn();
    const quiet = quietTimer();
    const core = new CacheWorkerCore({
      onStorageBusy,
      afterArrivedMessages: (resume) => queueMicrotask(resume),
      afterQuiet: quiet.afterQuiet,
    });
    await core.handleRequest(
      { postMessage: vi.fn() },
      { id: 1, kind: 'init', scope: 'scope-1' }
    );
    await new Promise<void>((resolve) => setImmediate(resolve));
    expect(quiet.armed()).toBe(1);
    quiet.elapse();
    await vi.waitFor(() => expect(onStorageBusy).toHaveBeenCalledOnce());
  });

  it('arms no WAL checkpoint when the engine cannot copy one', async () => {
    const readQuery = vi.fn().mockResolvedValue({ kind: 'miss' });
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({ readQuery }),
    });
    const quiet = quietTimer();
    const core = new CacheWorkerCore({
      afterArrivedMessages: (resume) => queueMicrotask(resume),
      afterQuiet: quiet.afterQuiet,
    });
    await core.handleRequest(
      { postMessage: vi.fn() },
      { id: 1, kind: 'init', scope: 'scope-1' }
    );
    await new Promise<void>((resolve) => setImmediate(resolve));
    expect(quiet.afterQuiet).not.toHaveBeenCalled();
  });

  it('writes the Mail attachment facts in batches once quiet, then copies the WAL', async () => {
    const order: string[] = [];
    // The last batch of a cache without optimistic Mail documents reads
    // none and still writes the marker.
    const steps = [
      { documents: 64, done: false, ran: true },
      { documents: 64, done: false, ran: true },
      { documents: 0, done: true, ran: true },
    ];
    const writeAttachmentFacts = vi.fn(async () => {
      order.push('facts');
      return steps.shift() ?? { documents: 0, done: true, ran: false };
    });
    const checkpointIfDue = vi.fn(async () => {
      order.push('checkpoint');
      return { ran: true, walFrames: 600, backfilledFrames: 600 };
    });
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi
        .fn()
        .mockResolvedValue({ writeAttachmentFacts, checkpointIfDue }),
    });
    const record = vi.fn();
    const quiet = quietTimer();
    const core = new CacheWorkerCore({
      telemetry: { record, flush: vi.fn() },
      afterArrivedMessages: (resume) => queueMicrotask(resume),
      afterQuiet: quiet.afterQuiet,
    });
    await core.handleRequest(
      { postMessage: vi.fn() },
      { id: 1, kind: 'init', scope: 'scope-1' }
    );
    await new Promise<void>((resolve) => setImmediate(resolve));
    expect(writeAttachmentFacts).not.toHaveBeenCalled();
    quiet.elapse();
    await vi.waitFor(() => expect(order).toEqual(['facts', 'facts', 'facts']));
    // One event per batch, the last included, so a drain between two loses
    // none.
    expect(
      record.mock.calls
        .map(([observation]) => observation)
        .filter(({ name }) => name === 'graphql_cache.attachment_facts')
        .map(({ operationCategory, outcome, count }) => ({
          operationCategory,
          outcome,
          count,
        }))
    ).toEqual(
      [64, 64, 0].map((count) => ({
        operationCategory: 'storage',
        outcome: 'success',
        count,
      }))
    );
    // The batches committed: the WAL copy follows the next quiet period.
    await new Promise<void>((resolve) => setImmediate(resolve));
    expect(quiet.armed()).toBe(1);
    quiet.elapse();
    await vi.waitFor(() =>
      expect(order).toEqual(['facts', 'facts', 'facts', 'checkpoint'])
    );
    await new Promise<void>((resolve) => setImmediate(resolve));
    expect(quiet.armed()).toBe(0);
    expect(writeAttachmentFacts).toHaveBeenCalledTimes(3);
  });

  it('flushes the WAL after Mail attachment fact batches, between them once overdue', async () => {
    const order: string[] = [];
    let now = 0;
    const steps = [
      { documents: 64, done: false, ran: true },
      { documents: 64, done: false, ran: true },
      { documents: 64, done: false, ran: true },
      { documents: 0, done: true, ran: true },
    ];
    // Each batch takes a second, so the third ends when the first's COMMIT
    // has waited the 2 s bound for its flush.
    const writeAttachmentFacts = vi.fn(async () => {
      order.push('facts');
      now += 1_000;
      return steps.shift() ?? { documents: 0, done: true, ran: false };
    });
    const flushWal = vi.fn(async () => {
      order.push('flush');
      return true;
    });
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        ...walFlushEngine(order, flushWal),
        writeAttachmentFacts,
      }),
    });
    const quiet = quietTimer();
    const delay = delayTimer();
    const core = new CacheWorkerCore({
      monotonicNow: () => now,
      afterArrivedMessages: (resume) => queueMicrotask(resume),
      afterQuiet: quiet.afterQuiet,
      afterDelay: delay.afterDelay,
    });
    const requests = walFlushRequests(core);
    await openAndFlush(requests, delay, flushWal, order);

    quiet.elapse();
    await vi.waitFor(() =>
      expect(order).toEqual(['facts', 'facts', 'facts', 'flush'])
    );
    await settle();
    // The flush re-armed the idle wait; the last batch follows it.
    quiet.elapse();
    await vi.waitFor(() =>
      expect(order).toEqual(['facts', 'facts', 'facts', 'flush', 'facts'])
    );
    await settle();
    // Its COMMIT is flushed once the worker has been quiet.
    expect(delay.armed()).toEqual([250]);
    delay.elapse();
    await vi.waitFor(() =>
      expect(order).toEqual([
        'facts',
        'facts',
        'facts',
        'flush',
        'facts',
        'flush',
      ])
    );
    expect(writeAttachmentFacts).toHaveBeenCalledTimes(4);
  });

  it('flushes the WAL after an attachment step that ran no batch', async () => {
    // The step that finds the last doubted shadow gone records the facts as
    // complete, a COMMIT, while it reports `ran: false`.
    const order: string[] = [];
    const writeAttachmentFacts = vi.fn(async () => {
      order.push('facts');
      return { documents: 0, done: true, ran: false };
    });
    const flushWal = vi.fn(async () => {
      order.push('flush');
      return true;
    });
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({
        ...walFlushEngine(order, flushWal),
        writeAttachmentFacts,
      }),
    });
    const quiet = quietTimer();
    const delay = delayTimer();
    const core = new CacheWorkerCore({
      monotonicNow: () => 0,
      afterArrivedMessages: (resume) => queueMicrotask(resume),
      afterQuiet: quiet.afterQuiet,
      afterDelay: delay.afterDelay,
    });
    const requests = walFlushRequests(core);
    await openAndFlush(requests, delay, flushWal, order);

    quiet.elapse();
    await vi.waitFor(() => expect(order).toEqual(['facts']));
    await settle();
    expect(delay.armed()).toEqual([250]);
    delay.elapse();
    await vi.waitFor(() => expect(order).toEqual(['facts', 'flush']));
    expect(writeAttachmentFacts).toHaveBeenCalledTimes(1);
  });

  it('records no batch for a cache that already has its attachment facts', async () => {
    const writeAttachmentFacts = vi
      .fn()
      .mockResolvedValue({ documents: 0, done: true, ran: false });
    const checkpointIfDue = vi
      .fn()
      .mockResolvedValue({ ran: false, walFrames: 4, backfilledFrames: 0 });
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi
        .fn()
        .mockResolvedValue({ writeAttachmentFacts, checkpointIfDue }),
    });
    const record = vi.fn();
    const quiet = quietTimer();
    const core = new CacheWorkerCore({
      telemetry: { record, flush: vi.fn() },
      afterArrivedMessages: (resume) => queueMicrotask(resume),
      afterQuiet: quiet.afterQuiet,
    });
    await core.handleRequest(
      { postMessage: vi.fn() },
      { id: 1, kind: 'init', scope: 'scope-1' }
    );
    await new Promise<void>((resolve) => setImmediate(resolve));
    quiet.elapse();
    await vi.waitFor(() =>
      expect(writeAttachmentFacts).toHaveBeenCalledTimes(1)
    );
    await new Promise<void>((resolve) => setImmediate(resolve));
    quiet.elapse();
    await vi.waitFor(() => expect(checkpointIfDue).toHaveBeenCalledTimes(1));
    expect(writeAttachmentFacts).toHaveBeenCalledTimes(1);
    expect(
      record.mock.calls.filter(
        ([observation]) => observation.name === 'graphql_cache.attachment_facts'
      )
    ).toEqual([]);
  });

  it('runs a request that arrives during a batch before the next batch', async () => {
    const order: string[] = [];
    let finishBatch!: () => void;
    const writeAttachmentFacts = vi
      .fn()
      .mockImplementationOnce(
        () =>
          new Promise((resolve) => {
            finishBatch = () => {
              order.push('facts');
              resolve({ documents: 64, done: false, ran: true });
            };
          })
      )
      .mockImplementation(async () => {
        order.push('facts');
        return { documents: 3, done: true, ran: true };
      });
    const readQuery = vi.fn(async (_opId: string | undefined) => {
      order.push('read');
      return { kind: 'miss' };
    });
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({ writeAttachmentFacts, readQuery }),
    });
    const quiet = quietTimer();
    const port = { postMessage: vi.fn() };
    const core = new CacheWorkerCore({
      afterArrivedMessages: (resume) => queueMicrotask(resume),
      afterQuiet: quiet.afterQuiet,
    });
    await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });
    await new Promise<void>((resolve) => setImmediate(resolve));
    quiet.elapse();
    await vi.waitFor(() =>
      expect(writeAttachmentFacts).toHaveBeenCalledTimes(1)
    );
    const read = core.handleRequest(port, {
      id: 2,
      kind: 'read',
      opId: 'during-batch',
      query: 'query Read { read }',
    });
    finishBatch();
    await read;
    expect(order).toEqual(['facts', 'read']);
    await new Promise<void>((resolve) => setImmediate(resolve));
    expect(writeAttachmentFacts).toHaveBeenCalledTimes(1);
    expect(quiet.armed()).toBe(1);
    quiet.elapse();
    await vi.waitFor(() => expect(order).toEqual(['facts', 'read', 'facts']));
  });

  it('stops the attachment fact batches for this engine when one fails', async () => {
    const writeAttachmentFacts = vi
      .fn()
      .mockRejectedValue(new Error('cache turso database error'));
    const checkpointIfDue = vi
      .fn()
      .mockResolvedValue({ ran: false, walFrames: 4, backfilledFrames: 0 });
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi
        .fn()
        .mockResolvedValue({ writeAttachmentFacts, checkpointIfDue }),
    });
    const record = vi.fn();
    const quiet = quietTimer();
    const core = new CacheWorkerCore({
      telemetry: { record, flush: vi.fn() },
      afterArrivedMessages: (resume) => queueMicrotask(resume),
      afterQuiet: quiet.afterQuiet,
    });
    await core.handleRequest(
      { postMessage: vi.fn() },
      { id: 1, kind: 'init', scope: 'scope-1' }
    );
    await new Promise<void>((resolve) => setImmediate(resolve));
    quiet.elapse();
    await vi.waitFor(() =>
      expect(record).toHaveBeenCalledWith(
        expect.objectContaining({
          name: 'graphql_cache.attachment_facts',
          outcome: 'error',
        })
      )
    );
    await new Promise<void>((resolve) => setImmediate(resolve));
    quiet.elapse();
    await vi.waitFor(() => expect(checkpointIfDue).toHaveBeenCalledTimes(1));
    expect(writeAttachmentFacts).toHaveBeenCalledTimes(1);
  });

  it('cancels a pending WAL checkpoint on drain and waits for a running one', async () => {
    let finishCheckpoint!: () => void;
    const checkpointIfDue = vi.fn(
      () =>
        new Promise<{
          ran: boolean;
          walFrames: number;
          backfilledFrames: number;
        }>((resolve) => {
          finishCheckpoint = () =>
            resolve({ ran: true, walFrames: 500, backfilledFrames: 500 });
        })
    );
    const close = vi.fn().mockResolvedValue(undefined);
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockResolvedValue({ checkpointIfDue, close }),
    });
    const quiet = quietTimer();
    const pending = new CacheWorkerCore({
      afterArrivedMessages: (resume) => queueMicrotask(resume),
      afterQuiet: quiet.afterQuiet,
    });
    await pending.handleRequest(
      { postMessage: vi.fn() },
      { id: 1, kind: 'init', scope: 'scope-1' }
    );
    await new Promise<void>((resolve) => setImmediate(resolve));
    expect(quiet.armed()).toBe(1);
    await pending.drain();
    await new Promise<void>((resolve) => setImmediate(resolve));
    expect(quiet.armed()).toBe(0);
    expect(checkpointIfDue).not.toHaveBeenCalled();

    const core = new CacheWorkerCore({
      afterArrivedMessages: (resume) => queueMicrotask(resume),
      afterQuiet: quiet.afterQuiet,
    });
    await core.handleRequest(
      { postMessage: vi.fn() },
      { id: 1, kind: 'init', scope: 'scope-1' }
    );
    await new Promise<void>((resolve) => setImmediate(resolve));
    expect(quiet.armed()).toBe(1);
    quiet.elapse();
    await vi.waitFor(() => expect(checkpointIfDue).toHaveBeenCalledTimes(1));
    let drained = false;
    const drain = core.drain().then(() => {
      drained = true;
    });
    await new Promise<void>((resolve) => setImmediate(resolve));
    expect(drained).toBe(false);
    expect(close).toHaveBeenCalledTimes(1);
    finishCheckpoint();
    await drain;
    expect(close).toHaveBeenCalledTimes(2);
  });

  it('reports an open that gave up on busy database files', async () => {
    const busyError = Object.assign(
      new Error('OPFS sync handle open failed (NoModificationAllowedError)'),
      { cacheStorageBusy: true as const }
    );
    loadCacheWasmMock.mockResolvedValue({
      openCache: vi.fn().mockRejectedValue(busyError),
    });
    const onStorageBusy = vi.fn();
    const onStorageResetRequired = vi.fn();
    const messages: unknown[] = [];
    const core = new CacheWorkerCore({ onStorageBusy, onStorageResetRequired });

    await core.handleRequest(
      {
        postMessage: (message: unknown) =>
          messages.push(withoutAuthorityEnvelope(message)),
      },
      { id: 1, kind: 'init', scope: 'scope-1' }
    );

    expect(onStorageBusy).toHaveBeenCalledOnce();
    expect(onStorageResetRequired).not.toHaveBeenCalled();
    expect(messages).toEqual([
      {
        id: 1,
        ok: false,
        error: 'OPFS sync handle open failed (NoModificationAllowedError)',
      },
    ]);
  });

  describe('a hydrate in two halves', () => {
    const written = {
      revision: INITIAL_CACHE_REVISION,
      changed: [],
      affectedOps: [],
      reset: false,
    };

    /** An engine whose first prepare waits until `release` is called. */
    function splitEngine(order: string[]) {
      const prepareStarted = Promise.withResolvers<void>();
      const releasePrepare = Promise.withResolvers<void>();
      let prepares = 0;
      const engine = {
        prepareHydrate: vi.fn(async (query: string) => {
          prepares += 1;
          order.push(`prepare:${query}`);
          if (prepares === 1) {
            prepareStarted.resolve();
            await releasePrepare.promise;
          }
        }),
        commitHydrate: vi.fn(async () => {
          order.push('commit');
          return { ...written, data: null };
        }),
        hydrateQuery: vi.fn(async () => {
          order.push('hydrateQuery');
          return { ...written, data: null };
        }),
        readQuery: vi.fn(async (opId: string | undefined) => {
          order.push(`read:${opId}`);
          if (opId === 'client:fails') throw new Error('read failed');
          return { kind: 'miss' as const };
        }),
        entityFilter: vi.fn(async () => {
          order.push('entity-filter');
          return {
            kind: 'incomplete' as const,
            revision: INITIAL_CACHE_REVISION,
          };
        }),
        writeQuery: vi.fn(async () => {
          order.push('write');
          return written;
        }),
        invalidateKeys: vi.fn(async () => {
          order.push('invalidate');
          return written;
        }),
        readRecordsByKeys: vi.fn(
          async (_document: string, _fragment: string, keys: string[]) => {
            order.push(`rows:${keys[0]}`);
            return { revision: INITIAL_CACHE_REVISION, records: [] };
          }
        ),
        teardownOperation: vi.fn(async () => {
          order.push('teardown');
        }),
      };
      return {
        engine,
        prepareStarted: prepareStarted.promise,
        release: () => releasePrepare.resolve(),
      };
    }

    async function start(engine: object) {
      loadCacheWasmMock.mockResolvedValue({
        openCache: vi.fn().mockResolvedValue(engine),
      });
      const messages: { id: number; ok: boolean }[] = [];
      const port = {
        postMessage: (message: { id: number; ok: boolean }) =>
          messages.push(message),
      };
      const core = new CacheWorkerCore();
      await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });
      return { core, port, messages };
    }

    const hydrate = (id: number, query: string): CacheRequest => ({
      generation: TEST_AUTHORITY_GENERATION,
      id,
      kind: 'hydrate',
      query,
      data: { backfill: true },
    });
    const read = (id: number, opId: string): CacheRequest => ({
      id,
      kind: 'read',
      opId,
      query: `query Q${id} { q }`,
      priority: 'user-visible',
    });

    it('runs the reads sent while a hydrate reads before its write, and nothing else', async () => {
      const order: string[] = [];
      const { engine, prepareStarted, release } = splitEngine(order);
      const { core, port, messages } = await start(engine);

      const sent = [core.handleRequest(port, hydrate(2, 'first'))];
      await prepareStarted;
      sent.push(
        core.handleRequest(port, {
          generation: TEST_AUTHORITY_GENERATION,
          id: 3,
          kind: 'write',
          query: 'query Current { current }',
          data: { current: true },
        }),
        core.handleRequest(port, hydrate(4, 'second')),
        core.handleRequest(port, read(5, 'client:visible')),
        core.handleRequest(port, {
          id: 6,
          kind: 'entity-filter',
          request: {
            filters: {},
            sortMethod: 'UPDATED_AT',
            sortDirection: 'DESC',
            limit: 20,
          },
        })
      );
      release();
      await Promise.all(sent);

      // The queued write and the next hydrate keep their places behind it.
      expect(order).toEqual([
        'prepare:first',
        'read:client:visible',
        'entity-filter',
        'commit',
        'write',
        'prepare:second',
        'commit',
      ]);
      expect(engine.hydrateQuery).not.toHaveBeenCalled();
      expect(messages.filter((message) => !message.ok)).toEqual([]);
    });

    it("lets no request that writes, and no read behind a fence or its operation's teardown, run between", async () => {
      const order: string[] = [];
      const { engine, prepareStarted, release } = splitEngine(order);
      const { core, port } = await start(engine);

      const sent = [core.handleRequest(port, hydrate(2, 'first'))];
      await prepareStarted;
      sent.push(
        core.handleRequest(port, {
          generation: TEST_AUTHORITY_GENERATION,
          id: 3,
          kind: 'invalidate',
          keys: ['Document:1'],
        }),
        core.handleRequest(port, read(4, 'client:after-invalidate'))
      );
      release();
      await Promise.all(sent);
      expect(order).toEqual([
        'prepare:first',
        'commit',
        'invalidate',
        'read:client:after-invalidate',
      ]);

      order.length = 0;
      const fenced = splitEngine(order);
      const second = await start(fenced.engine);
      const sentAgain = [
        second.core.handleRequest(second.port, hydrate(2, 'first')),
      ];
      await fenced.prepareStarted;
      sentAgain.push(
        second.core.handleRequest(second.port, read(5, 'client:before')),
        second.core.handleRequest(second.port, {
          id: 3,
          kind: 'teardown',
          opId: 'client:gone',
        }),
        second.core.handleRequest(second.port, read(4, 'client:gone'))
      );
      fenced.release();
      await Promise.all(sentAgain);
      expect(order).toEqual([
        'prepare:first',
        'read:client:before',
        'commit',
        'teardown',
        'read:client:gone',
      ]);
    });

    it("runs reads queued past another operation's teardown, which a write behind it does not hurry", async () => {
      const order: string[] = [];
      const { engine, prepareStarted, release } = splitEngine(order);
      const { core, port } = await start(engine);

      const sent = [core.handleRequest(port, hydrate(2, 'first'))];
      await prepareStarted;
      sent.push(
        core.handleRequest(port, {
          id: 3,
          kind: 'teardown',
          opId: 'client:gone',
        }),
        // It waits for the hydrate's write, so it lends the teardown nothing.
        core.handleRequest(port, {
          generation: TEST_AUTHORITY_GENERATION,
          id: 4,
          kind: 'write',
          query: 'query Gone { gone }',
          data: { gone: true },
          registration: { opId: 'client:gone' },
        }),
        core.handleRequest(port, read(5, 'client:other'))
      );
      release();
      await Promise.all(sent);
      expect(order).toEqual([
        'prepare:first',
        'read:client:other',
        'commit',
        'teardown',
        'write',
      ]);
    });

    it("runs reads ahead of another operation's teardown, which a remount behind it does not hurry", async () => {
      const order: string[] = [];
      const { engine, prepareStarted, release } = splitEngine(order);
      const { core, port } = await start(engine);

      const sent = [core.handleRequest(port, hydrate(2, 'first'))];
      await prepareStarted;
      sent.push(
        core.handleRequest(port, {
          id: 3,
          kind: 'read',
          opId: 'client:other',
          query: 'query Other { other }',
        }),
        core.handleRequest(port, {
          id: 4,
          kind: 'teardown',
          opId: 'client:gone',
        }),
        // Visible, and waiting for the teardown, which can't run before the
        // commit.
        core.handleRequest(port, read(5, 'client:gone'))
      );
      release();
      await Promise.all(sent);
      expect(order).toEqual([
        'prepare:first',
        'read:client:other',
        'commit',
        'teardown',
        'read:client:gone',
      ]);
    });

    it('runs a typed search sent during a hydrate past a teardown, but behind an invalidation queued before it', async () => {
      const order: string[] = [];
      const { engine, prepareStarted, release } = splitEngine(order);
      const { core, port } = await start(engine);

      const sent = [core.handleRequest(port, hydrate(2, 'first'))];
      await prepareStarted;
      sent.push(
        core.handleRequest(port, {
          id: 3,
          kind: 'teardown',
          opId: 'client:gone',
        }),
        core.handleRequest(port, {
          generation: TEST_AUTHORITY_GENERATION,
          id: 4,
          kind: 'invalidate',
          keys: ['Document:1'],
        }),
        core.handleRequest(port, {
          id: 5,
          kind: 'read-records-by-keys',
          document: 'fragment Item on GraphqlSoupDocument { id }',
          fragmentName: 'Item',
          keys: ['GraphqlSoupDocument:typed'],
          priority: 'typed-search',
        })
      );
      release();
      await Promise.all(sent);
      expect(order).toEqual([
        'prepare:first',
        'commit',
        'invalidate',
        'rows:GraphqlSoupDocument:typed',
        'teardown',
      ]);
    });

    it("runs a read queued past another operation's teardown during a hydrate", async () => {
      const order: string[] = [];
      const { engine, prepareStarted, release } = splitEngine(order);
      const { core, port } = await start(engine);

      const sent = [core.handleRequest(port, hydrate(2, 'first'))];
      await prepareStarted;
      sent.push(
        core.handleRequest(port, {
          id: 3,
          kind: 'teardown',
          opId: 'client:gone',
        }),
        core.handleRequest(port, {
          id: 4,
          kind: 'read',
          opId: 'client:other',
          query: 'query Other { other }',
        })
      );
      release();
      await Promise.all(sent);
      expect(order).toEqual([
        'prepare:first',
        'read:client:other',
        'commit',
        'teardown',
      ]);
    });

    it("doesn't let a remount hurry its operation's older read during a hydrate", async () => {
      const order: string[] = [];
      const { engine, prepareStarted, release } = splitEngine(order);
      const { core, port } = await start(engine);

      const sent = [core.handleRequest(port, hydrate(2, 'first'))];
      await prepareStarted;
      sent.push(
        core.handleRequest(port, {
          id: 3,
          kind: 'read',
          opId: 'client:x',
          query: 'query X { x }',
        }),
        core.handleRequest(port, read(4, 'client:y')),
        core.handleRequest(port, {
          id: 5,
          kind: 'teardown',
          opId: 'client:x',
        }),
        // It waits for the teardown, which can't run before the commit, so
        // lending it to the older read would only delay the visible one.
        core.handleRequest(port, read(6, 'client:x'))
      );
      release();
      await Promise.all(sent);
      expect(order).toEqual([
        'prepare:first',
        'read:client:y',
        'read:client:x',
        'commit',
        'teardown',
        'read:client:x',
      ]);
    });

    it('stamps the hydrate notice with its authority after a read between fails', async () => {
      const order: string[] = [];
      const { engine, prepareStarted, release } = splitEngine(order);
      engine.commitHydrate.mockImplementationOnce(async () => {
        order.push('commit');
        return {
          ...written,
          revision: parseCacheRevision('1'),
          revisionAdvanced: true,
          searchChangedBuckets: ['document'],
          data: null,
        };
      });
      const { core, port } = await start(engine);
      const posted: unknown[] = [];
      port.postMessage = (message) => posted.push(message);
      core.addPort(port);

      const sent = [core.handleRequest(port, hydrate(2, 'first'))];
      await prepareStarted;
      sent.push(core.handleRequest(port, read(3, 'client:fails')));
      release();
      await Promise.all(sent);

      expect(order).toEqual(['prepare:first', 'read:client:fails', 'commit']);
      expect(posted).toContainEqual({
        authorityGeneration: TEST_AUTHORITY_GENERATION,
        kind: 'cache-hydrated',
        revision: '1',
        searchChangedBuckets: ['document'],
      });
    });

    it('answers a read that fails between the halves and still writes the hydrate', async () => {
      const order: string[] = [];
      const { engine, prepareStarted, release } = splitEngine(order);
      const { core, port, messages } = await start(engine);

      const sent = [core.handleRequest(port, hydrate(2, 'first'))];
      await prepareStarted;
      sent.push(
        core.handleRequest(port, read(3, 'client:fails')),
        core.handleRequest(port, read(4, 'client:next'))
      );
      release();
      await Promise.all(sent);

      expect(order).toEqual([
        'prepare:first',
        'read:client:fails',
        'read:client:next',
        'commit',
      ]);
      expect(
        messages.map(({ id, ok }) => ({ id, ok })).filter(({ id }) => id > 1)
      ).toEqual([
        { id: 3, ok: false },
        { id: 4, ok: true },
        { id: 2, ok: true },
      ]);
    });

    it('reports a slow read that runs between the halves as that read', async () => {
      let monotonicNow = 0;
      const { engine, prepareStarted, release } = splitEngine([]);
      loadCacheWasmMock.mockResolvedValue({
        openCache: vi.fn().mockResolvedValue({
          ...engine,
          readQuery: vi.fn(async (opId: string | undefined) => {
            monotonicNow += 1_200;
            if (opId === 'client:fails') throw new Error('read failed');
            return { kind: 'miss' as const };
          }),
        }),
      });
      const observations: Array<Record<string, unknown>> = [];
      const core = new CacheWorkerCore({
        monotonicNow: () => monotonicNow,
        telemetry: {
          record: (observation) => observations.push(observation),
          flush: vi.fn(),
        },
      });
      const port = { postMessage: vi.fn() };
      await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });

      const sent = [core.handleRequest(port, hydrate(2, 'first'))];
      await prepareStarted;
      monotonicNow = 100;
      sent.push(
        core.handleRequest(port, read(3, 'client:fails')),
        core.handleRequest(port, read(4, 'client:next'))
      );
      monotonicNow = 300;
      release();
      await Promise.all(sent);

      expect(
        observations.filter(
          (observation) =>
            observation.name === 'graphql_cache.slow_request' &&
            observation.requestKind === 'read'
        )
      ).toEqual([
        expect.objectContaining({
          outcome: 'error',
          queueWaitMs: 200,
          durationMs: 1_200,
          queueDepth: 1,
        }),
        expect.objectContaining({
          outcome: 'success',
          queueWaitMs: 1_400,
          durationMs: 1_200,
          queueDepth: 0,
        }),
      ]);
    });

    it.each([
      [
        true,
        ['prepare:first', 'stage', 'read:client:visible', 'commit', 'write'],
      ],
      // A failed stage may have marked storage for reset: it fails the
      // hydrate before any read runs between its slices.
      [false, ['prepare:first', 'stage', 'read:client:visible', 'write']],
    ])(
      'runs the reads sent while a hydrate stages its write before the write (staged: %s)',
      async (stagedOk, expected) => {
        const order: string[] = [];
        const { engine, release } = splitEngine(order);
        const stageStarted = Promise.withResolvers<void>();
        const releaseStage = Promise.withResolvers<void>();
        const staged = {
          ...engine,
          stageWrite: vi.fn(async () => {
            order.push('stage');
            stageStarted.resolve();
            await releaseStage.promise;
            if (!stagedOk) throw new Error('stage failed');
          }),
        };
        const { core, port, messages } = await start(staged);
        release();

        const sent = [core.handleRequest(port, hydrate(2, 'first'))];
        await stageStarted.promise;
        sent.push(
          core.handleRequest(port, {
            generation: TEST_AUTHORITY_GENERATION,
            id: 3,
            kind: 'write',
            query: 'query Current { current }',
            data: { current: true },
          }),
          core.handleRequest(port, read(4, 'client:visible'))
        );
        releaseStage.resolve();
        await Promise.all(sent);

        expect(order).toEqual(expected);
        expect(
          messages.filter((message) => !message.ok).map((message) => message.id)
        ).toEqual(stagedOk ? [] : [2]);
      }
    );

    it('runs the reads sent during each projection pass before the next', async () => {
      const order: string[] = [];
      const { engine, release } = splitEngine(order);
      const passes = [
        Promise.withResolvers<void>(),
        Promise.withResolvers<void>(),
      ];
      const passStarted = [
        Promise.withResolvers<void>(),
        Promise.withResolvers<void>(),
      ];
      let pass = 0;
      const stepped = {
        ...engine,
        stepWrite: vi.fn(async () => {
          const current = pass;
          pass += 1;
          if (current >= passes.length) {
            order.push('step:none');
            return false;
          }
          order.push(`step:${current}`);
          passStarted[current]?.resolve();
          await passes[current]?.promise;
          return true;
        }),
        stageWrite: vi.fn(async () => {
          order.push('stage');
        }),
      };
      const { core, port } = await start(stepped);
      release();

      const sent = [core.handleRequest(port, hydrate(2, 'first'))];
      await passStarted[0]?.promise;
      sent.push(core.handleRequest(port, read(3, 'client:visible')));
      passes[0]?.resolve();
      await passStarted[1]?.promise;
      sent.push(core.handleRequest(port, read(4, 'client:visible')));
      passes[1]?.resolve();
      await Promise.all(sent);

      expect(order).toEqual([
        'prepare:first',
        'step:0',
        'read:client:visible',
        'step:1',
        'read:client:visible',
        'step:none',
        'stage',
        'commit',
      ]);
    });

    it('writes with hydrateQuery when the engine cannot split a hydrate', async () => {
      const order: string[] = [];
      const { engine } = splitEngine(order);
      const {
        prepareHydrate: _prepare,
        commitHydrate: _commit,
        ...whole
      } = engine;
      const { core, port, messages } = await start(whole);
      await core.handleRequest(port, hydrate(2, 'first'));
      expect(order).toEqual(['hydrateQuery']);
      expect(messages.at(-1)).toMatchObject({ id: 2, ok: true });
    });
  });

  describe('a network write in slices', () => {
    const written = {
      revision: INITIAL_CACHE_REVISION,
      changed: [],
      affectedOps: [],
      reset: false,
    };

    /**
     * An engine that writes in slices, recording each; the first prepare
     * waits until `release` is called, and `stage` may fail.
     */
    function slicedEngine(order: string[], stageFails = false) {
      const prepareStarted = Promise.withResolvers<void>();
      const releasePrepare = Promise.withResolvers<void>();
      let prepares = 0;
      let steps = 0;
      const engine = {
        prepareWrite: vi.fn(async (_context: unknown, query: string) => {
          prepares += 1;
          steps = 0;
          order.push(`prepare:${query}`);
          if (prepares === 1) {
            prepareStarted.resolve();
            await releasePrepare.promise;
          }
        }),
        stepWrite: vi.fn(async () => {
          if (steps === 2) return false;
          steps += 1;
          order.push(`step:${steps}`);
          return true;
        }),
        stageWrite: vi.fn(async () => {
          order.push('stage');
          if (stageFails) throw new Error('stage failed');
        }),
        commitWrite: vi.fn(async () => {
          order.push('commit');
          return written;
        }),
        writeQuery: vi.fn(async () => {
          order.push('writeQuery');
          return written;
        }),
        readQuery: vi.fn(async (opId: string | undefined) => {
          order.push(`read:${opId}`);
          return { kind: 'miss' as const };
        }),
        readRecordsByKeys: vi.fn(
          async (_document: string, _fragment: string, keys: string[]) => {
            order.push(`rows:${keys[0]}`);
            return { revision: INITIAL_CACHE_REVISION, records: [] };
          }
        ),
        enqueueOptimisticMutation: vi.fn(async () => {
          order.push('local-change');
          return {
            ...written,
            revalidations: [],
            transactionId: '1',
            upsertKind: { kind: 'inserted' },
            initialClaim: { kind: 'not-runnable' },
          };
        }),
        commitOptimisticWrite: vi.fn(async () => {
          order.push('commit-optimistic');
          return { ...written, kind: 'committed' };
        }),
        deferOptimisticWrite: vi.fn(async () => {
          order.push('defer');
          return { kind: 'deferred' };
        }),
      };
      return {
        engine,
        prepareStarted: prepareStarted.promise,
        release: () => releasePrepare.resolve(),
      };
    }

    async function start(engine: object) {
      loadCacheWasmMock.mockResolvedValue({
        openCache: vi.fn().mockResolvedValue(engine),
      });
      const messages: { id: number; ok: boolean }[] = [];
      const port = {
        postMessage: (message: { id: number; ok: boolean }) =>
          messages.push(message),
      };
      const core = new CacheWorkerCore();
      await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });
      return { core, port, messages };
    }

    const write = (
      id: number,
      query: string,
      opId?: string
    ): Extract<CacheRequest, { kind: 'write' }> => ({
      generation: TEST_AUTHORITY_GENERATION,
      id,
      kind: 'write',
      query,
      data: { current: true },
      ...(opId === undefined
        ? {}
        : { originOpId: opId, registration: { opId } }),
    });
    const read = (id: number, opId: string, visible = false): CacheRequest => ({
      id,
      kind: 'read',
      opId,
      query: `query Q${id} { q }`,
      ...(visible ? { priority: 'user-visible' as const } : {}),
    });
    const typedRows = (id: number, key: string): CacheRequest => ({
      id,
      kind: 'read-records-by-keys',
      document: 'fragment Item on GraphqlSoupDocument { id }',
      fragmentName: 'Item',
      keys: [`GraphqlSoupDocument:${key}`],
      priority: 'typed-search',
    });
    const optimisticCommit = (id: number): CacheRequest => ({
      generation: TEST_AUTHORITY_GENERATION,
      id,
      kind: 'commit-optimistic-write',
      transactionId: '1',
      leaseOwner: 'runner',
      leaseGeneration: '1',
      query: 'mutation Update { update }',
      data: { update: true },
    });
    const localChange = (id: number): CacheRequest => enqueueFor(id);
    const enqueueFor = (
      id: number
    ): Extract<CacheRequest, { kind: 'enqueue-optimistic-mutation' }> => ({
      generation: TEST_AUTHORITY_GENERATION,
      id,
      kind: 'enqueue-optimistic-mutation',
      uuid: `00000000-0000-4000-8000-${String(id).padStart(12, '0')}`,
      query: 'mutation M { m }',
      data: { m: true },
      createdAtMs: id,
      owner: 'runner',
      nowMs: id,
      leaseExpiresAtMs: id + 1_000,
    });

    it("answers reads between its slices, but not its own operation's, which wait for the commit and lend it their priority", async () => {
      const order: string[] = [];
      const { engine, prepareStarted, release } = slicedEngine(order);
      const { core, port, messages } = await start(engine);

      const sent = [core.handleRequest(port, write(2, 'first', 'client:own'))];
      await prepareStarted;
      sent.push(
        core.handleRequest(port, read(3, 'client:own', true)),
        core.handleRequest(port, read(4, 'client:other')),
        core.handleRequest(port, typedRows(5, 'typed')),
        core.handleRequest(port, write(6, 'second'))
      );
      release();
      await Promise.all(sent);

      expect(order).toEqual([
        'prepare:first',
        'rows:GraphqlSoupDocument:typed',
        'step:1',
        'step:2',
        'stage',
        'commit',
        // The read of the write's own operation sees its answer, and lends
        // the write its priority over the plain read, as it would have were
        // the write still queued; the next write keeps its place behind.
        'read:client:own',
        'read:client:other',
        'prepare:second',
        'step:1',
        'step:2',
        'stage',
        'commit',
      ]);
      expect(engine.writeQuery).not.toHaveBeenCalled();
      expect(messages.filter((message) => !message.ok)).toEqual([]);
    });

    it('runs typed searches and reads ahead of queued network writes, and a local change ahead of them all', async () => {
      const order: string[] = [];
      const { engine, prepareStarted, release } = slicedEngine(order);
      const { core, port } = await start(engine);

      // The first write holds the engine while the rest queue.
      const sent = [core.handleRequest(port, write(2, 'first'))];
      await prepareStarted;
      sent.push(
        core.handleRequest(port, write(3, 'queued')),
        core.handleRequest(port, read(4, 'client:plain')),
        core.handleRequest(port, read(5, 'client:visible', true)),
        core.handleRequest(port, typedRows(6, 'typed')),
        core.handleRequest(port, localChange(7)),
        core.handleRequest(port, typedRows(8, 'after-local-change'))
      );
      release();
      await Promise.all(sent);

      expect(order).toEqual([
        'prepare:first',
        // A local change ranks above every read, and the reads wait for it:
        // none runs between the slices.
        'step:1',
        'step:2',
        'stage',
        'commit',
        'local-change',
        'rows:GraphqlSoupDocument:typed',
        'read:client:visible',
        'read:client:plain',
        // A typed search's rows queued behind a local change rank as a read.
        'rows:GraphqlSoupDocument:after-local-change',
        'prepare:queued',
        'step:1',
        'step:2',
        'stage',
        'commit',
      ]);
    });

    it('pulls a network write ahead of reads for the local change queued behind it', async () => {
      const order: string[] = [];
      const { engine } = slicedEngine(order);
      const blocker = Promise.withResolvers<void>();
      const blockerStarted = Promise.withResolvers<void>();
      const { prepareWrite: _p, commitWrite: _c, ...whole } = engine;
      const { core, port } = await start({
        ...whole,
        readQuery: async (opId: string | undefined) => {
          if (opId === 'client:blocker') {
            blockerStarted.resolve();
            await blocker.promise;
          }
          return await engine.readQuery(opId);
        },
      });

      const sent = [core.handleRequest(port, read(2, 'client:blocker'))];
      await blockerStarted.promise;
      sent.push(
        core.handleRequest(port, write(3, 'queued')),
        core.handleRequest(port, {
          generation: TEST_AUTHORITY_GENERATION,
          id: 4,
          kind: 'commit-optimistic-write',
          transactionId: '1',
          leaseOwner: 'runner',
          leaseGeneration: '1',
          query: 'mutation Update { update }',
          data: { update: true },
        }),
        core.handleRequest(port, read(5, 'client:visible', true))
      );
      blocker.resolve();
      await Promise.all(sent);

      // The commit keeps its place behind the network write, and lends it
      // its priority over the read.
      expect(order).toEqual([
        'read:client:blocker',
        'writeQuery',
        'commit-optimistic',
        'read:client:visible',
      ]);
    });

    it('answers no read between its slices ahead of a local change queued meanwhile', async () => {
      const order: string[] = [];
      const { engine, prepareStarted, release } = slicedEngine(order);
      const { core, port } = await start(engine);

      const sent = [core.handleRequest(port, write(2, 'first'))];
      await prepareStarted;
      sent.push(
        core.handleRequest(port, optimisticCommit(3)),
        core.handleRequest(port, read(4, 'client:visible', true)),
        core.handleRequest(port, typedRows(5, 'typed'))
      );
      release();
      await Promise.all(sent);

      // The commit can't run before the write's, and every read waits for it.
      expect(order).toEqual([
        'prepare:first',
        'step:1',
        'step:2',
        'stage',
        'commit',
        'commit-optimistic',
        'read:client:visible',
        // A typed search's rows queued behind a local change rank as a read.
        'rows:GraphqlSoupDocument:typed',
      ]);
    });

    it('runs a local change queued past a teardown ahead of a typed search sent after it', async () => {
      const order: string[] = [];
      const { engine, prepareStarted, release } = slicedEngine(order);
      const { core, port } = await start({
        ...engine,
        teardownOperation: async () => {
          order.push('teardown');
        },
      });

      const sent = [core.handleRequest(port, write(2, 'first'))];
      await prepareStarted;
      sent.push(
        core.handleRequest(port, { id: 3, kind: 'teardown', opId: 'client:y' }),
        core.handleRequest(port, optimisticCommit(4)),
        core.handleRequest(port, typedRows(5, 'typed'))
      );
      release();
      await Promise.all(sent);

      expect(order).toEqual([
        'prepare:first',
        'step:1',
        'step:2',
        'stage',
        'commit',
        'commit-optimistic',
        // Rows asked for behind a local change rank as a read.
        'teardown',
        'rows:GraphqlSoupDocument:typed',
      ]);
    });

    it("holds reads between its slices behind a local change waiting for another operation's teardown", async () => {
      const order: string[] = [];
      const { engine, prepareStarted, release } = slicedEngine(order);
      const { core, port } = await start({
        ...engine,
        teardownOperation: async () => {
          order.push('teardown');
        },
      });

      const sent = [core.handleRequest(port, write(2, 'first'))];
      await prepareStarted;
      sent.push(
        core.handleRequest(port, { id: 3, kind: 'teardown', opId: 'client:y' }),
        core.handleRequest(port, { ...enqueueFor(4), originOpId: 'client:y' }),
        core.handleRequest(port, read(5, 'client:z', true))
      );
      release();
      await Promise.all(sent);

      expect(order).toEqual([
        'prepare:first',
        'step:1',
        'step:2',
        'stage',
        'commit',
        'teardown',
        'local-change',
        'read:client:z',
      ]);
    });

    it('answers a read between its slices only when the queue ranks it ahead of every request that writes', async () => {
      const order: string[] = [];
      const { engine, prepareStarted, release } = slicedEngine(order);
      const { core, port } = await start(engine);
      const defer = (id: number): CacheRequest => ({
        generation: TEST_AUTHORITY_GENERATION,
        id,
        kind: 'defer-optimistic-write',
        transactionId: '1',
        leaseOwner: 'runner',
        leaseGeneration: '1',
        nextAttemptAtMs: 100,
        error: 'failed',
      });

      const sent = [core.handleRequest(port, write(2, 'first'))];
      await prepareStarted;
      // Of equal priority, the earlier runs first: the read ahead of the
      // deferral, but not the one behind it.
      sent.push(
        core.handleRequest(port, read(3, 'client:ahead')),
        core.handleRequest(port, defer(4)),
        core.handleRequest(port, read(5, 'client:behind'))
      );
      release();
      await Promise.all(sent);

      expect(order).toEqual([
        'prepare:first',
        'read:client:ahead',
        'step:1',
        'step:2',
        'stage',
        'commit',
        'defer',
        'read:client:behind',
      ]);
    });

    it('takes its next slice once the reads between two ran for 50 ms', async () => {
      let monotonicNow = 0;
      const order: string[] = [];
      const { engine, prepareStarted, release } = slicedEngine(order);
      const reads = engine.readQuery.getMockImplementation();
      engine.readQuery.mockImplementation(async (opId: string | undefined) => {
        monotonicNow += 30;
        return await reads!(opId);
      });
      loadCacheWasmMock.mockResolvedValue({
        openCache: vi.fn().mockResolvedValue(engine),
      });
      const core = new CacheWorkerCore({ monotonicNow: () => monotonicNow });
      const port = { postMessage: vi.fn() };
      await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });

      const sent = [core.handleRequest(port, write(2, 'first'))];
      await prepareStarted;
      sent.push(
        core.handleRequest(port, read(3, 'client:a')),
        core.handleRequest(port, read(4, 'client:b')),
        core.handleRequest(port, read(5, 'client:c'))
      );
      release();
      await Promise.all(sent);

      expect(order).toEqual([
        'prepare:first',
        'read:client:a',
        'read:client:b',
        'step:1',
        'read:client:c',
        'step:2',
        'stage',
        'commit',
      ]);
    });

    it('fails the write on a failed slice before any read runs, and writes nothing', async () => {
      const order: string[] = [];
      const { engine, prepareStarted, release } = slicedEngine(order, true);
      const { core, port, messages } = await start(engine);

      const sent = [core.handleRequest(port, write(2, 'first'))];
      await prepareStarted;
      release();
      await vi.waitFor(() => expect(order).toContain('step:2'));
      sent.push(core.handleRequest(port, read(3, 'client:visible', true)));
      await Promise.all(sent);

      expect(order).toEqual([
        'prepare:first',
        'step:1',
        'step:2',
        'stage',
        'read:client:visible',
      ]);
      expect(engine.commitWrite).not.toHaveBeenCalled();
      expect(
        messages.filter((message) => !message.ok).map((message) => message.id)
      ).toEqual([2]);
    });

    it('writes with writeQuery when the engine cannot split a write', async () => {
      const order: string[] = [];
      const { engine } = slicedEngine(order);
      const { prepareWrite: _p, commitWrite: _c, ...whole } = engine;
      const { core, port } = await start(whole);
      await core.handleRequest(port, write(2, 'first', 'client:own'));
      expect(order).toEqual(['writeQuery']);
      expect(engine.writeQuery).toHaveBeenCalledWith(
        { originOpId: 'client:own', registration: { opId: 'client:own' } },
        'first',
        undefined,
        undefined,
        { current: true },
        undefined
      );
    });

    it('reports where a slow sliced write spent its time', async () => {
      let monotonicNow = 0;
      const order: string[] = [];
      const { engine } = slicedEngine(order);
      const steps = engine.stepWrite.getMockImplementation();
      engine.prepareWrite.mockImplementation(async () => {
        monotonicNow += 100;
      });
      engine.stepWrite.mockImplementation(async () => {
        const ran = await steps?.();
        if (ran) monotonicNow += order.length === 1 ? 300 : 200;
        return ran ?? false;
      });
      engine.stageWrite.mockImplementation(async () => {
        order.push('stage');
        monotonicNow += 250;
      });
      engine.commitWrite.mockImplementation(async () => {
        monotonicNow += 400;
        return written;
      });
      loadCacheWasmMock.mockResolvedValue({
        openCache: vi.fn().mockResolvedValue(engine),
      });
      const observations: Array<Record<string, unknown>> = [];
      const core = new CacheWorkerCore({
        monotonicNow: () => monotonicNow,
        telemetry: {
          record: (observation) => observations.push(observation),
          flush: vi.fn(),
        },
      });
      const port = { postMessage: vi.fn() };
      await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });
      // The core sends the engine a copy of a request with variables.
      await core.handleRequest(port, { ...write(2, 'first'), variables: {} });

      expect(
        observations.filter(
          (observation) => observation.name === 'graphql_cache.slow_request'
        )
      ).toEqual([
        expect.objectContaining({
          requestKind: 'write',
          durationMs: 1_250,
          prepareMs: 100,
          slices: 3,
          longestSliceMs: 300,
          writeCommitMs: 400,
          readsBetweenMs: 0,
        }),
      ]);
    });
  });

  describe('streamed sync', () => {
    const args = {
      url: 'https://api.example.test/items/soup/graphql/stream',
      headers: {},
      pass: 'first' as const,
      queries: {},
    };
    const result = {
      reason: 'complete',
      durationMs: 1,
      bytes: 3,
      lanes: [{ id: 'tasks', pages: 1, items: 1, writeMs: 1, done: true }],
    };

    afterEach(() => vi.unstubAllGlobals());

    async function startedCore(engine: Record<string, unknown>) {
      loadCacheWasmMock.mockResolvedValue({
        openCache: vi.fn().mockResolvedValue(engine),
      });
      const messages: unknown[] = [];
      const port = {
        postMessage: (message: unknown) => messages.push(message),
      };
      const core = new CacheWorkerCore();
      core.addPort(port);
      await core.handleRequest(port, { id: 1, kind: 'init', scope: 'scope-1' });
      return { core, port, messages };
    }

    it('writes pages through the engine queue and publishes them like hydration', async () => {
      const engine = {
        syncBegin: vi.fn().mockResolvedValue('{"lanes":[]}'),
        syncFeed: vi.fn().mockResolvedValue(1),
        syncApplyNext: vi.fn().mockResolvedValue({
          kind: 'hydrated',
          lane: 'tasks',
          write: {
            revision: '2',
            revisionAdvanced: true,
            searchChangedBuckets: ['task'],
            changed: [],
            affectedOps: [],
            reset: false,
            revalidations: [],
          },
        }),
        syncFinish: vi.fn().mockResolvedValue({ ok: true, result }),
        syncAbort: vi.fn(),
      };
      vi.stubGlobal(
        'fetch',
        vi.fn(async () => new Response('{}\n'))
      );
      const { core, port, messages } = await startedCore(engine);

      await core.handleRequest(port, { id: 2, kind: 'sync-start', args });

      expect(messages).toContainEqual({
        authorityGeneration: TEST_AUTHORITY_GENERATION,
        kind: 'cache-hydrated',
        revision: '2',
        searchChangedBuckets: ['task'],
      });
      expect(messages).toContainEqual({
        id: 2,
        ok: true,
        result: { ok: true, result },
      });
    });

    it('answers the saved lane state without touching the run', async () => {
      const lanes = [
        {
          id: 'tasks',
          resume: { cursor: 'c1' },
          pages: 1,
          items: 2,
          passStartedAt: '2026-11-02T11:00:00.000Z',
          completedAt: null,
          watermark: null,
        },
      ];
      const engine = {
        ...idleSyncEngine(),
        syncLanes: vi.fn().mockResolvedValue(lanes),
      };
      const { core, port, messages } = await startedCore(engine);

      await core.handleRequest(port, { id: 2, kind: 'sync-lanes' });

      expect(messages).toContainEqual({
        authorityGeneration: TEST_AUTHORITY_GENERATION,
        id: 2,
        ok: true,
        result: lanes,
      });
      expect(engine.syncBegin).not.toHaveBeenCalled();
      expect(engine.syncAbort).not.toHaveBeenCalled();
    });

    const aborted = {
      id: 2,
      ok: true,
      result: {
        ok: false,
        failure: { kind: 'aborted' },
        partial: { ...result, reason: 'maxPages' },
      },
    };

    /** A stream request that stays open until it is aborted. */
    function stubHangingFetch(): Promise<void> {
      let fetched!: () => void;
      const fetchedOnce = new Promise<void>((resolve) => {
        fetched = resolve;
      });
      vi.stubGlobal(
        'fetch',
        vi.fn((_url: unknown, init: RequestInit) => {
          fetched();
          return new Promise((_resolve, reject) =>
            init.signal?.addEventListener('abort', () =>
              reject(new DOMException('aborted', 'AbortError'))
            )
          );
        })
      );
      return fetchedOnce;
    }

    function idleSyncEngine() {
      return {
        syncBegin: vi.fn().mockResolvedValue('{"lanes":[]}'),
        syncFeed: vi.fn(),
        syncApplyNext: vi.fn(),
        syncFinish: vi.fn(),
        syncAbort: vi.fn().mockResolvedValue({ ...result, reason: 'maxPages' }),
      };
    }

    it('ends a run the runtime aborts before the drain, replying before the engine closes', async () => {
      let messages: unknown[] = [];
      // The run's reply must reach the tab before the engine goes away.
      const close = vi.fn(async () => {
        expect(messages).toContainEqual(aborted);
      });
      const started = await startedCore({ ...idleSyncEngine(), close });
      messages = started.messages;
      const { core, port } = started;
      const fetched = stubHangingFetch();

      const run = core.handleRequest(port, { id: 2, kind: 'sync-start', args });
      await fetched;
      // As the runtime does on drain-engine.
      core.abortSync();
      await core.drain();
      await run;

      expect(close).toHaveBeenCalledOnce();
    });

    it('aborts a run when the cache is cleared', async () => {
      const engine = {
        ...idleSyncEngine(),
        clear: vi.fn().mockResolvedValue({ revision: '1' }),
      };
      const { core, port, messages } = await startedCore(engine);
      const fetched = stubHangingFetch();

      const run = core.handleRequest(port, { id: 2, kind: 'sync-start', args });
      await fetched;
      await core.handleRequest(port, { id: 3, kind: 'clear' });
      await run;

      expect(messages).toContainEqual(aborted);
      expect(engine.syncAbort).toHaveBeenCalledOnce();
    });

    it('aborts a run when a permission transition retires the generation', async () => {
      const next = '00000000-0000-4000-8000-000000000099';
      const engine = {
        ...idleSyncEngine(),
        transitionAuthority: vi.fn(async (identity: string) => ({
          authority: { ...testAuthority(identity), generation: next },
          revision: '1',
          changed: true,
          affectedOps: [],
        })),
      };
      const { core, port, messages } = await startedCore(engine);
      const fetched = stubHangingFetch();

      const run = core.handleRequest(port, { id: 2, kind: 'sync-start', args });
      await fetched;
      await core.handleRequest(port, {
        id: 3,
        kind: 'transition-authority',
        identity: 'scope-1',
        expected: TEST_AUTHORITY_GENERATION,
        policy: 'team:denied',
      });
      await run;

      expect(messages).toContainEqual(aborted);
    });

    it('drops the engine run when the authority cannot be read for a write', async () => {
      let readable = true;
      const engine = {
        ...idleSyncEngine(),
        currentAuthority: async (identity: string) => {
          if (!readable) throw new Error('storage unavailable');
          return testAuthority(identity);
        },
        syncFeed: vi.fn(async () => {
          readable = false;
          return 1;
        }),
      };
      vi.stubGlobal(
        'fetch',
        vi.fn(async () => new Response('{}\n'))
      );
      const { core, port, messages } = await startedCore(engine);

      await core.handleRequest(port, { id: 2, kind: 'sync-start', args });

      expect(messages).toContainEqual(
        expect.objectContaining({
          id: 2,
          result: expect.objectContaining({
            ok: false,
            failure: { kind: 'write', message: 'storage unavailable' },
          }),
        })
      );
      expect(engine.syncAbort).toHaveBeenCalledOnce();
    });

    it('refreshes every view when a sync write fails in the engine', async () => {
      const engine = {
        ...idleSyncEngine(),
        syncFeed: vi.fn().mockResolvedValue(1),
        // The page was written; saving its lane state failed.
        syncApplyNext: vi.fn().mockRejectedValue(new Error('disk full')),
        currentRevision: vi.fn().mockResolvedValue('7'),
      };
      vi.stubGlobal(
        'fetch',
        vi.fn(async () => new Response('{}\n'))
      );
      const { core, port, messages } = await startedCore(engine);

      await core.handleRequest(port, { id: 2, kind: 'sync-start', args });

      expect(messages).toContainEqual({
        authorityGeneration: TEST_AUTHORITY_GENERATION,
        kind: 'cache-changed',
        revision: '7',
      });
      expect(messages).toContainEqual(
        expect.objectContaining({
          id: 2,
          result: expect.objectContaining({
            failure: { kind: 'write', message: 'disk full' },
          }),
        })
      );
    });
  });
});
