import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { TEST_AUTHORITY_GENERATION, testAuthority } from '../authority-fixture';
import { UNKNOWN_CACHE_GENERATION } from '../generation-mirror';
import type {
  CacheRequest,
  CacheResponseErrorCode,
  WorkerMessage,
  WriteResult,
} from '../protocol';
import {
  INITIAL_CACHE_REVISION,
  isOwnerHandoffBlockedError,
  isWriteNotAdmittedError,
} from '../protocol';
import type { CacheUnavailableReason } from '../telemetry';
import type {
  CacheCoordinatorPageAdapter,
  CacheCoordinatorPageAdapterOptions,
  PageAdapterDisposeOptions,
} from '../worker/coordinator-page-adapter';

const adapterFactory = vi.hoisted(() => vi.fn());

vi.mock('../worker/coordinator-page-adapter', () => ({
  createCacheCoordinatorPageAdapter: adapterFactory,
}));

import {
  CACHE_COORDINATOR_PROTOCOL_VERSION,
  type CacheQueueState,
  type EngineOpenOutcome,
} from '../worker/coordinator-protocol';
import { WorkerRestartedError } from '../worker/effect-worker-transport';
import {
  COORDINATOR_CONNECT_ATTEMPTS,
  COORDINATOR_CONNECT_TIMEOUT_MS,
} from '../worker/startup';
import { CacheHostFailedError, CacheRequestTimeoutError } from './errors';
import { CacheNavigationError } from './navigation-error';
import {
  createWorkerCacheHost,
  PING_TIMEOUT_MS,
  UNANSWERED_AUTHORITY_READS,
} from './worker-host';

const CLIENT_ID = '00000000-0000-4000-8000-000000000007';
const STORAGE_GENERATION = '00000000-0000-7000-8000-000000000001';
const EMPTY_WRITE: WriteResult = {
  revision: INITIAL_CACHE_REVISION,
  revisionAdvanced: false,
  changed: [],
  affectedOps: [],
  reset: false,
};

function responseFor(request: CacheRequest): unknown {
  switch (request.kind) {
    case 'current-authority':
      return testAuthority(request.identity);
    case 'transition-authority':
      return {
        authority: testAuthority(request.identity),
        revision: '0',
        changed: false,
        affectedOps: [],
      };
    case 'current-revision':
      return INITIAL_CACHE_REVISION;
    case 'current-storage-generation':
      return STORAGE_GENERATION;
    case 'read':
      return { kind: 'miss' };
    case 'read-records-by-keys':
      return { revision: INITIAL_CACHE_REVISION, records: [] };
    case 'search':
      return { documents: [], nextCursor: null };
    case 'hydrate':
      return {
        kind: 'data',
        data: { cursor: 'next' },
        revision: INITIAL_CACHE_REVISION,
      };
    case 'write':
    case 'commit-optimistic-write':
    case 'rollback-optimistic-write':
      return EMPTY_WRITE;
    case 'enqueue-optimistic-mutation':
      return {
        ...EMPTY_WRITE,
        transactionId: '1',
        initialClaim: { kind: 'not-runnable' },
      };
    case 'inspect-mutations':
    case 'inspect-query':
    case 'inspect-query-variants':
      return [];
    case 'claim-next-mutation':
      return undefined;
    case 'invalidate':
    case 'delete-records':
      return { revision: INITIAL_CACHE_REVISION, affectedOps: request.keys };
    case 'init':
    case 'defer-optimistic-write':
    case 'teardown':
      return null;
    case 'clear':
      return INITIAL_CACHE_REVISION;
  }
}

class FakePageAdapter {
  onmessage: ((event: MessageEvent<WorkerMessage>) => void) | null = null;
  readonly requests: CacheRequest[] = [];
  readonly start = vi.fn(async (): Promise<void> => {});
  readonly authorityRequests: CacheRequest[] = [];
  readonly ignoredKinds = new Set<CacheRequest['kind']>();
  readonly errors = new Map<CacheRequest['kind'], string>();
  readonly ping = vi.fn(() => {
    queueMicrotask(() => this.options.onPong?.());
    return true;
  });
  readonly dispose = vi.fn(
    async (_options: PageAdapterDisposeOptions = {}): Promise<void> => {}
  );
  hostsEngine = false;

  constructor(readonly options: CacheCoordinatorPageAdapterOptions) {}

  postMessage(request: CacheRequest): void {
    if (
      request.kind !== 'current-authority' &&
      request.kind !== 'transition-authority'
    )
      this.requests.push(request);
    else this.authorityRequests.push(request);
    if (this.ignoredKinds.has(request.kind)) return;
    const error = this.errors.get(request.kind);
    queueMicrotask(() => {
      if (error === undefined) this.respond(request.id, responseFor(request));
      else this.reject(request.id, error);
    });
  }

  respond(id: number, result: unknown): void {
    this.emit({
      id,
      ok: true,
      result,
      authorityGeneration: TEST_AUTHORITY_GENERATION,
    });
  }

  reject(id: number, error: string, errorCode?: CacheResponseErrorCode): void {
    this.emit({
      id,
      ok: false,
      error,
      ...(errorCode === undefined ? {} : { errorCode }),
    });
  }

  push(message: WorkerMessage | unknown): void {
    this.emit({
      authorityGeneration: TEST_AUTHORITY_GENERATION,
      ...(message as WorkerMessage),
    });
  }

  replace(
    ownerEpoch: number,
    openOutcome: EngineOpenOutcome = 'opened-existing',
    queue: CacheQueueState = openOutcome === 'opened-existing'
      ? 'preserved'
      : 'reset'
  ): void {
    this.options.onEngineReplaced?.(ownerEpoch, openOutcome, queue);
  }

  protocolError(error: Error): void {
    this.options.onProtocolError?.(error);
  }

  terminalError(error: Error): void {
    this.options.onTerminalError?.(error);
  }

  unavailable(
    reason: string,
    unavailableReason: CacheUnavailableReason = 'owner-lock-timeout'
  ): void {
    this.options.onCacheUnavailable?.(reason, unavailableReason);
  }

  superseded(reason: string): void {
    this.options.onCacheSuperseded?.(reason);
  }

  private emit(message: WorkerMessage): void {
    this.onmessage?.({ data: message } as MessageEvent<WorkerMessage>);
  }
}

let lastAdapter: FakePageAdapter | undefined;
let configureAdapter: (adapter: FakePageAdapter) => void;
let sharedWorkerConstructor: ReturnType<typeof vi.fn>;
let dedicatedWorkerConstructor: ReturnType<typeof vi.fn>;
let indexedDbDelete: ReturnType<typeof vi.fn>;

function stubSupportedBrowser(): void {
  sharedWorkerConstructor = vi.fn();
  dedicatedWorkerConstructor = vi.fn();
  vi.stubGlobal('SharedWorker', sharedWorkerConstructor);
  vi.stubGlobal('Worker', dedicatedWorkerConstructor);
  vi.stubGlobal('MessageChannel', vi.fn());
  indexedDbDelete = vi.fn(() => ({
    onblocked: null,
    onerror: null,
    onsuccess: null,
  }));
  vi.stubGlobal('indexedDB', { deleteDatabase: indexedDbDelete });
  vi.stubGlobal('navigator', {
    locks: {
      request: vi.fn(
        async (
          name: string,
          _options: LockOptions,
          callback: (lock: Lock | null) => unknown
        ) => await callback({ name, mode: 'exclusive' } as Lock)
      ),
    },
    storage: { getDirectory: vi.fn() },
  });
}

function requireAdapter(): FakePageAdapter {
  if (!lastAdapter) throw new Error('page adapter was not constructed');
  return lastAdapter;
}

describe('createWorkerCacheHost', () => {
  beforeEach(() => {
    localStorage.clear();
    stubSupportedBrowser();
    vi.spyOn(crypto, 'randomUUID').mockReturnValue(CLIENT_ID);
    lastAdapter = undefined;
    configureAdapter = () => undefined;
    adapterFactory.mockReset();
    adapterFactory.mockImplementation(
      (options: CacheCoordinatorPageAdapterOptions) => {
        const fake = new FakePageAdapter(options);
        configureAdapter(fake);
        lastAdapter = fake;
        return fake as unknown as CacheCoordinatorPageAdapter;
      }
    );
  });

  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it('uses a storage-free no-op host when a required capability is unavailable', async () => {
    vi.stubGlobal('SharedWorker', undefined);
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});

    const host = createWorkerCacheHost({ scope: 'scope-1' });

    expect(warn).toHaveBeenCalledWith(
      '[graphql-cache] disabled: SharedWorker is not supported by this browser'
    );
    expect(adapterFactory).not.toHaveBeenCalled();
    expect(dedicatedWorkerConstructor).not.toHaveBeenCalled();
    expect(indexedDbDelete).not.toHaveBeenCalled();
    expect(host.disabled).toBe(true);
    await expect(host.readQuery({ query: '{ x }' })).resolves.toEqual({
      kind: 'miss',
    });
    await expect(
      host.writeQuery({
        generation: TEST_AUTHORITY_GENERATION,
        query: '{ x }',
        data: { x: 1 },
      })
    ).resolves.toEqual(EMPTY_WRITE);
  });

  it("refuses a scope whose database would read as another scope's WAL file", () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});

    const host = createWorkerCacheHost({ scope: 'scope-1-wal' });

    expect(warn).toHaveBeenCalledWith(
      '[graphql-cache] disabled: cache scope must not end with -wal'
    );
    expect(adapterFactory).not.toHaveBeenCalled();
    expect(host.disabled).toBe(true);
  });

  it('routes hydration through the payload-projecting RPC', async () => {
    const host = createWorkerCacheHost({ scope: 'scope-1' });

    await expect(
      host.hydrateQuery({
        generation: TEST_AUTHORITY_GENERATION,
        query: 'query Backfill { items @cacheOnly { id } cursor }',
        data: { items: [{ id: '1' }], cursor: 'next' },
        identity: 'user-1',
      })
    ).resolves.toEqual({
      kind: 'data',
      data: { cursor: 'next' },
      revision: INITIAL_CACHE_REVISION,
    });

    expect(requireAdapter().requests).toContainEqual(
      expect.objectContaining({
        kind: 'hydrate',
        query: 'query Backfill { items @cacheOnly { id } cursor }',
        data: { items: [{ id: '1' }], cursor: 'next' },
        identity: 'user-1',
      })
    );
  });

  it('reads the durable generation through initialization without requiring a reset notification', async () => {
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    await expect(host.currentStorageGeneration()).resolves.toBe(
      STORAGE_GENERATION
    );
    expect(requireAdapter().requests.map(({ kind }) => kind)).toEqual([
      'init',
      'current-storage-generation',
    ]);
    host.dispose();
  });

  it('reports readiness once the engine opens, without starting it', async () => {
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    expect(host.isReady?.()).toBe(false);
    let opened = false;
    const ready = host.whenReady?.().then(() => {
      opened = true;
    });
    await Promise.resolve();
    expect(opened).toBe(false);
    expect(lastAdapter?.requests ?? []).toEqual([]);
    // The first request starts initialization; readiness follows the handshake.
    await host.currentStorageGeneration();
    await ready;
    expect(opened).toBe(true);
    expect(host.isReady?.()).toBe(true);
    await expect(host.whenReady?.()).resolves.toBeUndefined();
    host.dispose();
  });

  it('settles readiness waiters when initialization fails', async () => {
    vi.useFakeTimers();
    configureAdapter = (fake) => {
      fake.errors.set('init', 'OPFS initialization failed');
    };
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      requestTimeoutMs: 10,
      onInitializationError: () => undefined,
    });
    const ready = host.whenReady?.();
    const read = expect(
      host.readQuery({ query: 'query Read { user }' })
    ).rejects.toThrow('OPFS initialization failed');
    await vi.runAllTimersAsync();
    await read;
    await expect(ready).resolves.toBeUndefined();
    expect(host.isReady?.()).toBe(false);
    host.dispose();
  });

  it('settles readiness waiters when the host is disposed first', async () => {
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    const ready = host.whenReady?.();
    host.dispose();
    await expect(ready).resolves.toBeUndefined();
    expect(host.isReady?.()).toBe(false);
  });

  it('reports a paused engine as not ready until a later engine opens', async () => {
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    await host.currentRevision();
    expect(host.isReady?.()).toBe(true);
    const adapter = requireAdapter();

    adapter.unavailable('recovery fails', 'recovery-failed');
    expect(host.paused).toBe(true);
    // Writes now reject rather than wait: the engine is not open.
    expect(host.isReady?.()).toBe(false);
    let opened = false;
    const ready = host.whenReady?.().then(() => {
      opened = true;
    });
    await Promise.resolve();
    expect(opened).toBe(false);

    adapter.ignoredKinds.add('init');
    adapter.replace(2, 'opened-existing', 'preserved');
    const init = await vi.waitFor(() => {
      const request = adapter.requests.at(-1);
      expect(request?.kind).toBe('init');
      return request;
    });
    expect(opened).toBe(false);
    adapter.respond(init?.id ?? -1, null);

    await ready;
    expect(host.paused).toBe(false);
    expect(host.isReady?.()).toBe(true);
    host.dispose();
  });

  it('settles readiness waiters when a recovery listener throws', async () => {
    const onAvailable = vi.fn(() => {
      throw new Error('a recovery listener failed');
    });
    const host = createWorkerCacheHost({ scope: 'scope-1', onAvailable });
    await host.currentRevision();
    const adapter = requireAdapter();
    adapter.unavailable('recovery fails', 'recovery-failed');
    const ready = host.whenReady?.();

    adapter.ignoredKinds.add('init');
    adapter.replace(2, 'opened-existing', 'preserved');
    const init = await vi.waitFor(() => {
      const request = adapter.requests.at(-1);
      expect(request?.kind).toBe('init');
      return request;
    });
    adapter.respond(init?.id ?? -1, null);

    await vi.waitFor(() => expect(onAvailable).toHaveBeenCalledOnce());
    await expect(ready).resolves.toBeUndefined();
    expect(host.isReady?.()).toBe(true);
    host.dispose();
  });

  it('notifies generation subscribers only when a live cache change resets storage', async () => {
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    await host.currentStorageGeneration();
    const changed = vi.fn();
    const unsubscribe = host.onCacheGenerationChanged(changed);
    requireAdapter().push({
      kind: 'cache-changed',
      revision: INITIAL_CACHE_REVISION,
    });
    expect(changed).not.toHaveBeenCalled();
    requireAdapter().push({
      kind: 'cache-changed',
      revision: INITIAL_CACHE_REVISION,
      reset: true,
    });
    expect(changed).toHaveBeenCalledExactlyOnceWith({
      storage: 'reset',
      queue: 'reset',
    });
    unsubscribe();
    requireAdapter().push({
      kind: 'cache-changed',
      revision: INITIAL_CACHE_REVISION,
      reset: true,
    });
    expect(changed).toHaveBeenCalledOnce();
    host.dispose();
  });

  it('uses the no-op host when OPFS is unavailable', () => {
    vi.stubGlobal('navigator', {
      locks: { request: vi.fn() },
      storage: {},
    });
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});

    const host = createWorkerCacheHost({ scope: 'scope-1' });

    expect(host.disabled).toBe(true);
    expect(warn).toHaveBeenCalledWith(
      '[graphql-cache] disabled: OPFS is not supported by this browser'
    );
    expect(adapterFactory).not.toHaveBeenCalled();
  });

  it('does not false-gate worker-only sync access handle capability', async () => {
    vi.stubGlobal('FileSystemFileHandle', undefined);
    vi.stubGlobal('FileSystemSyncAccessHandle', undefined);
    configureAdapter = (fake) => {
      fake.errors.set('init', 'sync access handles unavailable in engine');
    };
    const onInitializationError = vi.fn();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      onInitializationError,
    });

    expect(host.disabled).not.toBe(true);
    await expect(host.clear()).rejects.toThrow(
      'sync access handles unavailable in engine'
    );
    expect(adapterFactory).toHaveBeenCalledOnce();
    expect(onInitializationError).toHaveBeenCalledOnce();
  });

  it('treats teardown as local cleanup after initialization failure and disposal', async () => {
    configureAdapter = (fake) => {
      fake.errors.set('init', 'injected initialization failure');
    };
    const host = createWorkerCacheHost({ scope: 'scope-1' });

    await expect(host.clear()).rejects.toThrow(
      'injected initialization failure'
    );
    host.dispose();
    await expect(host.teardown(7)).resolves.toBeUndefined();

    expect(
      requireAdapter().requests.filter((request) => request.kind === 'teardown')
    ).toEqual([]);
  });

  it('samples origin storage pressure periodically and clears the timer on dispose', async () => {
    vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] });
    const estimate = vi.fn(async () => ({ usage: 25, quota: 100 }));
    vi.stubGlobal('navigator', {
      ...(navigator as unknown as Record<string, unknown>),
      storage: {
        getDirectory: vi.fn(),
        estimate,
        persisted: vi.fn(async () => true),
      },
    });
    const observations: Array<Record<string, unknown>> = [];
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      storageHealthIntervalMs: 1_000,
      telemetry: {
        record: (observation) => observations.push(observation),
        flush: vi.fn(),
      },
    });

    await host.readQuery({ query: 'query Ready { value }' });
    await Promise.resolve();
    expect(estimate).toHaveBeenCalledOnce();
    await vi.advanceTimersByTimeAsync(2_000);
    expect(estimate).toHaveBeenCalledTimes(3);

    host.dispose();
    await vi.advanceTimersByTimeAsync(2_000);
    expect(estimate).toHaveBeenCalledTimes(3);
    expect(
      observations.filter(
        (observation) =>
          observation.name === 'graphql_cache.origin_storage_pressure'
      )
    ).toHaveLength(3);
  });

  it('constructs the coordinator adapter and starts cutover cleanup lazily on first RPC', async () => {
    const host = createWorkerCacheHost({ scope: 'lazy-scope' });
    host.onOpsAffected(() => undefined);

    expect(adapterFactory).not.toHaveBeenCalled();
    expect(sharedWorkerConstructor).not.toHaveBeenCalled();
    expect(dedicatedWorkerConstructor).not.toHaveBeenCalled();
    expect(indexedDbDelete).not.toHaveBeenCalled();

    const read = host.readQuery({ query: '{ x }' });
    expect(adapterFactory).toHaveBeenCalledOnce();
    await vi.waitFor(() => expect(indexedDbDelete).toHaveBeenCalledOnce());
    expect(indexedDbDelete).toHaveBeenCalledWith('graphql-cache:lazy-scope');
    expect(adapterFactory).toHaveBeenCalledWith(
      expect.objectContaining({ scope: 'lazy-scope' })
    );
    await expect(read).resolves.toEqual({ kind: 'miss' });
    await host.clear();
    expect(requireAdapter().requests.map((request) => request.kind)).toEqual([
      'init',
      'read',
      'clear',
    ]);
    expect(indexedDbDelete).toHaveBeenCalledOnce();
    host.dispose();
  });

  it('forwards task dependency recipes to the worker', async () => {
    const host = createWorkerCacheHost({ scope: 'task-recipes' });
    await host.enqueueOptimisticMutation(
      {
        generation: TEST_AUTHORITY_GENERATION,
        uuid: '00000000-0000-4000-8000-000000000005',
        query:
          'mutation SetTaskProperty { setTaskProperty { property { id } } }',
        data: { setTaskProperty: { property: { id: 'assignment' } } },
        taskDependencyRecipe: {
          taskId: '00000000-0000-0000-0000-000000000001',
          change: {
            kind: 'dependsOn',
            targetIds: ['00000000-0000-0000-0000-000000000002'],
          },
        },
      },
      { owner: 'runner', nowMs: 100, leaseExpiresAtMs: 1100 }
    );
    expect(
      requireAdapter().requests.find(
        (request) => request.kind === 'enqueue-optimistic-mutation'
      )
    ).toMatchObject({
      taskDependencyRecipe: {
        taskId: '00000000-0000-0000-0000-000000000001',
        change: {
          kind: 'dependsOn',
          targetIds: ['00000000-0000-0000-0000-000000000002'],
        },
      },
    });
    host.dispose();
  });

  it('preserves the complete CacheHost RPC surface, request ids, and call order', async () => {
    const host = createWorkerCacheHost({ scope: 'scope-1', hotCapacity: 42 });
    const claim = { owner: 'runner', generation: 'generation-1' };

    const results = await Promise.all([
      host.readQuery({
        opKey: 7,
        query: 'query Read { user { id } }',
        priority: 'user-visible',
        entityResolvers: [
          {
            parentType: 'GraphqlUser',
            fieldName: 'emailThread',
            targetType: 'GraphqlSoupEmailThread',
            argumentPath: ['input', 'threadId'],
          },
        ],
      }),
      host.readRecordsByKeys({
        document: 'fragment Item on GraphqlSoupDocument { id }',
        fragmentName: 'Item',
        keys: ['GraphqlSoupDocument:item-1'],
        priority: 'typed-search',
      }),
      host.search({
        profile: 'quick-access-v1',
        buckets: ['document'],
        query: 'plan',
        limit: 20,
        nowMs: 123,
      }),
      host.writeQuery({
        generation: TEST_AUTHORITY_GENERATION,
        opKey: 8,
        registerDependencies: true,
        query: 'query Read { user { id } }',
        data: { user: { id: 'user-1' } },
        identity: 'user-1',
        entityResolvers: [
          {
            parentType: 'GraphqlUser',
            fieldName: 'emailThread',
            targetType: 'GraphqlSoupEmailThread',
            argumentPath: ['input', 'threadId'],
          },
        ],
      }),
      host.enqueueOptimisticMutation(
        {
          generation: TEST_AUTHORITY_GENERATION,
          uuid: '00000000-0000-4000-8000-000000000005',
          opKey: 9,
          query: 'mutation Rename { rename { id } }',
          data: { rename: { id: 'doc-1' } },
        },
        { owner: 'runner', nowMs: 100, leaseExpiresAtMs: 1_100 }
      ),
      host.inspectQueryVariants({
        query: 'query Views { views }',
        path: [{ field: 'views' }],
      }),
      host.inspectQuery({
        query: 'query Views { views }',
        path: [{ field: 'views' }],
        variableFilters: [{ input: { limit: 20 } }],
      }),
      host.claimNextMutation('runner', 200, 1_200),
      host.deferOptimisticWrite('1', claim, 2_000, 'offline'),
      host.commitOptimisticWrite('1', claim, {
        generation: TEST_AUTHORITY_GENERATION,
        query: 'mutation Rename { rename { id } }',
        data: { rename: { id: 'doc-1' } },
      }),
      host.rollbackOptimisticWrite('2', claim, 'denied', 'DRAFT_ALREADY_SENT'),
      host.invalidate(['User:1']),
      host.deleteRecords(['Document:1']),
      host.teardown(7),
      host.clear(),
    ]);

    const requests = requireAdapter().requests;
    for (const kind of [
      'write',
      'enqueue-optimistic-mutation',
      'commit-optimistic-write',
      'delete-records',
    ]) {
      expect(
        requests.find((request) => request.kind === kind)?.generation
      ).toBe(
        kind === 'delete-records'
          ? UNKNOWN_CACHE_GENERATION
          : TEST_AUTHORITY_GENERATION
      );
    }
    expect(
      requests.find((request) => request.kind === 'rollback-optimistic-write')
    ).toMatchObject({ errorCode: 'DRAFT_ALREADY_SENT', error: 'denied' });
    expect(
      requests.find((request) => request.kind === 'read-records-by-keys')
    ).toMatchObject({ priority: 'typed-search' });
    expect(requests.map(({ id, kind }) => [id, kind])).toEqual([
      [1, 'init'],
      [3, 'read'],
      [4, 'read-records-by-keys'],
      [5, 'search'],
      [6, 'write'],
      [7, 'enqueue-optimistic-mutation'],
      [8, 'inspect-query-variants'],
      [9, 'inspect-query'],
      [10, 'claim-next-mutation'],
      [11, 'defer-optimistic-write'],
      [12, 'commit-optimistic-write'],
      [13, 'rollback-optimistic-write'],
      [14, 'invalidate'],
      [15, 'delete-records'],
      [16, 'teardown'],
      [17, 'clear'],
    ]);
    expect(requests[0]).toEqual({
      id: 1,
      kind: 'init',
      scope: 'scope-1',
      hotCapacity: 42,
    });
    expect(requests[1]).toEqual(
      expect.objectContaining({
        opId: `${CLIENT_ID}:7`,
        priority: 'user-visible',
        entityResolvers: [
          expect.objectContaining({
            parentType: 'GraphqlUser',
            fieldName: 'emailThread',
          }),
        ],
      })
    );
    expect(requests[3]).toEqual({
      generation: UNKNOWN_CACHE_GENERATION,
      id: 5,
      kind: 'search',
      request: {
        profile: 'quick-access-v1',
        buckets: ['document'],
        query: 'plan',
        limit: 20,
        nowMs: 123,
      },
    });
    expect(requests[5]).toEqual(
      expect.objectContaining({
        uuid: '00000000-0000-4000-8000-000000000005',
      })
    );
    expect(requests[4]).toEqual(
      expect.objectContaining({
        originOpId: `${CLIENT_ID}:8`,
        registration: {
          opId: `${CLIENT_ID}:8`,
          entityResolvers: [
            expect.objectContaining({
              parentType: 'GraphqlUser',
              fieldName: 'emailThread',
            }),
          ],
        },
      })
    );
    expect(requests[5]).toEqual(
      expect.objectContaining({
        originOpId: `${CLIENT_ID}:9`,
        owner: 'runner',
        createdAtMs: 100,
        nowMs: 100,
        leaseExpiresAtMs: 1_100,
      })
    );
    expect(requests[14]).toEqual({
      id: 16,
      kind: 'teardown',
      opId: `${CLIENT_ID}:7`,
    });
    expect(results[0]).toEqual({ kind: 'miss' });
    expect(results[2]).toEqual({ documents: [], nextCursor: null });
    expect(results[4]).toEqual(expect.objectContaining({ transactionId: '1' }));
    host.dispose();
  });

  it('follows coordinator phase deadlines instead of applying the read timeout to startup', async () => {
    vi.useFakeTimers();
    configureAdapter = (fake) => {
      fake.ignoredKinds.add('init');
      fake.ignoredKinds.add('read');
    };
    const onInitializationError = vi.fn();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      requestTimeoutMs: 10,
      onInitializationError,
    });
    const read = host.readQuery({ query: '{ user }' });
    const rejected = expect(read).rejects.toThrow('cache worker timeout: read');
    await vi.advanceTimersByTimeAsync(0);
    const adapter = requireAdapter();
    const progress = (
      ownerEpoch: number,
      phase: 'loading-assets' | 'opening-database',
      timeoutMs: number
    ) =>
      adapter.options.onStartupProgress?.({
        coordinatorVersion: CACHE_COORDINATOR_PROTOCOL_VERSION,
        kind: 'engine-startup',
        ownerEpoch,
        databaseAction: 'open-existing',
        phase,
        timeoutMs,
      });
    progress(1, 'loading-assets', 60_000);
    await vi.advanceTimersByTimeAsync(30_000);
    expect(onInitializationError).not.toHaveBeenCalled();
    progress(1, 'opening-database', 20_000);
    await vi.advanceTimersByTimeAsync(20_001);
    // The coordinator retries before the page's grace expires.
    progress(2, 'loading-assets', 60_000);
    await vi.advanceTimersByTimeAsync(30_000);
    expect(onInitializationError).not.toHaveBeenCalled();
    adapter.respond(1, null);
    await vi.advanceTimersByTimeAsync(11);
    await rejected;
    expect(onInitializationError).not.toHaveBeenCalled();
    host.dispose();
  });

  it('resolves a sync stop only once the run stopped, past the read timeout', async () => {
    vi.useFakeTimers();
    configureAdapter = (fake) => fake.ignoredKinds.add('sync-stop');
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      requestTimeoutMs: 10,
    });
    let stopped = false;
    const stop = host.sync!.stop().then(() => {
      stopped = true;
    });
    await vi.advanceTimersByTimeAsync(1_000);
    expect(stopped).toBe(false);

    const adapter = requireAdapter();
    const request = adapter.requests.find(({ kind }) => kind === 'sync-stop');
    adapter.respond(request!.id, null);
    await stop;
    expect(stopped).toBe(true);
    host.dispose();
  });

  it('never sends a sync start that a stop overtook while it waited to be sent', async () => {
    vi.useFakeTimers();
    configureAdapter = (fake) => fake.ignoredKinds.add('init');
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      requestTimeoutMs: 10,
    });
    const started = host.sync!.start({
      url: 'https://dss.example/items/soup/graphql/stream',
      headers: {},
      pass: 'first',
      queries: {},
    });
    // The stop waits like a read and gives up while the cache starts.
    const stopped = host.sync!.stop();
    await vi.advanceTimersByTimeAsync(1_000);
    await stopped;

    const adapter = requireAdapter();
    const init = adapter.requests.find(({ kind }) => kind === 'init');
    adapter.respond(init!.id, null);
    await expect(started).resolves.toEqual({
      ok: false,
      failure: { kind: 'aborted' },
    });
    expect(adapter.requests.map(({ kind }) => kind)).not.toContain(
      'sync-start'
    );
    host.dispose();
  });

  it('retries a transient coordinator registration failure without disabling or quarantining the cache', async () => {
    let attempt = 0;
    let first: FakePageAdapter | undefined;
    configureAdapter = (fake) => {
      if (attempt++ !== 0) return;
      first = fake;
      fake.start.mockImplementation(async () => {
        const error = new Error('SharedWorker load failed');
        fake.terminalError(error);
        throw error;
      });
    };
    const onInitializationError = vi.fn();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      onInitializationError,
    });
    await expect(host.readQuery({ query: '{ user }' })).resolves.toEqual({
      kind: 'miss',
    });
    expect(adapterFactory).toHaveBeenCalledTimes(2);
    expect(first?.dispose).toHaveBeenCalledWith({ graceful: false });
    expect(first?.requests).toEqual([]);
    expect(onInitializationError).not.toHaveBeenCalled();
    host.dispose();
  });

  it('bounds hung coordinator registration retries and reports terminal failure only once', async () => {
    vi.useFakeTimers();
    configureAdapter = (fake) =>
      fake.start.mockImplementation(() => new Promise(() => {}));
    const onInitializationError = vi.fn();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      onInitializationError,
    });
    const rejected = expect(host.authority?.current()).rejects.toThrow(
      'cache worker timeout: registration'
    );
    await vi.advanceTimersByTimeAsync(
      COORDINATOR_CONNECT_TIMEOUT_MS * 3 + 100 + 200 + 1
    );
    await rejected;
    expect(adapterFactory).toHaveBeenCalledTimes(3);
    expect(onInitializationError).toHaveBeenCalledOnce();
    expect(requireAdapter().requests).toEqual([]);
    expect(vi.getTimerCount()).toBe(0);
  });

  it('cancels coordinator registration on disposal without retrying or reporting failure', async () => {
    vi.useFakeTimers();
    configureAdapter = (fake) =>
      fake.start.mockImplementation(() => new Promise(() => {}));
    const onInitializationError = vi.fn();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      onInitializationError,
    });
    const rejected = expect(host.currentRevision()).rejects.toMatchObject({
      errorCode: 'host-disposed',
    });
    host.dispose();
    await rejected;
    expect(adapterFactory).toHaveBeenCalledOnce();
    expect(onInitializationError).not.toHaveBeenCalled();
    expect(vi.getTimerCount()).toBe(0);
  });

  it('keeps the scope, and says another host may follow, when startup fails', async () => {
    configureAdapter = (fake) => fake.ignoredKinds.add('init');
    localStorage.setItem('graphql-cache:scope', 'scope-1');
    const onInitializationError = vi.fn();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      onInitializationError,
    });
    const failure = new CacheHostFailedError(new Error('worker script failed'));
    const rejected = expect(host.currentRevision()).rejects.toEqual(failure);
    const adapter = requireAdapter();
    await vi.waitFor(() => expect(adapter.requests).toHaveLength(1));

    adapter.terminalError(new Error('worker script failed'));

    await rejected;
    expect(onInitializationError).toHaveBeenCalledExactlyOnceWith(failure);
    expect(localStorage.getItem('graphql-cache:scope')).toBe('scope-1');
  });

  it.each([false, true])(
    'pauses initialization during a blocked handoff without failing writes (replacement: %s)',
    async (replacement) => {
      vi.useFakeTimers();
      configureAdapter = (fake) => fake.ignoredKinds.add('init');
      localStorage.setItem('graphql-cache:scope', 'scope-1');
      const onInitializationError = vi.fn();
      const host = createWorkerCacheHost({
        scope: 'scope-1',
        initializationTimeoutMs: 10,
        onInitializationError,
      });
      const read = host.readQuery({ opKey: 7, query: 'query Read { user }' });
      const rejected = expect(read).rejects.toThrow('owner handoff timeout');
      const mutation = host.enqueueOptimisticMutation(
        {
          generation: TEST_AUTHORITY_GENERATION,
          uuid: '00000000-0000-4000-8000-000000000100',
          query: 'mutation Update { update }',
          data: { update: true },
        },
        { owner: 'runner', nowMs: 1, leaseExpiresAtMs: 101 }
      );
      await vi.advanceTimersByTimeAsync(0);
      const adapter = requireAdapter();
      adapter.options.onCacheReadAvailabilityChanged?.('blocked');
      await rejected;
      await vi.advanceTimersByTimeAsync(29_999);
      expect(adapter.requests.map(({ kind }) => kind)).toEqual(['init']);
      expect(onInitializationError).not.toHaveBeenCalled();
      expect(localStorage.getItem('graphql-cache:scope')).toBe('scope-1');
      if (replacement) adapter.replace(2);
      else adapter.options.onCacheReadAvailabilityChanged?.('ready');
      adapter.respond(1, null);
      await mutation;
      expect(adapter.requests.map(({ kind }) => kind)).toEqual([
        'init',
        'enqueue-optimistic-mutation',
      ]);
      await expect(
        host.readQuery({ query: 'query Recovered { user }' })
      ).resolves.toEqual({ kind: 'miss' });
      host.dispose();
    }
  );

  it('refuses a write unsent once it waited thirty visible seconds for a handshake an owner change holds up', async () => {
    vi.useFakeTimers();
    const visibility = vi
      .spyOn(document, 'visibilityState', 'get')
      .mockReturnValue('visible');
    configureAdapter = (fake) => fake.ignoredKinds.add('init');
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    const outcomes: Record<string, unknown> = {};
    const settle = async (name: string, call: Promise<unknown>) => {
      try {
        await call;
        outcomes[name] = 'done';
      } catch (error) {
        outcomes[name] = error;
      }
    };
    const enqueue = settle(
      'enqueue',
      host.enqueueOptimisticMutation(
        {
          generation: TEST_AUTHORITY_GENERATION,
          uuid: '00000000-0000-4000-8000-000000000100',
          query: 'mutation Update { update }',
          data: { update: true },
        },
        { owner: 'runner', nowMs: 1, leaseExpiresAtMs: 101 }
      )
    );
    const commit = settle(
      'calendar-commit',
      host.calendarCommit(
        { coverage: [], watermark: { kind: 'merge', links: [] } },
        TEST_AUTHORITY_GENERATION
      )
    );
    // A removal is never refused: dropping it would keep what it removes.
    const deletion = settle(
      'delete-records',
      host.deleteRecords(['User:1'], TEST_AUTHORITY_GENERATION)
    );
    await vi.advanceTimersByTimeAsync(0);
    const adapter = requireAdapter();
    adapter.options.onCacheReadAvailabilityChanged?.('blocked');
    await vi.advanceTimersByTimeAsync(20_000);
    // Hidden time does not count: the cache may be parked on purpose.
    visibility.mockReturnValue('hidden');
    document.dispatchEvent(new Event('visibilitychange'));
    await vi.advanceTimersByTimeAsync(600_000);
    visibility.mockReturnValue('visible');
    document.dispatchEvent(new Event('visibilitychange'));
    await vi.advanceTimersByTimeAsync(9_999);
    expect(outcomes).toEqual({});
    await vi.advanceTimersByTimeAsync(1);
    await Promise.all([enqueue, commit]);
    for (const name of ['enqueue', 'calendar-commit']) {
      expect(isWriteNotAdmittedError(outcomes[name])).toBe(true);
    }
    expect(outcomes['delete-records']).toBeUndefined();
    // Neither was sent, so nothing of them is stored or sent again.
    adapter.options.onCacheReadAvailabilityChanged?.('ready');
    adapter.respond(1, null);
    await deletion;
    expect(outcomes['delete-records']).toBe('done');
    expect(adapter.requests.map(({ kind }) => kind)).toEqual([
      'init',
      'delete-records',
    ]);
    host.dispose();
  });

  it('reports its owner ready again after a start, a refused handoff and a replaced engine', async () => {
    vi.useFakeTimers();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      requestTimeoutMs: 10,
    });
    const ready = vi.fn();
    const unsubscribe = host.onOwnerReady?.(ready);
    await host.currentRevision();
    expect(ready).toHaveBeenCalledTimes(1);
    const adapter = requireAdapter();

    // Nothing held a read.
    adapter.options.onCacheReadAvailabilityChanged?.('ready');
    expect(ready).toHaveBeenCalledTimes(1);

    adapter.options.onCacheReadAvailabilityChanged?.('waiting');
    adapter.options.onCacheReadAvailabilityChanged?.('blocked');
    const refusal: unknown = await host
      .readRecordsByKeys({
        document: 'fragment Item on GraphqlSoupDocument { id }',
        fragmentName: 'Item',
        keys: ['GraphqlSoupDocument:a'],
      })
      .catch((error: unknown) => error);
    expect(isOwnerHandoffBlockedError(refusal)).toBe(true);
    expect(ready).toHaveBeenCalledTimes(1);
    adapter.options.onCacheReadAvailabilityChanged?.('ready');
    expect(ready).toHaveBeenCalledTimes(2);

    // The handshake with a new engine comes first.
    adapter.options.onCacheReadAvailabilityChanged?.('waiting');
    adapter.ignoredKinds.add('init');
    adapter.replace(2);
    adapter.options.onCacheReadAvailabilityChanged?.('ready');
    await vi.advanceTimersByTimeAsync(0);
    expect(ready).toHaveBeenCalledTimes(2);
    const handshake = adapter.requests.at(-1);
    if (handshake?.kind !== 'init') throw new Error('missing handshake');
    adapter.respond(handshake.id, null);
    await vi.advanceTimersByTimeAsync(0);
    expect(ready).toHaveBeenCalledTimes(3);

    unsubscribe?.();
    adapter.options.onCacheReadAvailabilityChanged?.('waiting');
    adapter.options.onCacheReadAvailabilityChanged?.('ready');
    expect(ready).toHaveBeenCalledTimes(3);
    host.dispose();
  });

  it('keeps a search queued through a blocked handoff and answers it from the replacement engine', async () => {
    vi.useFakeTimers();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      requestTimeoutMs: 10,
    });
    await host.currentRevision();
    const adapter = requireAdapter();
    adapter.ignoredKinds.add('read');
    adapter.ignoredKinds.add('search');
    adapter.options.onCacheReadAvailabilityChanged?.('waiting');
    const read = host.readQuery({ opKey: 7, query: 'query Parked { user }' });
    const refused = expect(read).rejects.toThrow('owner handoff timeout');
    const page = { documents: [], nextCursor: null };
    const search = host.search({
      profile: 'quick-access-v1',
      buckets: ['document'],
      query: 'todo',
      limit: 20,
    });
    // A browse has callers with a network result to return instead.
    const browse = host.search({
      profile: 'quick-access-v1',
      buckets: ['document'],
      query: '',
      limit: 20,
    });
    const browseRefused = expect(browse).rejects.toThrow(
      'owner handoff timeout'
    );
    await vi.advanceTimersByTimeAsync(0);

    adapter.options.onCacheReadAvailabilityChanged?.('blocked');
    await refused;
    await browseRefused;
    await vi.advanceTimersByTimeAsync(9);

    const queued = adapter.requests.find(
      (request) => request.kind === 'search' && request.request.query === 'todo'
    );
    if (!queued) throw new Error('missing search');
    adapter.options.onCacheReadAvailabilityChanged?.('ready');
    adapter.respond(queued.id, page);
    await expect(search).resolves.toEqual(page);
    host.dispose();
  });

  it('ends a kept search when the owner change never completes, and releases one its caller superseded', async () => {
    vi.useFakeTimers();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      requestTimeoutMs: 10,
    });
    await host.currentRevision();
    const adapter = requireAdapter();
    adapter.ignoredKinds.add('search');
    adapter.options.onCacheReadAvailabilityChanged?.('waiting');
    const typed = (query: string, signal?: AbortSignal) =>
      host.search(
        { profile: 'quick-access-v1', buckets: ['document'], query, limit: 20 },
        { signal }
      );
    const superseded = new AbortController();
    const earlier = typed('to', superseded.signal);
    const dropped = expect(earlier).rejects.toThrow('superseded');
    const latest = typed('todo');
    const expired = expect(latest).rejects.toThrow('owner handoff timeout');
    await vi.advanceTimersByTimeAsync(0);

    superseded.abort();
    await dropped;
    adapter.options.onCacheReadAvailabilityChanged?.('blocked');
    await vi.advanceTimersByTimeAsync(9);
    // Another candidate left, which starts no new wait.
    adapter.options.onCacheReadAvailabilityChanged?.('waiting');
    adapter.options.onCacheReadAvailabilityChanged?.('blocked');
    await vi.advanceTimersByTimeAsync(1);
    await expired;

    // The coordinator may still answer either copy once an engine arrives.
    for (const request of adapter.requests) {
      if (request.kind === 'search') {
        adapter.respond(request.id, { documents: [], nextCursor: null });
      }
    }
    await expect(typed('', AbortSignal.abort())).rejects.toThrow('superseded');

    // A settled search no longer listens to the signal its replays share.
    adapter.ignoredKinds.delete('search');
    adapter.options.onCacheReadAvailabilityChanged?.('ready');
    const shared = new AbortController();
    const removeListener = vi.spyOn(shared.signal, 'removeEventListener');
    await typed('todo', shared.signal);
    expect(removeListener).toHaveBeenCalledWith('abort', expect.any(Function));
    host.dispose();
  });

  it('releases a superseded search that is still waiting for the host to initialize', async () => {
    vi.useFakeTimers();
    configureAdapter = (fake) => fake.ignoredKinds.add('init');
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    const superseded = new AbortController();
    const search = host.search(
      {
        profile: 'quick-access-v1',
        buckets: ['document'],
        query: 'to',
        limit: 20,
      },
      { signal: superseded.signal }
    );
    const dropped = expect(search).rejects.toThrow('superseded');
    await vi.advanceTimersByTimeAsync(0);

    superseded.abort();
    await dropped;
    expect(requireAdapter().requests.map((request) => request.kind)).toEqual([
      'init',
    ]);
    // Only the startup's own limit is left, not the search's.
    expect(vi.getTimerCount()).toBe(1);

    // Nor does one superseded before it asked leave a limit of its own.
    await expect(
      host.search(
        {
          profile: 'quick-access-v1',
          buckets: ['document'],
          query: 'to',
          limit: 20,
        },
        { signal: AbortSignal.abort() }
      )
    ).rejects.toThrow('superseded');
    expect(vi.getTimerCount()).toBe(1);
    host.dispose();
  });

  it("ranks a filter read over a typed search's rows, never as a live query, and never sends one superseded while it waited", async () => {
    configureAdapter = (fake) => fake.ignoredKinds.add('init');
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    const args = {
      filters: {},
      sortMethod: 'UPDATED_AT',
      sortDirection: 'DESC',
      limit: 1,
    } as const;
    const superseded = new AbortController();
    const held = host.entityFilter(args, {
      priority: 'typed-search',
      signal: superseded.signal,
    });
    const dropped = expect(held).rejects.toThrow('superseded');
    const adapter = requireAdapter();
    const init = await vi.waitFor(() => {
      const request = adapter.requests.find(({ kind }) => kind === 'init');
      expect(request).toBeDefined();
      return request;
    });
    superseded.abort();
    await dropped;

    adapter.ignoredKinds.clear();
    adapter.respond(init?.id ?? -1, null);
    await Promise.all([
      host.entityFilter(args, { priority: 'typed-search' }),
      host.entityFilter(
        {
          ...args,
          baseline: [],
          liveQuery: {
            id: 'view',
            document: 'fragment Item on GraphqlSoupDocument { id }',
            fragmentName: 'Item',
          },
        },
        { priority: 'typed-search' }
      ),
      host.entityFilter(args),
    ]);
    expect(
      adapter.requests
        .filter((request) => request.kind === 'entity-filter')
        .map((request) => ('priority' in request ? request.priority : 'none'))
    ).toEqual(['typed-search', 'none', 'none']);
    host.dispose();
  });

  it('ends a read that waits ten seconds for an owner nobody announces, and takes the next one', async () => {
    vi.useFakeTimers();
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    await host.currentRevision();
    const adapter = requireAdapter();
    adapter.ignoredKinds.add('read');
    adapter.ignoredKinds.add('write');
    const outcome = vi.fn();
    const settle = async (read: Promise<unknown>) => {
      outcome(
        await read.then(
          () => 'answered',
          (error) => error
        )
      );
    };
    // One read is already with the old owner, one arrives while none is.
    const before = settle(host.readQuery({ query: 'query Before { user }' }));
    await vi.advanceTimersByTimeAsync(4_000);
    adapter.options.onCacheReadAvailabilityChanged?.('waiting');
    await vi.advanceTimersByTimeAsync(1_000);
    const during = settle(host.readQuery({ query: 'query During { user }' }));
    // Another candidate does not start the wait over.
    await vi.advanceTimersByTimeAsync(5_000);
    adapter.options.onCacheReadAvailabilityChanged?.('waiting');
    await vi.advanceTimersByTimeAsync(3_999);
    expect(outcome).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    await before;
    await vi.advanceTimersByTimeAsync(1_000);
    await during;
    expect(outcome.mock.calls).toEqual([
      [new CacheRequestTimeoutError('read')],
      [new CacheRequestTimeoutError('read')],
    ]);

    adapter.options.onCacheReadAvailabilityChanged?.('ready');
    adapter.ignoredKinds.clear();
    await expect(
      host.readQuery({ query: 'query After { user }' })
    ).resolves.toEqual({ kind: 'miss' });
    host.dispose();
  });

  it('ends a read that waits ten seconds for the first owner, without ending the startup', async () => {
    vi.useFakeTimers();
    configureAdapter = (fake) => fake.ignoredKinds.add('init');
    const onInitializationError = vi.fn();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      onInitializationError,
    });
    const refused = expect(
      host.readQuery({ query: 'query Initial { user }' })
    ).rejects.toEqual(new CacheRequestTimeoutError('read'));
    const write = host.writeQuery({
      generation: TEST_AUTHORITY_GENERATION,
      query: 'query Initial { user }',
      data: { user: true },
    });
    await vi.advanceTimersByTimeAsync(10_000);
    await refused;
    const adapter = requireAdapter();
    adapter.respond(1, null);
    await write;
    await expect(
      host.readQuery({ query: 'query Next { user }' })
    ).resolves.toEqual({ kind: 'miss' });
    expect(onInitializationError).not.toHaveBeenCalled();
    host.dispose();
  });

  it('queues parked reads, writes, and teardown in call order without background timeouts', async () => {
    vi.useFakeTimers();
    const visibility = vi
      .spyOn(document, 'visibilityState', 'get')
      .mockReturnValue('hidden');
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      requestTimeoutMs: 10,
    });
    await host.currentRevision();
    const adapter = requireAdapter();
    adapter.ignoredKinds.add('read');
    adapter.ignoredKinds.add('write');
    adapter.ignoredKinds.add('teardown');
    adapter.options.onCacheReadAvailabilityChanged?.('waiting');
    const read = host.readQuery({ opKey: 7, query: 'query Parked { user }' });
    const write = host.writeQuery({
      generation: TEST_AUTHORITY_GENERATION,
      query: 'query Parked { user }',
      data: { user: true },
    });
    const teardown = host.teardown(7);
    await vi.advanceTimersByTimeAsync(300_001);
    const queued = adapter.requests.filter((request) =>
      ['read', 'write', 'teardown'].includes(request.kind)
    );
    expect(queued.map((request) => request.kind)).toEqual([
      'read',
      'write',
      'teardown',
    ]);
    visibility.mockReturnValue('visible');
    document.dispatchEvent(new Event('visibilitychange'));
    await vi.advanceTimersByTimeAsync(9);
    adapter.options.onCacheReadAvailabilityChanged?.('ready');
    for (const request of queued)
      adapter.respond(request.id, responseFor(request));
    await Promise.all([read, write, teardown]);
    host.dispose();
  });

  it('keeps an initially parked host initializing without failing reads or writes', async () => {
    vi.useFakeTimers();
    vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden');
    configureAdapter = (fake) => fake.ignoredKinds.add('init');
    const onInitializationError = vi.fn();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      initializationTimeoutMs: 10,
      onInitializationError,
    });
    const read = host.readQuery({ query: 'query Initial { user }' });
    const write = host.writeQuery({
      generation: TEST_AUTHORITY_GENERATION,
      query: 'query Initial { user }',
      data: { user: true },
    });
    await vi.advanceTimersByTimeAsync(0);
    const adapter = requireAdapter();
    adapter.options.onCacheReadAvailabilityChanged?.('waiting');
    await vi.advanceTimersByTimeAsync(300_001);
    expect(adapter.requests.map((request) => request.kind)).toEqual(['init']);
    expect(onInitializationError).not.toHaveBeenCalled();
    adapter.options.onCacheReadAvailabilityChanged?.('ready');
    adapter.respond(1, null);
    await Promise.all([read, write]);
    expect(adapter.requests.map((request) => request.kind)).toEqual([
      'init',
      'read',
      'write',
    ]);
    host.dispose();
  });

  it.each(['init', 'current-authority'] as const)(
    'connects again when %s goes unanswered, then gives up with the database kept',
    async (kind) => {
      vi.useFakeTimers();
      localStorage.setItem('graphql-cache:scope', 'scope-1');
      const adapters: FakePageAdapter[] = [];
      configureAdapter = (fake) => {
        adapters.push(fake);
        fake.ignoredKinds.add(kind);
      };
      const onInitializationError = vi.fn();
      const host = createWorkerCacheHost({
        scope: 'scope-1',
        requestTimeoutMs: 100,
        initializationTimeoutMs: 10,
        onInitializationError,
      });

      const read = host.readQuery({ opKey: 4, query: 'query Read { user }' });
      const mutation = host.enqueueOptimisticMutation(
        {
          generation: TEST_AUTHORITY_GENERATION,
          uuid: '00000000-0000-4000-8000-000000000100',
          query: 'mutation Update { update }',
          data: { update: true },
        },
        { owner: 'runner', nowMs: 1, leaseExpiresAtMs: 101 }
      );
      const authority = host.authority?.current();
      const timedOut = {
        errorCode: 'request-timeout',
        message: `cache worker timeout: ${kind}`,
      };
      const readRejected = expect(read).rejects.toMatchObject(timedOut);
      const mutationRejected = expect(mutation).rejects.toMatchObject(timedOut);
      const authorityRejected =
        expect(authority).rejects.toMatchObject(timedOut);

      await vi.advanceTimersByTimeAsync(11);
      await Promise.all([readRejected, mutationRejected]);
      expect(onInitializationError).not.toHaveBeenCalled();

      await vi.advanceTimersByTimeAsync(
        11 * (COORDINATOR_CONNECT_ATTEMPTS - 1)
      );
      await authorityRejected;
      expect(adapters).toHaveLength(COORDINATOR_CONNECT_ATTEMPTS);
      for (const each of adapters) {
        expect(each.requests.map(({ kind }) => kind)).toEqual(['init']);
        expect(each.dispose).toHaveBeenCalledWith({
          graceful: false,
          preserveDatabase: true,
        });
      }
      expect(onInitializationError).toHaveBeenCalledExactlyOnceWith(
        expect.objectContaining(timedOut)
      );
      expect(localStorage.getItem('graphql-cache:scope')).toBe('scope-1');
      expect(vi.getTimerCount()).toBe(0);
    }
  );

  it.each(['init', 'current-authority'] as const)(
    'starts on a new connection when %s goes unanswered once',
    async (kind) => {
      vi.useFakeTimers();
      configureAdapter = (fake) => fake.ignoredKinds.add(kind);
      const onInitializationError = vi.fn();
      const host = createWorkerCacheHost({
        scope: 'scope-1',
        initializationTimeoutMs: 10,
        onInitializationError,
      });
      const authority = host.authority?.current();
      await vi.advanceTimersByTimeAsync(0);
      const old = requireAdapter();
      configureAdapter = () => undefined;
      await vi.advanceTimersByTimeAsync(11);
      await expect(authority).resolves.toMatchObject({
        generation: TEST_AUTHORITY_GENERATION,
      });
      expect(requireAdapter()).not.toBe(old);
      await expect(
        host.readQuery({ query: 'query Read { user }' })
      ).resolves.toEqual({ kind: 'miss' });
      expect(onInitializationError).not.toHaveBeenCalled();
      host.dispose();
    }
  );

  it('asks for the authority again when a ready owner leaves it unanswered', async () => {
    vi.useFakeTimers();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      initializationTimeoutMs: 10,
    });
    await host.currentRevision();
    const adapter = requireAdapter();
    adapter.ignoredKinds.add('current-authority');
    const authority = host.authority?.current();
    await vi.advanceTimersByTimeAsync(5);
    adapter.ignoredKinds.delete('current-authority');
    await vi.advanceTimersByTimeAsync(6);
    await expect(authority).resolves.toMatchObject({
      generation: TEST_AUTHORITY_GENERATION,
    });
    expect(requireAdapter()).toBe(adapter);
    host.dispose();
  });

  it('connects again when a lost connection leaves an authority read unanswered', async () => {
    vi.useFakeTimers();
    const adapters: FakePageAdapter[] = [];
    configureAdapter = (fake) => adapters.push(fake);
    const onInitializationError = vi.fn();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      onInitializationError,
    });
    await host.currentRevision();
    const [lost] = adapters;
    lost.ignoredKinds.add('current-authority');
    lost.ping.mockImplementation(() => true);
    await vi.advanceTimersByTimeAsync(1);
    const authority = host.authority?.current();

    await vi.advanceTimersByTimeAsync(
      COORDINATOR_CONNECT_TIMEOUT_MS + PING_TIMEOUT_MS
    );

    expect(lost.ping).toHaveBeenCalledOnce();
    expect(lost.dispose).toHaveBeenCalledOnce();
    expect(adapters).toHaveLength(2);
    await expect(authority).resolves.toMatchObject({
      generation: TEST_AUTHORITY_GENERATION,
    });
    expect(onInitializationError).not.toHaveBeenCalled();
    host.dispose();
  });

  it('keeps a hidden page waiting on a lost connection until it can connect again', async () => {
    vi.useFakeTimers();
    const visibility = vi.spyOn(document, 'visibilityState', 'get');
    const adapters: FakePageAdapter[] = [];
    configureAdapter = (fake) => adapters.push(fake);
    const onInitializationError = vi.fn();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      onInitializationError,
    });
    await host.currentRevision();
    const [lost] = adapters;
    lost.ignoredKinds.add('current-authority');
    lost.ping.mockImplementation(() => true);
    visibility.mockReturnValue('hidden');
    await vi.advanceTimersByTimeAsync(1);
    const settled = vi.fn();
    const authority = host.authority?.current().finally(settled);

    await vi.advanceTimersByTimeAsync(60 * 60_000);
    expect(settled).not.toHaveBeenCalled();
    expect(adapters).toHaveLength(1);

    visibility.mockReturnValue('visible');
    document.dispatchEvent(new Event('visibilitychange'));
    await vi.advanceTimersByTimeAsync(PING_TIMEOUT_MS);
    await expect(authority).resolves.toMatchObject({
      generation: TEST_AUTHORITY_GENERATION,
    });
    expect(adapters).toHaveLength(2);
    expect(onInitializationError).not.toHaveBeenCalled();
    visibility.mockRestore();
    host.dispose();
  });

  it('ends an authority read whose host is disposed while hidden', async () => {
    vi.useFakeTimers();
    const visibility = vi.spyOn(document, 'visibilityState', 'get');
    const adapters: FakePageAdapter[] = [];
    configureAdapter = (fake) => adapters.push(fake);
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    await host.currentRevision();
    const [lost] = adapters;
    lost.ignoredKinds.add('current-authority');
    lost.ping.mockImplementation(() => true);
    visibility.mockReturnValue('hidden');
    await vi.advanceTimersByTimeAsync(1);
    const failed = vi.fn();
    const authority = host.authority?.current().catch(failed);
    await vi.advanceTimersByTimeAsync(
      COORDINATOR_CONNECT_TIMEOUT_MS + PING_TIMEOUT_MS
    );
    expect(lost.ping).toHaveBeenCalledOnce();
    expect(failed).not.toHaveBeenCalled();

    host.dispose();
    await vi.advanceTimersByTimeAsync(0);
    expect(failed).toHaveBeenCalledOnce();
    await authority;
    visibility.mockRestore();
  });

  it('ends an authority read a ready owner never answers', async () => {
    vi.useFakeTimers();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      requestTimeoutMs: 10,
      initializationTimeoutMs: 10,
    });
    await host.currentRevision();
    const adapter = requireAdapter();
    const asked = adapter.authorityRequests.length;
    adapter.ignoredKinds.add('current-authority');
    const ended = expect(host.authority?.current()).rejects.toMatchObject({
      errorCode: 'request-timeout',
    });
    await vi.advanceTimersByTimeAsync(11 * UNANSWERED_AUTHORITY_READS);
    await ended;
    expect(adapter.authorityRequests).toHaveLength(
      asked + UNANSWERED_AUTHORITY_READS
    );
    host.dispose();
  });

  it.each(['current-revision', 'inspect-mutations'] as const)(
    'times out a hung %s request',
    async (kind) => {
      vi.useFakeTimers();
      configureAdapter = (fake) => fake.ignoredKinds.add(kind);
      const host = createWorkerCacheHost({
        scope: 'scope-1',
        requestTimeoutMs: 10,
      });

      const revision =
        kind === 'inspect-mutations'
          ? host.inspectMutations!()
          : host.currentRevision();
      const revisionRejected = expect(revision).rejects.toThrow(
        `cache worker timeout: ${kind}`
      );

      await vi.advanceTimersByTimeAsync(11);
      await revisionRejected;
      expect(requireAdapter().requests.map(({ kind }) => kind)).toEqual([
        'init',
        kind,
      ]);
      host.dispose();
      expect(vi.getTimerCount()).toBe(0);
    }
  );

  it('asks the next owner when owners are lost during the first handshake, and keeps its callers waiting', async () => {
    configureAdapter = (fake) => fake.ignoredKinds.add('init');
    const onInitializationError = vi.fn();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      onInitializationError,
    });
    const affected: number[][] = [];
    host.onOpsAffected((keys) => affected.push(keys));

    const authority = host.authority?.current();
    const read = host.readQuery({ opKey: 44, query: 'query Read { user }' });
    const mutation = host.enqueueOptimisticMutation(
      {
        generation: TEST_AUTHORITY_GENERATION,
        uuid: '00000000-0000-4000-8000-000000000100',
        query: 'mutation Update { update }',
        data: { update: true },
      },
      { owner: 'runner', nowMs: 1, leaseExpiresAtMs: 101 }
    );
    const adapter = requireAdapter();
    const sent = () => adapter.requests.map(({ kind }) => kind);
    await vi.waitFor(() => expect(sent()).toEqual(['init']));
    adapter.reject(1, 'owner epoch 1 was lost', 'owner-epoch-lost');
    await vi.waitFor(() => expect(sent()).toEqual(['init', 'init']));
    adapter.replace(2);
    // The owner answers the first half of the handshake, and is lost.
    adapter.ignoredKinds.add('current-authority');
    adapter.respond(2, null);
    await vi.waitFor(() => expect(adapter.authorityRequests).toHaveLength(1));
    adapter.reject(3, 'owner epoch 2 was lost', 'owner-epoch-lost');
    await vi.waitFor(() => expect(sent()).toEqual(['init', 'init', 'init']));
    adapter.replace(3);
    adapter.ignoredKinds.clear();
    adapter.respond(4, null);

    await expect(read).resolves.toEqual({ kind: 'miss' });
    await expect(mutation).resolves.toBeDefined();
    await expect(authority).resolves.toMatchObject({
      generation: TEST_AUTHORITY_GENERATION,
    });
    expect(
      sent().filter(
        (kind) => kind === 'read' || kind === 'enqueue-optimistic-mutation'
      )
    ).toEqual(['read', 'enqueue-optimistic-mutation']);
    expect(affected).toEqual([]);
    expect(onInitializationError).not.toHaveBeenCalled();
    host.dispose();
  });

  it('answers an authority read from the next owner when this one is lost', async () => {
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    await host.currentRevision();
    const adapter = requireAdapter();
    adapter.ignoredKinds.add('current-authority');
    const authority = host.authority?.current();
    await vi.waitFor(() => expect(adapter.authorityRequests).toHaveLength(2));
    adapter.reject(
      adapter.authorityRequests.at(-1)?.id ?? 0,
      'engine drained before delivering its response',
      'owner-epoch-lost'
    );
    adapter.ignoredKinds.clear();
    adapter.replace(2);

    await expect(authority).resolves.toMatchObject({
      generation: TEST_AUTHORITY_GENERATION,
    });
    host.dispose();
  });

  it('keeps sending writes to the coordinator when a draining owner refuses one', async () => {
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    const generations = vi.fn();
    host.onCacheGenerationChanged(generations);
    await host.readQuery({ opKey: 7, query: 'query Seven { seven }' });
    const adapter = requireAdapter();
    const write = () =>
      host.writeQuery({
        generation: TEST_AUTHORITY_GENERATION,
        query: 'query Value { value }',
        data: { value: 'one' },
      });

    adapter.options.onCacheReadAvailabilityChanged?.('waiting');
    adapter.ignoredKinds.add('write');
    const refused = write();
    const rejected = expect(refused).rejects.toMatchObject({
      errorCode: 'owner-epoch-lost',
    });
    await vi.waitFor(() => expect(adapter.requests.at(-1)?.kind).toBe('write'));
    adapter.reject(
      adapter.requests.at(-1)?.id ?? 0,
      'cache engine is draining',
      'owner-epoch-lost'
    );
    await rejected;

    adapter.ignoredKinds.clear();
    await expect(write()).resolves.toBeDefined();
    adapter.replace(2);
    await host.currentRevision();
    expect(generations).toHaveBeenCalledExactlyOnceWith({
      storage: 'preserved',
      queue: 'preserved',
    });
    host.dispose();
  });

  it('refuses an authority read waiting for the next owner once the host is disposed', async () => {
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    await host.currentRevision();
    const adapter = requireAdapter();
    adapter.ignoredKinds.add('current-authority');
    const authority = host.authority?.current();
    const refused = expect(authority).rejects.toMatchObject({
      errorCode: 'host-disposed',
    });
    await vi.waitFor(() => expect(adapter.authorityRequests).toHaveLength(2));
    adapter.reject(
      adapter.authorityRequests.at(-1)?.id ?? 0,
      'owner epoch 1 was lost',
      'owner-epoch-lost'
    );
    // Let the read start its wait.
    await new Promise((resolve) => setTimeout(resolve, 0));
    host.dispose();
    await refused;
  });

  it('suppresses replacement notification while an original init is queued', async () => {
    configureAdapter = (fake) => fake.ignoredKinds.add('init');
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    const affected: number[][] = [];
    host.onOpsAffected((keys) => affected.push(keys));

    const read = host.readQuery({ opKey: 5, query: 'query Read { user }' });
    const adapter = requireAdapter();
    await vi.waitFor(() => expect(adapter.requests).toHaveLength(1));
    adapter.replace(2);
    adapter.respond(1, null);
    await expect(read).resolves.toEqual({ kind: 'miss' });

    expect(affected).toEqual([]);
    expect(adapter.requests.map(({ id, kind }) => [id, kind])).toEqual([
      [1, 'init'],
      [3, 'read'],
    ]);
    host.dispose();
  });

  it('times out read-only RPC without timing out or replaying mutations', async () => {
    vi.useFakeTimers();
    configureAdapter = (fake) => {
      fake.ignoredKinds.add('read');
      fake.ignoredKinds.add('enqueue-optimistic-mutation');
    };
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      requestTimeoutMs: 10,
    });

    const read = host.readQuery({ query: 'query Read { user { id } }' });
    const mutation = host.enqueueOptimisticMutation(
      {
        generation: TEST_AUTHORITY_GENERATION,
        uuid: '00000000-0000-4000-8000-000000000006',
        query: 'mutation Rename { rename { id } }',
        data: { rename: { id: 'doc-1' } },
      },
      { owner: 'runner', nowMs: 123, leaseExpiresAtMs: 1_123 }
    );
    const readResult = expect(read).rejects.toThrow(
      'cache worker timeout: read'
    );
    let mutationSettled = false;
    void mutation.then(
      () => {
        mutationSettled = true;
      },
      () => {
        mutationSettled = true;
      }
    );

    await vi.advanceTimersByTimeAsync(11);
    await readResult;
    expect(mutationSettled).toBe(false);
    const adapter = requireAdapter();
    expect(
      adapter.requests.filter(
        (request) => request.kind === 'enqueue-optimistic-mutation'
      )
    ).toHaveLength(1);

    const mutationRequest = adapter.requests.find(
      (request) => request.kind === 'enqueue-optimistic-mutation'
    );
    adapter.respond(mutationRequest?.id as number, {
      ...EMPTY_WRITE,
      transactionId: '1',
      initialClaim: { kind: 'not-runnable' },
    });
    await expect(mutation).resolves.toEqual(
      expect.objectContaining({ transactionId: '1' })
    );
    expect(
      adapter.requests.filter(
        (request) => request.kind === 'enqueue-optimistic-mutation'
      )
    ).toHaveLength(1);
    host.dispose();
  });

  it('rejects old-epoch requests and never replays reads or durable mutations', async () => {
    configureAdapter = (fake) => {
      fake.ignoredKinds.add('read');
      fake.ignoredKinds.add('enqueue-optimistic-mutation');
    };
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    const affected: number[][] = [];
    host.onOpsAffected((keys) => affected.push(keys));
    await host.clear();

    const read = host.readQuery({ opKey: 44, query: 'query Read { user }' });
    const mutation = host.enqueueOptimisticMutation(
      {
        generation: TEST_AUTHORITY_GENERATION,
        uuid: '00000000-0000-4000-8000-000000000100',
        query: 'mutation Update { update }',
        data: { update: true },
      },
      { owner: 'runner', nowMs: 1, leaseExpiresAtMs: 101 }
    );
    const readRejected = expect(read).rejects.toThrow('owner epoch 1 was lost');
    const mutationRejected = expect(mutation).rejects.toThrow(
      'owner epoch 1 was lost'
    );
    const adapter = requireAdapter();
    await vi.waitFor(() =>
      expect(
        adapter.requests.filter(
          (request) =>
            request.kind === 'read' ||
            request.kind === 'enqueue-optimistic-mutation'
        )
      ).toHaveLength(2)
    );
    const oldEpochRequests = adapter.requests.filter(
      (request) =>
        request.kind === 'read' ||
        request.kind === 'enqueue-optimistic-mutation'
    );
    for (const request of oldEpochRequests) {
      adapter.reject(request.id, 'owner epoch 1 was lost', 'owner-epoch-lost');
    }
    await Promise.all([readRejected, mutationRejected]);

    adapter.replace(2);
    await vi.waitFor(() =>
      expect(
        adapter.requests.filter(({ kind }) => kind === 'init')
      ).toHaveLength(2)
    );
    expect(affected).toEqual([]);

    expect(
      adapter.requests.filter((request) => request.kind === 'init')
    ).toHaveLength(2);
    expect(
      adapter.requests.filter(
        (request) =>
          request.kind === 'read' ||
          request.kind === 'enqueue-optimistic-mutation'
      )
    ).toEqual(oldEpochRequests);
    host.dispose();
  });

  it('notifies a successfully registered key whose old-epoch reread was rejected', async () => {
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    const affected: number[][] = [];
    host.onOpsAffected((keys) => affected.push(keys));
    await host.clear();
    await Promise.all([
      host.readQuery({ opKey: 7, query: 'query Seven { seven }' }),
      host.readQuery({ opKey: 9, query: 'query Nine { nine }' }),
    ]);
    const adapter = requireAdapter();
    adapter.ignoredKinds.add('read');

    const reread = host.readQuery({
      opKey: 7,
      query: 'query SlowSeven { seven }',
    });
    await vi.waitFor(() =>
      expect(
        adapter.requests.filter(
          (request) =>
            request.kind === 'read' && request.query.includes('SlowSeven')
        )
      ).toHaveLength(1)
    );
    const request = adapter.requests.find(
      (candidate) =>
        candidate.kind === 'read' && candidate.query.includes('SlowSeven')
    );
    adapter.reject(
      request?.id as number,
      'owner epoch 1 was lost',
      'owner-epoch-lost'
    );
    await expect(reread).rejects.toMatchObject({
      errorCode: 'owner-epoch-lost',
    });

    adapter.replace(2);
    await vi.waitFor(() => expect(affected).toEqual([[7, 9]]));
    expect(
      adapter.requests.filter(
        (candidate) =>
          candidate.kind === 'read' && candidate.query.includes('SlowSeven')
      )
    ).toHaveLength(1);
    host.dispose();
  });

  it('notifies only registered active operations and deduplicates replacement epochs', async () => {
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    const affected: number[][] = [];
    const unsubscribe = host.onOpsAffected((keys) => affected.push(keys));
    await host.clear();

    await Promise.all([
      host.readQuery({ opKey: 7, query: 'query Seven { seven }' }),
      host.writeQuery({
        generation: TEST_AUTHORITY_GENERATION,
        opKey: 9,
        registerDependencies: true,
        query: 'query Nine { nine }',
        data: { nine: 9 },
      }),
      host.readQuery({ query: 'query Untracked { untracked }' }),
    ]);
    const adapter = requireAdapter();
    adapter.replace(2);
    await vi.waitFor(() => expect(affected).toEqual([[7, 9]]));

    await host.teardown(7);
    await host.readQuery({ opKey: 9, query: 'query NineAgain { nine }' });
    adapter.replace(2);
    adapter.replace(1);
    adapter.replace(3);
    adapter.replace(3);
    await vi.waitFor(() => expect(affected).toEqual([[7, 9], [9]]));

    await Promise.all([
      host.readQuery({ opKey: 9, query: 'query NineThird { nine }' }),
      host.readQuery({ opKey: 7, query: 'query SevenAgain { seven }' }),
    ]);
    adapter.replace(4);
    await vi.waitFor(() => expect(affected).toEqual([[7, 9], [9], [9, 7]]));
    unsubscribe();

    expect(affected).toEqual([[7, 9], [9], [9, 7]]);
    host.dispose();
  });

  it('notifies a resubscribing observer only once per engine replacement', async () => {
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    await host.currentRevision();
    let notifications = 0;
    let unsubscribe = () => {};
    const subscribe = () => {
      unsubscribe = host.onCacheGenerationChanged(() => {
        notifications += 1;
        unsubscribe();
        // Bound the regression so a live-Set loop fails instead of hanging.
        if (notifications < 3) subscribe();
      });
    };
    subscribe();

    requireAdapter().replace(2);
    expect(notifications).toBe(1);
    unsubscribe();
    host.dispose();
  });

  it.each([
    ['opened-existing', 'preserved', 'preserved'],
    ['opened-existing', 'preserved', 'reset'],
    ['opened-new', 'reset', 'reset'],
    ['reset-incompatible', 'reset', 'reset'],
    ['reset-corrupt', 'reset', 'preserved'],
    ['reset-storage-uncertain', 'reset', 'reset'],
    ['reset-storage-uncertain', 'reset', 'preserved'],
  ] as const)(
    'invalidates engine dependencies but reports %s storage as %s with its queue %s',
    async (openOutcome, storage, queue) => {
      const host = createWorkerCacheHost({ scope: 'scope-1' });
      const generations = vi.fn();
      const affected = vi.fn();
      const unsubscribe = host.onCacheGenerationChanged(generations);
      host.onOpsAffected(affected);
      await host.readQuery({ opKey: 7, query: 'query Seven { seven }' });
      const adapter = requireAdapter();
      adapter.replace(2, openOutcome, queue);
      await vi.waitFor(() => expect(affected).toHaveBeenCalledWith([7]));
      expect(generations).toHaveBeenCalledExactlyOnceWith({ storage, queue });
      expect(adapter.requests.filter((r) => r.kind === 'init')).toHaveLength(2);
      adapter.replace(2, 'reset-corrupt');
      adapter.replace(1, 'reset-corrupt');
      expect(generations).toHaveBeenCalledOnce();
      unsubscribe();
      adapter.replace(3, openOutcome);
      expect(generations).toHaveBeenCalledOnce();
      host.dispose();
    }
  );

  it.each(
    [[], ['note'], ['channel', 'dm']].map((searchChangedBuckets) => ({
      searchChangedBuckets,
    }))
  )(
    'forwards hydration search metadata $searchChangedBuckets',
    async ({ searchChangedBuckets }) => {
      const host = createWorkerCacheHost({ scope: 'scope-1' });
      const listener = vi.fn();
      host.onCacheChanged(listener, { includeHydration: true });
      await host.currentRevision();
      requireAdapter().push({
        kind: 'cache-hydrated',
        revision: INITIAL_CACHE_REVISION,
        searchChangedBuckets,
      });
      expect(listener).toHaveBeenCalledWith(INITIAL_CACHE_REVISION, {
        searchChangedBuckets,
      });
      host.dispose();
    }
  );

  it.each(
    [[], ['note']].map((searchChangedBuckets) => ({ searchChangedBuckets }))
  )(
    'forwards query-write metadata and ignores it on reset: $searchChangedBuckets',
    async ({ searchChangedBuckets }) => {
      const host = createWorkerCacheHost({ scope: 'scope-1' });
      const listener = vi.fn();
      host.onCacheChanged(listener);
      await host.currentRevision();
      requireAdapter().push({
        kind: 'cache-changed',
        revision: INITIAL_CACHE_REVISION,
        searchChangedBuckets,
      });
      expect(listener).toHaveBeenLastCalledWith(INITIAL_CACHE_REVISION, {
        searchChangedBuckets,
      });
      requireAdapter().push({
        kind: 'cache-changed',
        revision: INITIAL_CACHE_REVISION,
        searchChangedBuckets,
        reset: true,
      });
      expect(listener).toHaveBeenLastCalledWith(INITIAL_CACHE_REVISION);
      host.dispose();
    }
  );

  it('delivers hydration only to opted-in subscribers and cleans them up', async () => {
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    const foreground = vi.fn();
    const quickAccess = vi.fn();
    const operations = vi.fn();
    host.onCacheChanged(foreground);
    host.onOpsAffected(operations);
    const unsubscribe = host.onCacheChanged(quickAccess, {
      includeHydration: true,
    });
    await host.currentRevision();
    const adapter = requireAdapter();
    adapter.push({ kind: 'cache-hydrated', revision: INITIAL_CACHE_REVISION });
    expect(quickAccess).toHaveBeenCalledOnce();
    expect(foreground).not.toHaveBeenCalled();
    expect(operations).not.toHaveBeenCalled();
    adapter.push({ kind: 'cache-changed', revision: INITIAL_CACHE_REVISION });
    expect(quickAccess).toHaveBeenCalledTimes(2);
    expect(foreground).toHaveBeenCalledOnce();
    unsubscribe();
    adapter.push({ kind: 'cache-hydrated', revision: INITIAL_CACHE_REVISION });
    expect(quickAccess).toHaveBeenCalledTimes(2);
    host.onCacheChanged(quickAccess, { includeHydration: true });
    host.dispose();
    adapter.push({ kind: 'cache-hydrated', revision: INITIAL_CACHE_REVISION });
    expect(quickAccess).toHaveBeenCalledTimes(2);
  });

  it('strictly filters pushes to the exact client operation prefix', async () => {
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    const affected: number[][] = [];
    const cacheChanges = vi.fn();
    const settlements: unknown[] = [];
    host.onOpsAffected((keys) => affected.push(keys));
    host.onCacheChanged(cacheChanges);
    host.onMutationSettled((settlement) => settlements.push(settlement));
    await host.clear();

    const adapter = requireAdapter();
    adapter.push({
      kind: 'ops-affected',
      opIds: [
        `${CLIENT_ID}:7`,
        `${CLIENT_ID}:7`,
        `foreign:${CLIENT_ID}:8`,
        `${CLIENT_ID}0:9`,
        `${CLIENT_ID}:1e3`,
        `${CLIENT_ID}:0x10`,
        `${CLIENT_ID}:NaN`,
        `${CLIENT_ID}:9007199254740992`,
        `${CLIENT_ID}:007`,
        `${CLIENT_ID}:-0`,
        `${CLIENT_ID}:not-a-number`,
        `${CLIENT_ID}:`,
        `${CLIENT_ID}:12`,
      ],
      keys: ['User:1'],
    });
    adapter.push({ kind: 'ops-affected', opIds: [7], keys: [] });
    adapter.push({
      kind: 'cache-changed',
      revision: INITIAL_CACHE_REVISION,
    });
    adapter.push({
      kind: 'mutation-settled',
      settlement: { transactionId: '3', status: 'committed' },
    });

    expect(affected).toEqual([[7, 12]]);
    expect(cacheChanges).toHaveBeenCalledOnce();
    expect(settlements).toEqual([{ transactionId: '3', status: 'committed' }]);
    host.dispose();
  });

  it('delivers each changed channel to every subscriber left', async () => {
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    const first = vi.fn();
    const second = vi.fn();
    const affected = vi.fn();
    const stop = host.onChannelChanged(first);
    host.onChannelChanged(second);
    host.onOpsAffected(affected);
    await host.clear();

    const adapter = requireAdapter();
    const changes = [
      { channelId: 'c1', kind: 'changed' as const },
      { channelId: 'c2', kind: 'evicted' as const },
    ];
    adapter.push({ kind: 'channels-changed', changes });
    expect(first.mock.calls).toEqual(changes.map((change) => [change]));
    expect(second.mock.calls).toEqual(first.mock.calls);

    stop();
    adapter.push({
      kind: 'channels-changed',
      changes: [{ channelId: 'c1', kind: 'reset' }],
    });
    expect(first).toHaveBeenCalledTimes(2);
    expect(second).toHaveBeenLastCalledWith({ channelId: 'c1', kind: 'reset' });
    expect(affected).not.toHaveBeenCalled();
    host.dispose();
  });

  it('reports initialization failure once, settles callers, and closes transport', async () => {
    vi.useFakeTimers();
    configureAdapter = (fake) => {
      fake.errors.set('init', 'OPFS initialization failed');
    };
    const onInitializationError = vi.fn();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      requestTimeoutMs: 10,
      onInitializationError,
    });

    const read = host.readQuery({ query: 'query Read { user }' });
    const write = host.writeQuery({
      generation: TEST_AUTHORITY_GENERATION,
      query: 'query Read { user }',
      data: { user: null },
    });
    const readRejected = expect(read).rejects.toThrow(
      'OPFS initialization failed'
    );
    const writeRejected = expect(write).rejects.toThrow(
      'OPFS initialization failed'
    );
    await vi.runAllTimersAsync();
    await Promise.all([readRejected, writeRejected]);

    const adapter = requireAdapter();
    adapter.protocolError(new Error('late coordinator error'));
    adapter.reject(1, 'late initialization response');

    expect(onInitializationError).toHaveBeenCalledOnce();
    expect(onInitializationError).toHaveBeenCalledWith(
      expect.objectContaining({ message: 'OPFS initialization failed' })
    );
    expect(adapter.dispose).toHaveBeenCalledOnce();
    expect(adapter.dispose).toHaveBeenCalledWith({
      graceful: false,
      preserveDatabase: true,
    });
    expect(vi.getTimerCount()).toBe(0);
    host.dispose();
    expect(adapter.dispose).toHaveBeenCalledOnce();
  });

  it('a lost connection keeps the database and rejects admitted mutations once', async () => {
    configureAdapter = (fake) => {
      fake.ignoredKinds.add('enqueue-optimistic-mutation');
    };
    localStorage.setItem('graphql-cache:scope', 'scope-1');
    const onInitializationError = vi.fn();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      onInitializationError,
    });
    const affected = vi.fn();
    host.onOpsAffected(affected);
    await host.clear();
    const adapter = requireAdapter();
    const mutation = host.enqueueOptimisticMutation(
      {
        generation: TEST_AUTHORITY_GENERATION,
        uuid: '00000000-0000-4000-8000-000000000100',
        query: 'mutation Update { update }',
        data: { update: true },
      },
      { owner: 'runner', nowMs: 1, leaseExpiresAtMs: 101 }
    );
    const transportError = new Error('coordinator MessagePort messageerror');
    const mutationRejected = expect(mutation).rejects.toMatchObject({
      message: expect.stringContaining('coordinator MessagePort messageerror'),
      errorCode: 'admitted-enqueue-uncertain',
      cause: new CacheHostFailedError(transportError),
    });
    await vi.waitFor(() =>
      expect(
        adapter.requests.filter(
          (request) => request.kind === 'enqueue-optimistic-mutation'
        )
      ).toHaveLength(1)
    );

    adapter.terminalError(transportError);
    await mutationRejected;
    adapter.terminalError(new Error('duplicate terminal callback'));
    adapter.replace(2);

    expect(onInitializationError).toHaveBeenCalledOnce();
    expect(adapter.dispose).toHaveBeenCalledOnce();
    expect(adapter.dispose).toHaveBeenCalledWith({
      graceful: false,
      preserveDatabase: true,
    });
    expect(localStorage.getItem('graphql-cache:scope')).toBe('scope-1');
    expect(affected).not.toHaveBeenCalled();
    expect(
      adapter.requests.filter(
        (request) => request.kind === 'enqueue-optimistic-mutation'
      )
    ).toHaveLength(1);
    await expect(host.clear()).rejects.toThrow(
      'coordinator MessagePort messageerror'
    );
  });

  it('pauses while another context holds the database and serves again from a later engine', async () => {
    configureAdapter = (fake) => {
      fake.ignoredKinds.add('init');
    };
    localStorage.setItem('graphql-cache:scope', 'scope-1');
    const onInitializationError = vi.fn();
    const onUnavailable = vi.fn();
    const onAvailable = vi.fn();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      onInitializationError,
      onUnavailable,
      onAvailable,
    });
    const generations = vi.fn();
    host.onCacheGenerationChanged(generations);
    const refused = Promise.all(
      [
        host.readQuery({ query: 'query Q { q }' }),
        host.writeQuery({
          generation: TEST_AUTHORITY_GENERATION,
          query: 'query Q { q }',
          data: { q: 1 },
        }),
      ].map((request) =>
        expect(request).rejects.toMatchObject({
          errorCode: 'owner-lock-unavailable',
        })
      )
    );
    await vi.waitFor(() =>
      expect(requireAdapter().requests.map(({ kind }) => kind)).toContain(
        'init'
      )
    );
    const adapter = requireAdapter();

    adapter.unavailable(
      'cache database owner lock is held by another context',
      'holder-kept'
    );

    await refused;
    expect(host).toMatchObject({ disabled: true, paused: true });
    // The coordinator's reason reaches the page, to be logged.
    expect(onUnavailable).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({
        name: 'CacheUnavailableError',
        errorCode: 'owner-lock-unavailable',
        unavailableReason: 'holder-kept',
        phase: 'initialization',
      })
    );
    expect(adapter.dispose).not.toHaveBeenCalled();
    expect(onInitializationError).not.toHaveBeenCalled();
    const before = adapter.requests.length;
    for (const request of [
      () => host.readQuery({ query: 'query Q { q }' }),
      () => host.clear(),
      () => host.currentRevision(),
    ])
      await expect(request()).rejects.toMatchObject({
        errorCode: 'owner-lock-unavailable',
      });
    expect(adapter.requests).toHaveLength(before);
    adapter.unavailable('duplicate notice');
    expect(onUnavailable).toHaveBeenCalledOnce();

    // The engine that opens later answers the handshake the coordinator kept.
    adapter.ignoredKinds.clear();
    adapter.respond(
      adapter.requests.find(({ kind }) => kind === 'init')?.id ?? -1,
      null
    );

    await vi.waitFor(() => expect(onAvailable).toHaveBeenCalledOnce());
    expect(host).toMatchObject({ disabled: false, paused: false });
    await expect(host.readQuery({ query: 'query Q { q }' })).resolves.toEqual({
      kind: 'miss',
    });
    expect(localStorage.getItem('graphql-cache:scope')).toBe('scope-1');
    host.dispose();
  });

  it.each([
    [['preserved', 'preserved'], 'preserved'],
    [['reset', 'preserved'], 'reset'],
    [['preserved', 'reset'], 'reset'],
  ] as const)(
    'tells of two engines that opened during an outage, with their queues %s, as one whose queue was %s',
    async ([first, second], queue) => {
      const host = createWorkerCacheHost({ scope: 'scope-1' });
      const generations = vi.fn();
      host.onCacheGenerationChanged(generations);
      await host.currentRevision();
      const adapter = requireAdapter();

      adapter.unavailable('recovery fails', 'recovery-failed');
      adapter.ignoredKinds.add('init');
      adapter.replace(2, 'reset-storage-uncertain', first);
      adapter.replace(3, 'opened-existing', second);
      expect(generations).not.toHaveBeenCalled();
      const init = await vi.waitFor(() => {
        const request = adapter.requests.at(-1);
        expect(request?.kind).toBe('init');
        return request;
      });
      adapter.respond(init?.id ?? -1, null);

      await vi.waitFor(() =>
        expect(generations).toHaveBeenCalledExactlyOnceWith({
          storage: 'reset',
          queue,
        })
      );
      host.dispose();
    }
  );

  it('tells of a settlement while paused, and reports its owner ready once it can be read', async () => {
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    const settled = vi.fn();
    host.onMutationSettled(settled);
    await host.currentRevision();
    const adapter = requireAdapter();
    adapter.unavailable('recovery fails', 'recovery-failed');
    const ready = vi.fn(() => host.currentRevision());
    host.onOwnerReady?.(ready);
    adapter.ignoredKinds.add('init');
    adapter.replace(2);
    await vi.waitFor(() => expect(adapter.requests.at(-1)?.kind).toBe('init'));

    const settlement = {
      mutationUuid: 'create-1',
      transactionId: 'tx-1',
      status: 'committed' as const,
    };
    adapter.push({ kind: 'mutation-settled', settlement });
    expect(settled).toHaveBeenCalledExactlyOnceWith(settlement);
    await expect(host.currentRevision()).rejects.toMatchObject({
      name: 'CacheUnavailableError',
    });
    expect(ready).not.toHaveBeenCalled();

    adapter.respond(adapter.requests.at(-1)?.id ?? -1, null);
    await vi.waitFor(() => expect(ready).toHaveBeenCalledOnce());
    await expect(ready.mock.results[0]?.value).resolves.toBeDefined();
    host.dispose();
  });

  it('tells what an engine that opens after an outage did to the database only once it serves', async () => {
    const onUnavailable = vi.fn();
    const onAvailable = vi.fn();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      onUnavailable,
      onAvailable,
    });
    const order: string[] = [];
    onAvailable.mockImplementation(() => order.push('available'));
    host.onCacheGenerationChanged(({ storage }) => order.push(storage));
    const affected = vi.fn();
    host.onOpsAffected(affected);
    await host.readQuery({ opKey: 7, query: 'query Seven { seven }' });
    const adapter = requireAdapter();

    adapter.unavailable('recovery fails', 'recovery-failed');
    expect(onUnavailable).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({
        unavailableReason: 'recovery-failed',
        phase: 'operation',
      })
    );
    adapter.ignoredKinds.add('init');
    adapter.replace(2, 'reset-corrupt');
    await vi.waitFor(() => expect(adapter.requests.at(-1)?.kind).toBe('init'));
    expect(order).toEqual([]);
    expect(affected).not.toHaveBeenCalled();

    adapter.respond(adapter.requests.at(-1)?.id ?? -1, null);

    await vi.waitFor(() => expect(affected).toHaveBeenCalledWith([7]));
    expect(order).toEqual(['available', 'reset']);
    host.dispose();
  });

  it('reads again what was asked while an engine that ends an outage was still opening', async () => {
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    const affected = vi.fn();
    host.onOpsAffected(affected);
    await host.currentRevision();
    const adapter = requireAdapter();
    adapter.unavailable('recovery fails', 'recovery-failed');
    adapter.ignoredKinds.add('init');
    adapter.replace(2);
    await vi.waitFor(() => expect(adapter.requests.at(-1)?.kind).toBe('init'));

    // Served by the network: the cache is still off for it.
    await host
      .readQuery({ opKey: 7, query: 'query Seven { seven }' })
      .catch(() => undefined);
    adapter.respond(adapter.requests.at(-1)?.id ?? -1, null);

    await vi.waitFor(() => expect(affected).toHaveBeenCalledWith([7]));
    host.dispose();
  });

  it('holds the outcome of a mutation through an outage', async () => {
    configureAdapter = (fake) => fake.ignoredKinds.add('init');
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    const read = expect(
      host.readQuery({ query: 'query Q { q }' })
    ).rejects.toMatchObject({ errorCode: 'owner-lock-unavailable' });
    await vi.waitFor(() => expect(requireAdapter().requests).toHaveLength(1));
    const adapter = requireAdapter();
    adapter.unavailable('another app version holds the database');
    await read;

    const settled = vi.fn();
    const outcome = host
      .rollbackOptimisticWrite(
        '1',
        { owner: 'runner', generation: '1' },
        'refused by the server'
      )
      .then(settled, settled);
    await Promise.resolve();
    expect(settled).not.toHaveBeenCalled();
    adapter.ignoredKinds.clear();
    adapter.respond(adapter.requests[0]?.id ?? -1, null);

    await outcome;
    expect(adapter.requests.map(({ kind }) => kind)).toContain(
      'rollback-optimistic-write'
    );
    expect(settled).toHaveBeenCalledWith(EMPTY_WRITE);
    host.dispose();
  });

  it('keeps serving when one request is refused because the database is unavailable', async () => {
    const onInitializationError = vi.fn();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      onInitializationError,
    });
    await host.clear();
    const adapter = requireAdapter();
    adapter.ignoredKinds.add('read');
    const read = host.readQuery({ query: 'query Q { q }' });
    await vi.waitFor(() => expect(adapter.requests.at(-1)?.kind).toBe('read'));

    adapter.reject(
      adapter.requests.at(-1)?.id ?? -1,
      'cache database owner lock is held by another context',
      'owner-lock-unavailable'
    );

    await expect(read).rejects.toMatchObject({
      errorCode: 'owner-lock-unavailable',
    });
    expect(onInitializationError).not.toHaveBeenCalled();
    expect(adapter.dispose).not.toHaveBeenCalled();
    host.dispose();
  });

  it('connects again when the coordinator stops answering', async () => {
    vi.useFakeTimers();
    const adapters: FakePageAdapter[] = [];
    configureAdapter = (fake) => adapters.push(fake);
    const onInitializationError = vi.fn();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      onInitializationError,
    });
    await host.currentRevision();
    const [lost] = adapters;
    lost.ignoredKinds.add('read');
    lost.ping.mockImplementation(() => true);
    await vi.advanceTimersByTimeAsync(1);
    const read = expect(
      host.readQuery({ query: 'query Q { q }' })
    ).rejects.toEqual(new CacheRequestTimeoutError('read'));

    await vi.advanceTimersByTimeAsync(10_000);
    await read;
    expect(lost.ping).toHaveBeenCalledOnce();
    await vi.advanceTimersByTimeAsync(PING_TIMEOUT_MS);

    expect(lost.dispose).toHaveBeenCalledOnce();
    expect(adapters).toHaveLength(2);
    await expect(host.readQuery({ query: 'query Q { q }' })).resolves.toEqual({
      kind: 'miss',
    });
    expect(onInitializationError).not.toHaveBeenCalled();
    host.dispose();
  });

  it('stays connected to a coordinator that answers while its engine is slow', async () => {
    vi.useFakeTimers();
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    await host.currentRevision();
    const adapter = requireAdapter();
    adapter.ignoredKinds.add('read');
    await vi.advanceTimersByTimeAsync(1);
    const read = expect(
      host.readQuery({ query: 'query Q { q }' })
    ).rejects.toEqual(new CacheRequestTimeoutError('read'));

    await vi.advanceTimersByTimeAsync(10_000);
    await read;
    await vi.advanceTimersByTimeAsync(10 * PING_TIMEOUT_MS);

    expect(adapter.ping).toHaveBeenCalledOnce();
    expect(adapter.dispose).not.toHaveBeenCalled();
    host.dispose();
  });

  it('retires quietly and asks the app to reload when a newer build takes over', async () => {
    localStorage.setItem('graphql-cache:scope', 'scope-1');
    const onInitializationError = vi.fn();
    const onSuperseded = vi.fn();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      onInitializationError,
      onSuperseded,
    });
    await host.clear();
    const adapter = requireAdapter();

    adapter.superseded('a newer version of the app took over the local cache');
    adapter.superseded('duplicate notice');

    expect(onSuperseded).toHaveBeenCalledOnce();
    // This build never gets the database back, so recovery must not retry.
    expect(onInitializationError).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({
        errorCode: 'cache-superseded',
        unavailableReason: 'superseded',
        phase: 'operation',
      })
    );
    // Leaving like a navigating page stops the engine without counting as a
    // lost owner, so the newer build opens the same database.
    expect(adapter.dispose).toHaveBeenCalledWith({
      graceful: false,
      preserveDatabase: true,
    });
    // The newer build opens the same database, so the scope is kept.
    expect(localStorage.getItem('graphql-cache:scope')).toBe('scope-1');
    await expect(
      host.readQuery({ query: 'query Q { q }' })
    ).rejects.toMatchObject({ errorCode: 'cache-superseded' });
  });

  it('asks the app to reload when its first handshake is refused for a newer build', async () => {
    configureAdapter = (fake) => fake.ignoredKinds.add('init');
    const onInitializationError = vi.fn();
    const onSuperseded = vi.fn();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      onInitializationError,
      onSuperseded,
    });
    const refused = expect(
      host.readQuery({ query: 'query Q { q }' })
    ).rejects.toMatchObject({ errorCode: 'cache-superseded' });
    await vi.waitFor(() => expect(requireAdapter().requests).toHaveLength(1));
    const adapter = requireAdapter();
    const reason = 'a newer version of the app took over the local cache';

    adapter.reject(adapter.requests[0]?.id ?? -1, reason, 'cache-superseded');
    adapter.superseded(reason);

    await refused;
    expect(onSuperseded).toHaveBeenCalledOnce();
    expect(onInitializationError).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({
        errorCode: 'cache-superseded',
        phase: 'initialization',
      })
    );
  });

  it('retires as superseded when a request is refused for a newer build', async () => {
    localStorage.setItem('graphql-cache:scope', 'scope-1');
    const onInitializationError = vi.fn();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      onInitializationError,
    });
    await host.clear();
    const adapter = requireAdapter();
    adapter.ignoredKinds.add('read');
    const read = host.readQuery({ query: 'query Q { q }' });
    await vi.waitFor(() => expect(adapter.requests.at(-1)?.kind).toBe('read'));

    adapter.reject(
      adapter.requests.at(-1)?.id ?? -1,
      'a newer version of the app took over the local cache',
      'cache-superseded'
    );

    await expect(read).rejects.toMatchObject({ errorCode: 'cache-superseded' });
    expect(onInitializationError).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({ errorCode: 'cache-superseded' })
    );
  });

  it('reports an enqueue in flight at the handover as uncertain, never unsent', async () => {
    localStorage.setItem('graphql-cache:scope', 'scope-1');
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    await host.clear();
    const adapter = requireAdapter();
    adapter.ignoredKinds.add('enqueue-optimistic-mutation');
    adapter.ignoredKinds.add('read');
    const mutation = host.enqueueOptimisticMutation(
      {
        generation: TEST_AUTHORITY_GENERATION,
        uuid: '00000000-0000-4000-8000-000000000101',
        query: 'mutation Update { update }',
        data: { update: true },
      },
      { owner: 'runner', nowMs: 1, leaseExpiresAtMs: 101 }
    );
    const read = host.readQuery({ query: 'query Q { q }' });
    // The newer build replays the queued row, so the page must not send the
    // mutation itself; the read never touched durable state.
    const mutationRejected = expect(mutation).rejects.toMatchObject({
      errorCode: 'admitted-enqueue-uncertain',
    });
    const readRejected = expect(read).rejects.toMatchObject({
      errorCode: 'cache-superseded',
    });
    await vi.waitFor(() =>
      expect(adapter.requests.map(({ kind }) => kind)).toEqual(
        expect.arrayContaining(['enqueue-optimistic-mutation', 'read'])
      )
    );

    adapter.superseded('a newer version of the app took over the local cache');

    await mutationRejected;
    await readRejected;
    expect(localStorage.getItem('graphql-cache:scope')).toBe('scope-1');
  });

  it('reports a lazy adapter-construction failure without leaking a transport', async () => {
    adapterFactory.mockImplementationOnce(() => {
      throw new Error('SharedWorker construction failed');
    });
    const onInitializationError = vi.fn();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      onInitializationError,
    });

    expect(adapterFactory).not.toHaveBeenCalled();
    await expect(host.clear()).rejects.toThrow(
      'SharedWorker construction failed'
    );

    expect(adapterFactory).toHaveBeenCalledOnce();
    expect(onInitializationError).toHaveBeenCalledOnce();
    expect(lastAdapter).toBeUndefined();
    host.dispose();
  });

  it('disposes explicitly with graceful idempotence and drains pending mutation responses', async () => {
    configureAdapter = (fake) => {
      fake.ignoredKinds.add('enqueue-optimistic-mutation');
    };
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    await host.clear();
    const adapter = requireAdapter();
    let finishDrain: (() => void) | undefined;
    const draining = new Promise<void>((resolve) => {
      finishDrain = resolve;
    });
    adapter.dispose.mockImplementationOnce(async () => await draining);
    const mutation = host.enqueueOptimisticMutation(
      {
        generation: TEST_AUTHORITY_GENERATION,
        uuid: '00000000-0000-4000-8000-000000000100',
        query: 'mutation Update { update }',
        data: { update: true },
      },
      { owner: 'runner', nowMs: 1, leaseExpiresAtMs: 101 }
    );
    await vi.waitFor(() =>
      expect(
        adapter.requests.filter(
          (request) => request.kind === 'enqueue-optimistic-mutation'
        )
      ).toHaveLength(1)
    );
    const mutationRequest = adapter.requests.find(
      (request) => request.kind === 'enqueue-optimistic-mutation'
    );

    host.dispose();
    host.dispose();
    expect(adapter.dispose).not.toHaveBeenCalled();
    adapter.respond(mutationRequest?.id as number, {
      ...EMPTY_WRITE,
      transactionId: '4',
      initialClaim: { kind: 'not-runnable' },
    });

    await expect(mutation).resolves.toEqual(
      expect.objectContaining({ transactionId: '4' })
    );
    finishDrain?.();
    await draining;
    expect(adapter.dispose).toHaveBeenCalledOnce();
    expect(adapter.dispose).toHaveBeenCalledWith({ graceful: true });
    await expect(host.clear()).rejects.toThrow(
      'cache worker host was disposed'
    );
  });

  it('leaves with the database kept when disposed before it is ready again', async () => {
    configureAdapter = (fake) => {
      fake.ignoredKinds.add('enqueue-optimistic-mutation');
    };
    localStorage.setItem('graphql-cache:scope', 'scope-1');
    const onInitializationError = vi.fn();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      onInitializationError,
    });
    await host.clear();
    const adapter = requireAdapter();
    const mutation = host.enqueueOptimisticMutation(
      {
        generation: TEST_AUTHORITY_GENERATION,
        uuid: '00000000-0000-4000-8000-000000000100',
        query: 'mutation Update { update }',
        data: { update: true },
      },
      { owner: 'runner', nowMs: 1, leaseExpiresAtMs: 101 }
    );
    await vi.waitFor(() =>
      expect(adapter.requests.map(({ kind }) => kind)).toContain(
        'enqueue-optimistic-mutation'
      )
    );
    adapter.ignoredKinds.add('init');
    adapter.replace(2);
    const read = host.readQuery({ query: 'query Waiting { waiting }' });
    const rejections = Promise.all([
      expect(mutation).rejects.toMatchObject({
        errorCode: 'admitted-enqueue-uncertain',
        cause: { errorCode: 'host-disposed' },
      }),
      expect(read).rejects.toMatchObject({ errorCode: 'host-disposed' }),
    ]);

    host.dispose();
    await rejections;
    dispatchEvent(new Event('pagehide'));

    expect(adapter.dispose).toHaveBeenCalledExactlyOnceWith({
      graceful: false,
      preserveDatabase: true,
    });
    expect(localStorage.getItem('graphql-cache:scope')).toBe('scope-1');
    expect(onInitializationError).not.toHaveBeenCalled();
    await expect(host.clear()).rejects.toMatchObject({
      errorCode: 'host-disposed',
    });
  });

  it('keeps pagehide armed until graceful adapter retirement resolves', async () => {
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    await host.clear();
    const adapter = requireAdapter();
    let finishRetirement!: () => void;
    const retirement = new Promise<void>((resolve) => {
      finishRetirement = resolve;
    });
    adapter.dispose.mockImplementationOnce(async () => await retirement);

    host.dispose();
    expect(adapter.dispose).toHaveBeenCalledWith({ graceful: true });
    dispatchEvent(new Event('pagehide'));

    expect(adapter.dispose).toHaveBeenNthCalledWith(2, {
      graceful: false,
      preserveDatabase: true,
    });
    finishRetirement();
    await retirement;
    await expect(host.clear()).rejects.toThrow(
      'cache worker host was disposed'
    );
  });

  it('reports transport failure during adapter retirement and keeps the database', async () => {
    localStorage.setItem('graphql-cache:scope', 'scope-1');
    const onInitializationError = vi.fn();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      onInitializationError,
    });
    await host.clear();
    const adapter = requireAdapter();
    let finishRetirement!: () => void;
    const retirement = new Promise<void>((resolve) => {
      finishRetirement = resolve;
    });
    adapter.dispose.mockImplementationOnce(async () => await retirement);

    host.dispose();
    adapter.terminalError(new Error('SharedWorker failed during retirement'));

    expect(adapter.dispose).toHaveBeenNthCalledWith(2, {
      graceful: false,
      preserveDatabase: true,
    });
    await vi.waitFor(() => {
      expect(localStorage.getItem('graphql-cache:scope')).toBe('scope-1');
      expect(onInitializationError).toHaveBeenCalledOnce();
    });
    finishRetirement();
    await retirement;
  });

  it('waits for existing read timeout before gracefully disconnecting a requester', async () => {
    vi.useFakeTimers();
    configureAdapter = (fake) => fake.ignoredKinds.add('read');
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      requestTimeoutMs: 10,
    });
    await host.clear();
    const adapter = requireAdapter();
    const read = host.readQuery({ query: 'query Slow { slow }' });
    const readOutcome = read.then(
      () => undefined,
      (error: unknown) => error
    );
    await Promise.resolve();
    expect(adapter.requests.filter(({ kind }) => kind === 'read')).toHaveLength(
      1
    );

    host.dispose();
    expect(adapter.dispose).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(11);
    await expect(readOutcome).resolves.toMatchObject({
      message: 'cache worker timeout: read',
    });

    expect(adapter.dispose).toHaveBeenCalledOnce();
    expect(adapter.dispose).toHaveBeenCalledWith({ graceful: true });
  });

  it('preserves transport uncertainty when graceful disposal is already draining admitted work', async () => {
    configureAdapter = (fake) => {
      fake.ignoredKinds.add('enqueue-optimistic-mutation');
    };
    localStorage.setItem('graphql-cache:scope', 'scope-1');
    const onInitializationError = vi.fn();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      onInitializationError,
    });
    await host.clear();
    const adapter = requireAdapter();
    let finishDrain!: () => void;
    const draining = new Promise<void>((resolve) => {
      finishDrain = resolve;
    });
    adapter.dispose.mockImplementationOnce(async () => await draining);
    const mutation = host.enqueueOptimisticMutation(
      {
        generation: TEST_AUTHORITY_GENERATION,
        uuid: '00000000-0000-4000-8000-000000000100',
        query: 'mutation Update { update }',
        data: { update: true },
      },
      { owner: 'runner', nowMs: 1, leaseExpiresAtMs: 101 }
    );
    await vi.waitFor(() =>
      expect(
        adapter.requests.filter(
          ({ kind }) => kind === 'enqueue-optimistic-mutation'
        )
      ).toHaveLength(1)
    );

    host.dispose();
    adapter.terminalError(new Error('transport failed during drain'));
    await expect(mutation).rejects.toMatchObject({
      errorCode: 'admitted-enqueue-uncertain',
    });

    expect(localStorage.getItem('graphql-cache:scope')).toBe('scope-1');
    expect(onInitializationError).toHaveBeenCalledOnce();
    finishDrain();
    await draining;
  });

  it('classifies admitted and late navigation writes consistently', async () => {
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    await host.currentRevision();
    const adapter = requireAdapter();
    adapter.ignoredKinds.add('write');
    const args = {
      generation: TEST_AUTHORITY_GENERATION,
      query: 'subscription Updates { update }',
      data: { update: 1 },
    };
    const admitted = host.writeQuery(args);
    const rejected =
      expect(admitted).rejects.toBeInstanceOf(CacheNavigationError);
    await vi.waitFor(() => expect(adapter.requests.at(-1)?.kind).toBe('write'));
    dispatchEvent(new PageTransitionEvent('pagehide'));
    await rejected;
    await expect(host.writeQuery(args)).rejects.toBeInstanceOf(
      CacheNavigationError
    );
    dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true }));
    await expect(host.currentRevision()).rejects.toBeInstanceOf(
      CacheNavigationError
    );
    expect(adapterFactory).toHaveBeenCalledOnce();
  });

  it('lets go of the engine before its page is frozen, and comes back after', async () => {
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    await host.currentRevision();
    const old = requireAdapter();
    old.hostsEngine = true;
    document.dispatchEvent(new Event('freeze'));
    expect(old.dispose).toHaveBeenCalledWith({
      graceful: false,
      preserveDatabase: true,
    });
    await expect(host.currentRevision()).rejects.toBeInstanceOf(
      CacheNavigationError
    );
    document.dispatchEvent(new Event('resume'));
    await host.currentRevision();
    expect(requireAdapter()).not.toBe(old);
    host.dispose();
  });

  it('lets go of the engine when its page is frozen while a retirement waits on a write', async () => {
    configureAdapter = (fake) => {
      fake.ignoredKinds.add('enqueue-optimistic-mutation');
    };
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    await host.clear();
    const adapter = requireAdapter();
    adapter.hostsEngine = true;
    const mutation = host.enqueueOptimisticMutation(
      {
        generation: TEST_AUTHORITY_GENERATION,
        uuid: '00000000-0000-4000-8000-000000000101',
        query: 'mutation Update { update }',
        data: { update: true },
      },
      { owner: 'runner', nowMs: 1, leaseExpiresAtMs: 101 }
    );
    const settled = mutation.then(
      () => 'committed',
      () => 'rejected'
    );
    await vi.waitFor(() =>
      expect(adapter.requests.map(({ kind }) => kind)).toContain(
        'enqueue-optimistic-mutation'
      )
    );

    host.dispose();
    expect(adapter.dispose).not.toHaveBeenCalled();
    document.dispatchEvent(new Event('freeze'));

    expect(adapter.dispose).toHaveBeenCalledExactlyOnceWith({
      graceful: false,
      preserveDatabase: true,
    });
    // Its outcome is unknown to this page: its entry may have been stored.
    expect(await settled).toBe('rejected');
  });

  it('lets go of the engine when its page is frozen during a graceful retirement', async () => {
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    await host.clear();
    const adapter = requireAdapter();
    adapter.hostsEngine = true;
    let finishRetirement!: () => void;
    const retirement = new Promise<void>((resolve) => {
      finishRetirement = resolve;
    });
    adapter.dispose.mockImplementationOnce(async () => await retirement);

    host.dispose();
    expect(adapter.dispose).toHaveBeenCalledWith({ graceful: true });
    document.dispatchEvent(new Event('freeze'));

    expect(adapter.dispose).toHaveBeenNthCalledWith(2, {
      graceful: false,
      preserveDatabase: true,
    });
    finishRetirement();
    await retirement;
  });

  it('keeps the connection of a frozen page that runs no engine', async () => {
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    await host.currentRevision();
    const adapter = requireAdapter();
    document.dispatchEvent(new Event('freeze'));
    document.dispatchEvent(new Event('resume'));
    expect(adapter.dispose).not.toHaveBeenCalled();
    await host.currentRevision();
    expect(requireAdapter()).toBe(adapter);
    host.dispose();
  });

  it('reconnects the same host repeatedly and retains subscriptions and active query dependencies', async () => {
    localStorage.setItem('graphql-cache:scope', 'scope-1');
    const onInitializationError = vi.fn();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      onInitializationError,
    });
    const affected = vi.fn();
    const generations = vi.fn();
    const changed = vi.fn();
    const hydrated = vi.fn();
    const settled = vi.fn();
    host.onOpsAffected(affected);
    host.onCacheGenerationChanged(generations);
    host.onCacheChanged(changed);
    host.onCacheChanged(hydrated, { includeHydration: true });
    host.onMutationSettled(settled);

    for (let cycle = 0; cycle < 2; cycle += 1) {
      await host.readQuery({ opKey: 7, query: 'query Seven { seven }' });
      await host.readQuery({ opKey: 9, query: 'query Nine { nine }' });
      const old = requireAdapter();
      dispatchEvent(new PageTransitionEvent('pagehide', { persisted: true }));
      expect(old.dispose).toHaveBeenCalledWith({
        graceful: false,
        preserveDatabase: true,
      });
      await host.teardown(9);
      await expect(host.currentRevision()).rejects.toBeInstanceOf(
        CacheNavigationError
      );
      old.terminalError(new Error('late retired transport error'));
      dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true }));
      dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true }));
      await host.currentRevision();
      const replacement = requireAdapter();
      expect(replacement).not.toBe(old);
      expect(affected).toHaveBeenLastCalledWith([7]);
      expect(generations).toHaveBeenLastCalledWith({
        storage: 'reset',
        queue: 'reset',
      });
      expect(host.clientId).toBe(CLIENT_ID);
      expect(localStorage.getItem('graphql-cache:scope')).toBe('scope-1');
      expect(replacement.options.scope).toBe('scope-1');
      old.replace(100);
      old.terminalError(new Error('late callback after restore'));
      old.push({ kind: 'cache-changed', revision: INITIAL_CACHE_REVISION });
      expect(changed).toHaveBeenCalledTimes(cycle);
      replacement.push({
        kind: 'cache-changed',
        revision: INITIAL_CACHE_REVISION,
      });
      replacement.push({
        kind: 'cache-hydrated',
        revision: INITIAL_CACHE_REVISION,
      });
      replacement.push({
        kind: 'mutation-settled',
        settlement: { transactionId: '3', status: 'committed' },
      });
      expect(changed).toHaveBeenCalledTimes(cycle + 1);
      expect(hydrated).toHaveBeenCalledTimes((cycle + 1) * 2);
      expect(settled).toHaveBeenCalledTimes(cycle + 1);
    }
    expect(adapterFactory).toHaveBeenCalledTimes(3);
    expect(onInitializationError).not.toHaveBeenCalled();
    host.dispose();
  });

  it.each(['registration', 'init'] as const)(
    'restores when pagehide interrupts %s without resurrecting the old attempt',
    async (phase) => {
      configureAdapter = (fake) => {
        if (phase === 'registration')
          fake.start.mockImplementationOnce(() => new Promise(() => {}));
        else fake.ignoredKinds.add('init');
      };
      const onInitializationError = vi.fn();
      const host = createWorkerCacheHost({
        scope: 'scope-1',
        onInitializationError,
      });
      const affected = vi.fn();
      host.onOpsAffected(affected);
      const read = host.readQuery({ opKey: 7, query: 'query Seven { seven }' });
      const rejected =
        expect(read).rejects.toBeInstanceOf(CacheNavigationError);
      const old = requireAdapter();
      if (phase === 'init')
        await vi.waitFor(() => expect(old.requests).toHaveLength(1));
      dispatchEvent(new PageTransitionEvent('pagehide', { persisted: true }));
      configureAdapter = () => undefined;
      // No intervening microtask: exercise the old startup's catch/finally racing restore.
      dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true }));
      await rejected;
      await expect(host.currentRevision()).resolves.toBe(
        INITIAL_CACHE_REVISION
      );
      expect(requireAdapter()).not.toBe(old);
      expect(affected).toHaveBeenCalledWith([7]);
      expect(onInitializationError).not.toHaveBeenCalled();
      expect(adapterFactory).toHaveBeenCalledTimes(2);
      host.dispose();
    }
  );

  it.each(['registration', 'init', 'ready'] as const)(
    'answers an authority read interrupted by pagehide at %s once restored',
    async (phase) => {
      configureAdapter = (fake) => {
        if (phase === 'registration')
          fake.start.mockImplementationOnce(() => new Promise(() => {}));
        if (phase === 'init') fake.ignoredKinds.add('init');
        if (phase === 'ready') fake.ignoredKinds.add('current-authority');
      };
      const onInitializationError = vi.fn();
      const host = createWorkerCacheHost({
        scope: 'scope-1',
        onInitializationError,
      });
      const authority = host.authority?.current();
      const old = requireAdapter();
      if (phase === 'init')
        await vi.waitFor(() => expect(old.requests).toHaveLength(1));
      if (phase === 'ready')
        await vi.waitFor(() => expect(old.authorityRequests).toHaveLength(1));
      dispatchEvent(new PageTransitionEvent('pagehide', { persisted: true }));
      // One made while suspended waits as well.
      const whileSuspended = host.authority?.current();
      configureAdapter = () => undefined;
      await new Promise((resolve) => setTimeout(resolve, 0));
      dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true }));
      for (const answer of [authority, whileSuspended])
        await expect(answer).resolves.toMatchObject({
          generation: TEST_AUTHORITY_GENERATION,
        });
      expect(onInitializationError).not.toHaveBeenCalled();
      host.dispose();
    }
  );

  it('answers an authority read interrupted by a coordinator restart', async () => {
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    configureAdapter = (fake) => fake.ignoredKinds.add('current-authority');
    const authority = host.authority?.current();
    const old = requireAdapter();
    await vi.waitFor(() => expect(old.authorityRequests).toHaveLength(1));
    configureAdapter = () => undefined;
    old.terminalError(new WorkerRestartedError());
    await expect(authority).resolves.toMatchObject({
      generation: TEST_AUTHORITY_GENERATION,
    });
    expect(requireAdapter()).not.toBe(old);
    host.dispose();
  });

  it('refuses an authority read made while suspended once the host is disposed', async () => {
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    await host.currentRevision();
    dispatchEvent(new PageTransitionEvent('pagehide', { persisted: true }));
    const refused = expect(host.authority?.current()).rejects.toMatchObject({
      errorCode: 'host-disposed',
    });
    await new Promise((resolve) => setTimeout(resolve, 0));
    host.dispose();
    await refused;
  });

  it.each([false, true])(
    'does not resurrect an explicitly disposed host (restore started: %s)',
    async (restoreStarted) => {
      const host = createWorkerCacheHost({ scope: 'scope-1' });
      await host.currentRevision();
      dispatchEvent(new PageTransitionEvent('pagehide', { persisted: true }));
      if (restoreStarted)
        dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true }));
      host.dispose();
      dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true }));
      await expect(host.currentRevision()).rejects.toThrow(
        'cache worker host was disposed'
      );
      await new Promise((resolve) => setTimeout(resolve, 0));
      expect(adapterFactory).toHaveBeenCalledOnce();
    }
  );

  it('reports a failed restore through normal initialization fallback', async () => {
    const onInitializationError = vi.fn();
    const host = createWorkerCacheHost({
      scope: 'scope-1',
      onInitializationError,
    });
    await host.currentRevision();
    dispatchEvent(new PageTransitionEvent('pagehide', { persisted: true }));
    configureAdapter = (fake) => fake.errors.set('init', 'restore failed');
    dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true }));
    await expect(host.currentRevision()).rejects.toThrow('restore failed');
    expect(onInitializationError).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({ message: 'restore failed' })
    );
    host.dispose();
  });

  it('revalidates reads attempted while suspended instead of counting them as replacement registrations', async () => {
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    const affected = vi.fn();
    host.onOpsAffected(affected);
    await host.readQuery({ opKey: 7, query: 'query Seven { seven }' });
    dispatchEvent(new PageTransitionEvent('pagehide', { persisted: true }));
    for (const opKey of [7, 9]) {
      await expect(
        host.readQuery({ opKey, query: 'query Value { value }' })
      ).rejects.toBeInstanceOf(CacheNavigationError);
    }
    dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true }));
    await host.currentRevision();
    expect(affected).toHaveBeenCalledWith([7, 9]);
    host.dispose();
  });

  it('fences a pre-navigation write waiting to be admitted across immediate restoration', async () => {
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    await host.currentRevision();
    const stale = host.writeQuery({
      generation: TEST_AUTHORITY_GENERATION,
      query: 'query Value { value }',
      data: { value: 'stale' },
    });
    const rejected = expect(stale).rejects.toBeInstanceOf(CacheNavigationError);
    dispatchEvent(new PageTransitionEvent('pagehide', { persisted: true }));
    dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true }));
    await rejected;
    await host.currentRevision();
    expect(requireAdapter().requests.some(({ kind }) => kind === 'write')).toBe(
      false
    );
    host.dispose();
  });

  it('never replays an uncertain enqueue after restoration', async () => {
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    await host.currentRevision();
    const old = requireAdapter();
    old.ignoredKinds.add('enqueue-optimistic-mutation');
    const mutation = host.enqueueOptimisticMutation(
      {
        generation: TEST_AUTHORITY_GENERATION,
        uuid: '00000000-0000-4000-8000-000000000100',
        query: 'mutation Update { update }',
        data: { update: true },
      },
      { owner: 'runner', nowMs: 1, leaseExpiresAtMs: 101 }
    );
    const rejected = expect(mutation).rejects.toMatchObject({
      errorCode: 'admitted-enqueue-uncertain',
      cause: expect.any(CacheNavigationError),
    });
    await vi.waitFor(() =>
      expect(old.requests.at(-1)?.kind).toBe('enqueue-optimistic-mutation')
    );
    dispatchEvent(new PageTransitionEvent('pagehide', { persisted: true }));
    dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true }));
    await rejected;
    await host.currentRevision();
    expect(requireAdapter().requests.map(({ kind }) => kind)).toEqual([
      'init',
      'current-revision',
    ]);
    host.dispose();
  });

  it('treats pagehide enqueue as uncertain without quarantining persistent storage', async () => {
    configureAdapter = (fake) => {
      fake.ignoredKinds.add('enqueue-optimistic-mutation');
    };
    localStorage.setItem('graphql-cache:scope', 'scope-1');
    const host = createWorkerCacheHost({ scope: 'scope-1' });
    await host.clear();
    const adapter = requireAdapter();
    const mutation = host.enqueueOptimisticMutation(
      {
        generation: TEST_AUTHORITY_GENERATION,
        uuid: '00000000-0000-4000-8000-000000000100',
        query: 'mutation Update { update }',
        data: { update: true },
      },
      { owner: 'runner', nowMs: 1, leaseExpiresAtMs: 101 }
    );
    const rejected = expect(mutation).rejects.toMatchObject({
      message: expect.stringContaining('disposed for page navigation'),
      errorCode: 'admitted-enqueue-uncertain',
      cause: expect.any(CacheNavigationError),
    });
    await vi.waitFor(() =>
      expect(
        adapter.requests.filter(
          ({ kind }) => kind === 'enqueue-optimistic-mutation'
        )
      ).toHaveLength(1)
    );

    host.dispose();
    expect(adapter.dispose).not.toHaveBeenCalled();
    dispatchEvent(new Event('pagehide'));
    await rejected;

    expect(adapter.dispose).toHaveBeenCalledOnce();
    expect(adapter.dispose).toHaveBeenCalledWith({
      graceful: false,
      preserveDatabase: true,
    });
    expect(localStorage.getItem('graphql-cache:scope')).toBe('scope-1');
  });
});

vi.mock('../authority', async (original) => {
  const actual = await original<typeof import('../authority')>();
  return {
    ...actual,
    createAuthorityObserver: (identity: string) => ({
      ...actual.createAuthorityObserver(identity),
      verified: () => true,
    }),
  };
});
