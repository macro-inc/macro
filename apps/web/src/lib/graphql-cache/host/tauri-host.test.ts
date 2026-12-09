import { Telemetry } from '@macro-inc/observability';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { TEST_AUTHORITY_GENERATION, testAuthority } from '../authority-fixture';

const invokeMock = vi.hoisted(() => vi.fn());
const authorityMock = vi.hoisted(() => vi.fn());
const listenMock = vi.hoisted(() => vi.fn());
const emitMock = vi.hoisted(() => vi.fn());
const requestIdMock = vi.hoisted(() => vi.fn());

vi.mock('@tauri-apps/api/core', () => ({
  invoke: (command: string, args: Record<string, unknown> = {}) => {
    // Request ids differ per call: recorded apart, so payload checks omit them.
    const { requestId, ...payload } = args;
    if (requestId !== undefined) requestIdMock(command, requestId);
    if (command === 'graphql_cache_current_authority')
      return authorityMock(String(payload.identity));
    return invokeMock(command, payload);
  },
}));
vi.mock('@tauri-apps/api/event', () => ({
  listen: listenMock,
  emit: emitMock,
}));

import {
  type EntityFilterCacheArgs,
  type EntityFilterCacheResult,
  INITIAL_CACHE_REVISION,
} from '../protocol';
import type { SyncRunOutcome, SyncStartArgs } from '../sync-protocol';
import { CacheWriteSupersededError } from './errors';
import {
  createTauriCacheHost,
  NativeCacheUpgradeRequiredError,
} from './tauri-host';

type EventCallback = (event: { payload: Record<string, unknown> }) => void;

const filterArgs: EntityFilterCacheArgs = {
  filters: {},
  sortMethod: 'UPDATED_AT',
  sortDirection: 'DESC',
  limit: 25,
  mail: { view: 'ALL' },
};
const missingFilterCommand = 'Command graphql_cache_entity_filter not found';
const emptyMailPage: EntityFilterCacheResult = {
  kind: 'mail-page',
  revision: INITIAL_CACHE_REVISION,
  keys: [],
  sortTimestamps: [],
  nextCursor: null,
  optimistic: false,
};

describe('createTauriCacheHost', () => {
  let eventCallbacks: Map<string, EventCallback>;
  const unlisten = vi.fn();

  afterEach(async () => {
    await vi.dynamicImportSettled();
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  beforeEach(() => {
    vi.clearAllMocks();
    authorityMock.mockImplementation(async (identity: string) =>
      testAuthority(identity)
    );
    eventCallbacks = new Map();
    invokeMock.mockResolvedValue(null);
    emitMock.mockResolvedValue(undefined);
    listenMock.mockImplementation((event: string, cb: EventCallback) => {
      eventCallbacks.set(event, cb);
      return Promise.resolve(unlisten);
    });
  });

  it('samples request tracing without creating a span for each notification', async () => {
    const span = vi.spyOn(Telemetry, 'span');
    const host = createTauriCacheHost({ scope: 'scope-1' });
    await host.readQuery({ query: '{ x }' });
    // Initialization, initial authority, and read; stable reads need no recheck.
    expect(span.mock.calls).toEqual([
      ['graphql_cache.ipc.request', { sampling: 'perf' }],
      ['graphql_cache.ipc.request', { sampling: 'perf' }],
      ['graphql_cache.ipc.request', { sampling: 'perf' }],
    ]);
    const notify = eventCallbacks.get('graphql-cache://cache-changed')!;
    for (let revision = 1; revision <= 100; revision++) {
      notify({ payload: { revision: String(revision) } });
    }
    expect(span).toHaveBeenCalledTimes(3);
    host.dispose();
  });

  it('records what the native open did to the cache as graphql_cache.schema_init', async () => {
    const attributes = new Map<string, unknown>();
    const end = vi.fn();
    const anonymousSpan = vi
      .spyOn(Telemetry, 'anonymousSpan')
      .mockImplementation(
        () =>
          ({
            setAttr: (key: string, value: unknown) => {
              attributes.set(key, value);
            },
            end,
          }) as unknown as ReturnType<typeof Telemetry.anonymousSpan>
      );
    invokeMock.mockImplementation(async (command: string) =>
      command === 'graphql_cache_init_with_schema'
        ? {
            change: 'reset',
            resetReason: 'invalid',
            changedTypes: 0,
            droppedRecords: 12,
            incompleteDocuments: 3,
            retiredOverlays: 1,
            adoptMs: 7,
            physicalReset: true,
            storageUpgradedFrom: 12,
          }
        : null
    );
    const host = createTauriCacheHost({ scope: 'scope-1' });
    await host.readQuery({ query: '{ x }' });
    expect(anonymousSpan).toHaveBeenCalledWith('graphql_cache.schema_init');
    expect(Object.fromEntries(attributes)).toEqual({
      'cache.backend': 'turso-native',
      'cache.operation_category': 'initialization',
      'cache.outcome': 'success',
      'cache.schema.change': 'reset',
      'cache.schema.reset_reason': 'invalid',
      'cache.schema.changed_types': 0,
      'cache.schema.dropped_records': 12,
      'cache.schema.incomplete_documents': 3,
      'cache.schema.retired_overlays': 1,
      'cache.schema.adopt_ms': 7,
      'cache.schema.physical_reset': true,
      'cache.storage.upgraded_from': 12,
    });
    expect(end).toHaveBeenCalledOnce();
    host.dispose();
  });

  it('records no schema_init when the native cache was already open', async () => {
    const anonymousSpan = vi.spyOn(Telemetry, 'anonymousSpan');
    const host = createTauriCacheHost({ scope: 'scope-1' });
    await host.readQuery({ query: '{ x }' });
    expect(anonymousSpan).not.toHaveBeenCalledWith('graphql_cache.schema_init');
    host.dispose();
  });

  it('records graphql_cache.storage_reset_required once per native epoch', async () => {
    const realAnonymousSpan = Telemetry.anonymousSpan.bind(Telemetry);
    const recorded: Array<Record<string, unknown>> = [];
    const ends = vi.fn();
    const anonymousSpan = vi
      .spyOn(Telemetry, 'anonymousSpan')
      .mockImplementation((name: string) => {
        const span = realAnonymousSpan(name);
        const attrs: Record<string, unknown> = {};
        recorded.push(attrs);
        vi.spyOn(span, 'setAttr').mockImplementation((key, value) => {
          attrs[key] = value;
        });
        vi.spyOn(span, 'end').mockImplementation(() => {
          ends();
        });
        return span;
      });
    const host = createTauriCacheHost({ scope: 'scope-1' });
    await host.readQuery({ query: '{ x }' });
    const notifyReset = eventCallbacks.get(
      'graphql-cache://storage-reset-required'
    )!;
    notifyReset({
      payload: {
        epoch: 1,
        resetReason: 'storage-reset-required',
        openOutcome: 'reset-storage-uncertain',
      },
    });
    // Duplicate notification for the same epoch is ignored.
    notifyReset({
      payload: {
        epoch: 1,
        resetReason: 'storage-reset-required',
        openOutcome: 'reset-storage-uncertain',
      },
    });
    // A subsequent epoch records its own reset event.
    notifyReset({
      payload: {
        epoch: 2,
        resetReason: 'integrity-failure',
        openOutcome: 'reset-corrupt',
      },
    });
    expect(anonymousSpan).toHaveBeenCalledTimes(2);
    expect(anonymousSpan).toHaveBeenNthCalledWith(
      1,
      'graphql_cache.storage_reset_required'
    );
    expect(recorded).toEqual([
      {
        'cache.backend': 'turso-native',
        'cache.operation_category': 'storage',
        'cache.outcome': 'error',
        'cache.error_code': 'storage-reset',
        'cache.reset_reason': 'storage-reset-required',
        'cache.open_outcome': 'reset-storage-uncertain',
      },
      {
        'cache.backend': 'turso-native',
        'cache.operation_category': 'storage',
        'cache.outcome': 'error',
        'cache.error_code': 'integrity',
        'cache.reset_reason': 'integrity-failure',
        'cache.open_outcome': 'reset-corrupt',
      },
    ]);
    expect(ends).toHaveBeenCalledTimes(2);
    host.dispose();
  });

  it('resets latest observed revision on reset and ignores pre-reset in-flight hydration replies', async () => {
    let releaseStale = (_result: Record<string, unknown>) => {};
    let startedStale = () => {};
    const staleStarted = new Promise<void>((resolve) => {
      startedStale = resolve;
    });
    let callCount = 0;
    invokeMock.mockImplementation(async (command: string) => {
      if (command !== 'graphql_cache_hydrate') return null;
      callCount += 1;
      if (callCount === 1) {
        startedStale();
        return await new Promise((resolve) => {
          releaseStale = resolve;
        });
      }
      return {
        kind: 'void',
        revision: '1',
        revisionAdvanced: true,
        searchChangedBuckets: [],
        unchangedViews: [],
      };
    });
    const host = createTauriCacheHost({ scope: 'scope-1' });
    const generationChanges: Array<{ storage: string; queue: string }> = [];
    host.onCacheGenerationChanged((change) => generationChanges.push(change));
    await host.readQuery({ query: '{ x }' });
    const notifyChanged = eventCallbacks.get('graphql-cache://cache-changed')!;
    notifyChanged({ payload: { revision: '50' } });

    // Start a hydration before the reset arrives.
    const inFlightPreReset = host.hydrateQuery({
      generation: TEST_AUTHORITY_GENERATION,
      query: '{ user { id } }',
      data: { user: { id: 'u-1' } },
    });
    await staleStarted;

    // Physical reset arrives before the pre-reset hydration reply lands.
    notifyChanged({ payload: { revision: '0', reset: true } });
    expect(generationChanges).toEqual([{ storage: 'reset', queue: 'reset' }]);

    // The stale reply finishes with revision 50; it must not advance the reset baseline.
    releaseStale({
      kind: 'void',
      revision: '50',
      revisionAdvanced: true,
      searchChangedBuckets: [],
      unchangedViews: [],
    });
    await inFlightPreReset;
    expect(emitMock).not.toHaveBeenCalledWith(
      'graphql-cache://cache-hydrated',
      expect.anything()
    );

    // Post-reset hydration at revision 1 publishes normally.
    await host.hydrateQuery({
      generation: TEST_AUTHORITY_GENERATION,
      query: '{ user { id } }',
      data: { user: { id: 'u-1' } },
    });
    expect(emitMock).toHaveBeenCalledWith(
      'graphql-cache://cache-hydrated',
      expect.objectContaining({ revision: '1' })
    );
    host.dispose();
  });

  it('delivers same-epoch cache-changed below a later hydration revision, but drops pre-reset revisions', async () => {
    const host = createTauriCacheHost({ scope: 'scope-1' });
    const changes: string[] = [];
    host.onCacheChanged((revision) => changes.push(revision));
    await host.readQuery({ query: '{ x }' });
    const notifyChanged = eventCallbacks.get('graphql-cache://cache-changed')!;
    const notifyHydrated = eventCallbacks.get(
      'graphql-cache://cache-hydrated'
    )!;

    // A same-epoch hydration at 12 must not suppress an out-of-order write change at 11.
    notifyHydrated({ payload: { revision: '12' } });
    notifyChanged({ payload: { revision: '11' } });
    expect(changes).toEqual(['11']);

    // A reset at revision 51 fences strictly older pre-reset revisions like 50,
    // including an out-of-order earlier reset event.
    notifyChanged({ payload: { revision: '51', reset: true } });
    notifyChanged({ payload: { revision: '50' } });
    notifyChanged({ payload: { revision: '50', reset: true } });
    expect(changes).toEqual(['11', '51']);
    host.dispose();
  });

  it('starts a record deletion in the context it was called in', async () => {
    const host = createTauriCacheHost({ scope: 'scope-1' });
    await host.readQuery({ query: '{ x }' });
    invokeMock.mockImplementation(async (command: string) =>
      command === 'graphql_cache_delete_records'
        ? { revision: '2', affectedOps: [] }
        : null
    );
    let inCaller = false;
    const openedInCaller: boolean[] = [];
    const span = Telemetry.span.bind(Telemetry);
    vi.spyOn(Telemetry, 'span').mockImplementation(((
      ...args: Parameters<typeof span>
    ) => {
      openedInCaller.push(inCaller);
      return span(...args);
    }) as typeof Telemetry.span);
    vi.spyOn(Telemetry, 'captureContext').mockReturnValue({
      run: (work) => {
        inCaller = true;
        try {
          return work();
        } finally {
          inCaller = false;
        }
      },
    });

    await host.deleteRecords(['GraphqlSoupDocument:1'], 'generation-1');

    expect(invokeMock).toHaveBeenCalledWith('graphql_cache_delete_records', {
      keys: ['GraphqlSoupDocument:1'],
      generation: 'generation-1',
      traceparent: undefined,
    });
    expect(openedInCaller).toEqual([true]);
    host.dispose();
  });

  it('coalesces identical pending reads, but preserves operation registration and write barriers', async () => {
    const host = createTauriCacheHost({ scope: 'scope-1' });
    await host.readQuery({ query: '{ warm }' });
    invokeMock.mockClear();
    let release = () => {};
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    invokeMock.mockImplementation(async (command: string) => {
      if (command === 'graphql_cache_read') await gate;
      return { kind: 'miss' };
    });
    const first = host.readQuery({ opKey: 1, query: '{ x }' });
    const duplicate = host.readQuery({ opKey: 1, query: '{ x }' });
    const otherOperation = host.readQuery({ opKey: 2, query: '{ x }' });
    await host.writeQuery({
      generation: TEST_AUTHORITY_GENERATION,
      query: '{ x }',
      data: {},
    });
    const afterWrite = host.readQuery({ opKey: 1, query: '{ x }' });
    release();
    await Promise.all([first, duplicate, otherOperation, afterWrite]);
    expect(
      invokeMock.mock.calls.filter(
        ([command]) => command === 'graphql_cache_read'
      )
    ).toHaveLength(3);
    await host.readQuery({ opKey: 1, query: '{ x }' });
    expect(
      invokeMock.mock.calls.filter(
        ([command]) => command === 'graphql_cache_read'
      )
    ).toHaveLength(4);
    host.dispose();
  });

  it('invalidates pending read reuse when native changes arrive', async () => {
    const host = createTauriCacheHost({ scope: 'scope-1' });
    await host.readQuery({ query: '{ warm }' });
    invokeMock.mockClear();
    let release = () => {};
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    let started = () => {};
    const invoked = new Promise<void>((resolve) => {
      started = resolve;
    });
    invokeMock.mockImplementation(async () => {
      started();
      await gate;
      return { kind: 'miss' };
    });
    const first = host.readQuery({ query: '{ x }' });
    await invoked;
    eventCallbacks.get('graphql-cache://cache-changed')!({
      payload: { revision: INITIAL_CACHE_REVISION },
    });
    const second = host.readQuery({ query: '{ x }' });
    release();
    await Promise.all([first, second]);
    expect(invokeMock).toHaveBeenCalledTimes(2);
    host.dispose();
  });

  it('uses dedicated person commands and never turns a missing writer into success', async () => {
    const scope = {
      identity: 'macro|viewer@example.com',
      storageGeneration: '00000000-0000-4000-8000-000000000001',
    };
    const update = {
      scope,
      epoch: '00000000-0000-4000-8000-000000000002',
      action: { kind: 'commit' },
    } as const;
    invokeMock.mockImplementation(async (command: string) => {
      if (command === 'graphql_cache_people_context')
        throw new Error(`Command ${command} not found`);
      return null;
    });
    const host = createTauriCacheHost({ scope: 'scope-1' });
    if (!host.people) throw new Error('Missing person transport');
    await expect(host.people.context(scope)).resolves.toEqual({
      kind: 'unsupported',
    });
    await expect(
      host.people.update(update, TEST_AUTHORITY_GENERATION)
    ).rejects.toThrow('unsupported');
    expect(
      invokeMock.mock.calls.some(
        ([command]) =>
          command === 'graphql_cache_write' ||
          command === 'graphql_cache_hydrate' ||
          command === 'graphql_cache_people_update'
      )
    ).toBe(false);
    host.dispose();
  });

  it('keeps person scope errors fatal and emits only committed hydration hints', async () => {
    const scope = {
      identity: 'macro|viewer@example.com',
      storageGeneration: '00000000-0000-4000-8000-000000000001',
    };
    const update = {
      scope,
      epoch: '00000000-0000-4000-8000-000000000002',
      action: { kind: 'commit' },
    } as const;
    let stale = true;
    invokeMock.mockImplementation(async (command: string) => {
      if (command === 'graphql_cache_people_update') {
        if (stale) throw new Error('cache hydration scope changed');
        return { revision: '8', revisionAdvanced: true };
      }
      return null;
    });
    const host = createTauriCacheHost({ scope: 'scope-1' });
    if (!host.people) throw new Error('Missing person transport');
    await expect(
      host.people.update(update, TEST_AUTHORITY_GENERATION)
    ).rejects.toThrow('cache hydration scope changed');
    expect(emitMock).not.toHaveBeenCalled();
    stale = false;
    await expect(
      host.people.update(update, TEST_AUTHORITY_GENERATION)
    ).resolves.toBe('8');
    expect(invokeMock).toHaveBeenLastCalledWith('graphql_cache_people_update', {
      generation: TEST_AUTHORITY_GENERATION,
      update,
      traceparent: undefined,
    });
    expect(emitMock).toHaveBeenCalledWith('graphql-cache://cache-hydrated', {
      authorityGeneration: TEST_AUTHORITY_GENERATION,
      revision: '8',
      searchChangedBuckets: ['person'],
    });
    await host.people.update(update, TEST_AUTHORITY_GENERATION);
    expect(emitMock).toHaveBeenCalledTimes(1);
    host.dispose();
  });

  it('never sends scoped hydration to an older native engine', async () => {
    invokeMock.mockImplementation(async (command: string) =>
      command === 'graphql_cache_search'
        ? { documents: [], nextCursor: null }
        : null
    );
    const host = createTauriCacheHost({ scope: 'scope-1' });
    await expect(
      host.hydrateQuery({
        generation: TEST_AUTHORITY_GENERATION,
        query: '{ user { id } }',
        data: {},
        hydrationScope: {
          identity: 'viewer',
          storageGeneration: '00000000-0000-4000-8000-000000000001',
        },
      })
    ).rejects.toThrow('unsupported');
    expect(
      invokeMock.mock.calls.some(
        ([command]) => command === 'graphql_cache_hydrate'
      )
    ).toBe(false);
    host.dispose();
  });

  it('passes the complete captured scope to a supporting native engine', async () => {
    invokeMock.mockImplementation(async (command: string) => {
      if (command === 'graphql_cache_search')
        return { projectionVersion: 5, documents: [], nextCursor: null };
      if (command === 'graphql_cache_hydrate_scoped')
        return {
          kind: 'data',
          data: {},
          revision: INITIAL_CACHE_REVISION,
          revisionAdvanced: false,
        };
      return null;
    });
    const host = createTauriCacheHost({ scope: 'scope-1' });
    const scope = {
      identity: 'viewer',
      storageGeneration: '00000000-0000-4000-8000-000000000001',
    };
    await host.hydrateQuery({
      generation: TEST_AUTHORITY_GENERATION,
      query: '{ user { id } }',
      data: {},
      hydrationScope: scope,
    });
    expect(invokeMock).toHaveBeenCalledWith(
      'graphql_cache_hydrate_scoped',
      expect.objectContaining({
        request: expect.objectContaining({ hydrationScope: scope }),
      })
    );
    host.dispose();
  });

  it('never downgrades to an unguarded write when the scoped native command is absent', async () => {
    invokeMock.mockImplementation(async (command: string) => {
      if (command === 'graphql_cache_search')
        return { projectionVersion: 5, documents: [], nextCursor: null };
      if (command === 'graphql_cache_hydrate_scoped')
        throw new Error('Command graphql_cache_hydrate_scoped not found');
      return null;
    });
    const host = createTauriCacheHost({ scope: 'scope-1' });
    await expect(
      host.hydrateQuery({
        generation: TEST_AUTHORITY_GENERATION,
        query: '{ user { id } }',
        data: {},
        hydrationScope: {
          identity: 'viewer',
          storageGeneration: '00000000-0000-4000-8000-000000000001',
        },
      })
    ).rejects.toThrow('not found');
    expect(
      invokeMock.mock.calls.some(
        ([command]) => command === 'graphql_cache_hydrate'
      )
    ).toBe(false);
    host.dispose();
  });

  it('reads the database generation after native initialization', async () => {
    const generation = '00000000-0000-4000-8000-000000000001';
    invokeMock.mockImplementation(async (command: string) =>
      command === 'graphql_cache_current_storage_generation' ? generation : null
    );
    const host = createTauriCacheHost({ scope: 'scope-1' });
    await expect(host.currentStorageGeneration()).resolves.toBe(generation);
    expect(invokeMock.mock.calls.map(([command]) => command)).toEqual([
      'graphql_cache_init_with_schema',
      'graphql_cache_current_storage_generation',
    ]);
    host.dispose();
  });

  it('reports logical storage resets to generation subscribers', () => {
    const host = createTauriCacheHost({ scope: 'scope-1' });
    const changed = vi.fn();
    host.onCacheGenerationChanged(changed);
    const notify = eventCallbacks.get('graphql-cache://cache-changed')!;
    notify({ payload: { revision: INITIAL_CACHE_REVISION } });
    expect(changed).not.toHaveBeenCalled();
    notify({ payload: { revision: INITIAL_CACHE_REVISION, reset: true } });
    expect(changed).toHaveBeenCalledExactlyOnceWith({
      storage: 'reset',
      queue: 'reset',
    });
    host.dispose();
  });

  it('initializes the native cache once and prefixes op ids', async () => {
    invokeMock.mockImplementation((command: string) =>
      Promise.resolve(
        command === 'graphql_cache_read' ? { kind: 'miss' } : null
      )
    );
    const host = createTauriCacheHost({ scope: 'scope-1', hotCapacity: 42 });
    const entityResolvers = [
      {
        parentType: 'GraphqlUser',
        fieldName: 'emailThread',
        targetType: 'GraphqlSoupEmailThread',
        argumentPath: ['input', 'threadId'],
      },
    ];

    const result = await host.readQuery({
      opKey: 7,
      query: '{ x }',
      entityResolvers,
    });
    expect(result).toEqual({ kind: 'miss' });

    expect(invokeMock).toHaveBeenCalledWith('graphql_cache_init_with_schema', {
      scope: 'scope-1',
      hotCapacity: 42,
      schemaSdl: expect.stringContaining('type GraphqlUser'),
      clientId: host.clientId,
    });
    expect(invokeMock).toHaveBeenCalledWith('graphql_cache_read', {
      opId: `${host.clientId}:7`,
      query: '{ x }',
      operationName: undefined,
      variables: undefined,
      entityResolvers,
    });
    host.dispose();
  });

  it('tears down native client operations once on dispose or pagehide', async () => {
    const first = createTauriCacheHost({ scope: 'scope-1' });
    await first.readQuery({ opKey: 1, query: '{ x }' });
    invokeMock.mockClear();

    first.dispose();
    first.dispose();
    await vi.waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith('graphql_cache_teardown_client', {
        clientId: first.clientId,
      })
    );
    expect(
      invokeMock.mock.calls.filter(
        ([command, payload]) =>
          command === 'graphql_cache_teardown_client' &&
          (payload as { clientId?: string } | undefined)?.clientId ===
            first.clientId
      )
    ).toHaveLength(1);

    const second = createTauriCacheHost({ scope: 'scope-1' });
    await second.readQuery({ opKey: 2, query: '{ x }' });
    invokeMock.mockClear();
    invokeMock.mockRejectedValueOnce(
      'Command graphql_cache_teardown_client not found'
    );

    window.dispatchEvent(new Event('pagehide'));
    await vi.waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith('graphql_cache_teardown_client', {
        clientId: second.clientId,
      })
    );
    second.dispose();
    expect(
      invokeMock.mock.calls.filter(
        ([command, payload]) =>
          command === 'graphql_cache_teardown_client' &&
          (payload as { clientId?: string } | undefined)?.clientId ===
            second.clientId
      )
    ).toHaveLength(1);
  });

  it('defers client teardown until init settles and drops queued reads and watches after dispose', async () => {
    let resolveInit: (() => void) | undefined;
    invokeMock.mockImplementation((command: string) => {
      if (command === 'graphql_cache_init_with_schema') {
        return new Promise<void>((resolve) => {
          resolveInit = resolve;
        });
      }
      if (command === 'graphql_cache_current_authority') {
        return Promise.resolve({
          generation: '00000000-0000-4000-8000-000000000001',
          kind: 'bound',
          identity: 'scope-1',
        });
      }
      return Promise.resolve(null);
    });

    const host = createTauriCacheHost({ scope: 'scope-1' });
    await vi.waitFor(() => expect(resolveInit).toBeDefined());

    const queuedRead = host.readQuery({ opKey: 11, query: '{ x }' });
    const queuedWatch = host.watchQuery?.({ opKey: 12, query: '{ x }' });

    // Dispose before native initialization resolves.
    host.dispose();
    expect(
      invokeMock.mock.calls.some(
        ([command]) => command === 'graphql_cache_teardown_client'
      )
    ).toBe(false);

    resolveInit?.();
    await expect(queuedRead).resolves.toEqual({ kind: 'miss' });
    await expect(queuedWatch).resolves.toEqual({ kind: 'unsupported' });
    await vi.waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith('graphql_cache_teardown_client', {
        clientId: host.clientId,
      })
    );
    expect(
      invokeMock.mock.calls.some(
        ([command]) =>
          command === 'graphql_cache_read' || command === 'graphql_cache_watch'
      )
    ).toBe(false);
  });

  it('ignores bfcache pagehide events (persisted=true) and keeps the host usable', async () => {
    invokeMock.mockImplementation((command: string) =>
      Promise.resolve(
        command === 'graphql_cache_read' ? { kind: 'hit', data: {} } : null
      )
    );
    const host = createTauriCacheHost({ scope: 'scope-1' });
    await host.readQuery({ opKey: 1, query: '{ x }' });
    invokeMock.mockClear();

    const persistedHide = new Event('pagehide');
    Object.defineProperty(persistedHide, 'persisted', { value: true });
    window.dispatchEvent(persistedHide);

    expect(
      invokeMock.mock.calls.some(
        ([command]) => command === 'graphql_cache_teardown_client'
      )
    ).toBe(false);
    await expect(host.readQuery({ opKey: 2, query: '{ x }' })).resolves.toEqual(
      { kind: 'hit', data: {} }
    );
    host.dispose();
  });

  it('still tears down native clientId when init succeeded but the authority probe failed', async () => {
    const failed = Promise.withResolvers<Error>();
    authorityMock.mockRejectedValueOnce(new Error('authority timeout'));
    const host = createTauriCacheHost({
      scope: 'scope-1',
      onInitializationError: failed.resolve,
    });
    await failed.promise;

    host.dispose();
    await vi.waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith('graphql_cache_teardown_client', {
        clientId: host.clientId,
      })
    );
  });

  it('reports asynchronous native initialization failures', async () => {
    const failed = Promise.withResolvers<Error>();
    const onInitializationError = vi.fn(failed.resolve);
    invokeMock.mockImplementation((command: string) =>
      command === 'graphql_cache_init_with_schema'
        ? Promise.reject(new Error('init failed'))
        : Promise.resolve(null)
    );

    const host = createTauriCacheHost({
      scope: 'scope-1',
      onInitializationError,
    });

    await failed.promise;
    expect(onInitializationError).toHaveBeenCalledOnce();
    expect(onInitializationError).toHaveBeenCalledWith(
      expect.objectContaining({ message: 'init failed' })
    );
    // A failed engine never opens, but its readiness waiters settle.
    await expect(host.whenReady?.()).resolves.toBeUndefined();
    expect(host.isReady?.()).toBe(false);
    host.dispose();
  });

  it('reports readiness once native initialization completes', async () => {
    const init = Promise.withResolvers<null>();
    invokeMock.mockImplementation((command: string) =>
      command === 'graphql_cache_init_with_schema'
        ? init.promise
        : Promise.resolve(null)
    );
    const host = createTauriCacheHost({ scope: 'scope-1' });
    expect(host.isReady?.()).toBe(false);
    const ready = host.whenReady?.();
    init.resolve(null);
    await ready;
    expect(host.isReady?.()).toBe(true);
    host.dispose();
    expect(host.isReady?.()).toBe(false);
  });

  it('settles readiness waiters when disposed before native initialization completes', async () => {
    invokeMock.mockImplementation((command: string) =>
      command === 'graphql_cache_init_with_schema'
        ? new Promise(() => {})
        : Promise.resolve(null)
    );
    const host = createTauriCacheHost({ scope: 'scope-1' });
    const ready = host.whenReady?.();
    host.dispose();
    await ready;
    expect(host.isReady?.()).toBe(false);
  });

  it('preserves the old queue and refuses writes when an OTA outpaces the native runtime', async () => {
    const onInitializationError = vi.fn();
    authorityMock.mockRejectedValue(
      new Error('Command graphql_cache_current_authority not found')
    );
    const host = createTauriCacheHost({
      scope: 'old-native',
      onInitializationError,
    });
    await expect(
      host.claimNextMutation('runner', 10, 100)
    ).rejects.toBeInstanceOf(NativeCacheUpgradeRequiredError);
    await expect(
      host.enqueueOptimisticMutation(
        {
          generation: TEST_AUTHORITY_GENERATION,
          uuid: '00000000-0000-4000-8000-000000000001',
          query: 'mutation Save { save { id } }',
          data: {},
        },
        { owner: 'runner', nowMs: 10, leaseExpiresAtMs: 100 }
      )
    ).rejects.toBeInstanceOf(NativeCacheUpgradeRequiredError);
    expect(onInitializationError).toHaveBeenCalledWith(
      expect.objectContaining({
        message: expect.stringContaining('Update Macro'),
      })
    );
    expect(invokeMock.mock.calls.map(([command]) => command)).toEqual([
      'graphql_cache_init_with_schema',
    ]);
    host.dispose();
  });

  it('asks for an app update instead of running an older compiled-in schema', async () => {
    const onInitializationError = vi.fn();
    invokeMock.mockImplementation(async (command: string) => {
      if (command === 'graphql_cache_init_with_schema')
        throw 'Command graphql_cache_init_with_schema not found';
      return null;
    });
    const host = createTauriCacheHost({
      scope: 'pre-sdl-native',
      onInitializationError,
    });
    await vi.waitFor(() =>
      expect(onInitializationError).toHaveBeenCalledOnce()
    );
    expect(onInitializationError).toHaveBeenCalledWith(
      expect.objectContaining({
        name: 'NativeCacheUpgradeRequiredError',
        message: expect.stringContaining('use the local cache'),
      })
    );
    expect(invokeMock.mock.calls.map(([command]) => command)).toEqual([
      'graphql_cache_init_with_schema',
    ]);
    host.dispose();
  });

  it('projects selected records by explicit key', async () => {
    const records = [
      {
        recordKey: 'GraphqlSoupDocument:item-1',
        record: { id: 'item-1' },
      },
    ];
    invokeMock.mockImplementation((command: string) =>
      Promise.resolve(
        command === 'graphql_cache_read_records_by_keys'
          ? { revision: INITIAL_CACHE_REVISION, records }
          : null
      )
    );
    const host = createTauriCacheHost({ scope: 'scope-1' });

    await expect(
      host.readRecordsByKeys({
        document: 'fragment Item on GraphqlSoupDocument { id }',
        fragmentName: 'Item',
        keys: ['GraphqlSoupDocument:item-1'],
      })
    ).resolves.toEqual({ revision: INITIAL_CACHE_REVISION, records });
    expect(invokeMock).toHaveBeenCalledWith(
      'graphql_cache_read_records_by_keys',
      {
        document: 'fragment Item on GraphqlSoupDocument { id }',
        fragmentName: 'Item',
        keys: ['GraphqlSoupDocument:item-1'],
      }
    );
  });

  it('searches the compact native projection with the same typed request', async () => {
    const page = { documents: [], nextCursor: null };
    invokeMock.mockImplementation((command: string) =>
      Promise.resolve(command === 'graphql_cache_search' ? page : null)
    );
    const host = createTauriCacheHost({ scope: 'scope-1' });

    await expect(
      host.search({
        profile: 'quick-access-v1',
        buckets: ['document'],
        query: 'plan',
        limit: 25,
        nowMs: 123,
      })
    ).resolves.toEqual(page);
    expect(invokeMock).toHaveBeenCalledWith('graphql_cache_search', {
      request: {
        profile: 'quick-access-v1',
        buckets: ['document'],
        query: 'plan',
        limit: 25,
        nowMs: 123,
      },
    });
  });

  it('waits for native initialization and forwards Mail filter requests over IPC', async () => {
    let initialize: () => void = () => {
      throw new Error('init not requested');
    };
    const page = {
      kind: 'mail-page',
      revision: INITIAL_CACHE_REVISION,
      keys: ['GraphqlSoupEmailThread:thread-1'],
      sortTimestamps: ['2025-01-04T00:00:00Z'],
      nextCursor: 'local-cursor',
      optimistic: false,
    };
    invokeMock.mockImplementation((command: string) =>
      command === 'graphql_cache_init_with_schema'
        ? new Promise<void>((resolve) => {
            initialize = resolve;
          })
        : Promise.resolve(page)
    );
    const host = createTauriCacheHost({ scope: 'scope-1' });
    const args: EntityFilterCacheArgs = {
      filters: { emailFilter: { tree: { literal: { importance: false } } } },
      sortMethod: 'UPDATED_AT',
      sortDirection: 'DESC',
      limit: 25,
      mail: { view: 'INBOX', cursor: 'previous-local-cursor' },
    };
    const pending = host.entityFilter(args);
    await vi.dynamicImportSettled();
    expect(invokeMock).toHaveBeenCalledTimes(1);
    initialize();
    await expect(pending).resolves.toEqual(page);
    expect(invokeMock).toHaveBeenLastCalledWith('graphql_cache_entity_filter', {
      request: args,
    });
    host.dispose();
  });

  it.each([missingFilterCommand, new Error(missingFilterCommand)])(
    'preserves legacy native behavior and remembers a missing filter command (%s)',
    async (failure) => {
      invokeMock.mockImplementation(async (command: string) => {
        if (command === 'graphql_cache_entity_filter') throw failure;
        if (command === 'graphql_cache_read') return { kind: 'miss' };
        if (command === 'graphql_cache_hydrate')
          return { kind: 'void', revision: INITIAL_CACHE_REVISION };
        return null;
      });
      const host = createTauriCacheHost({ scope: 'old-native' });
      try {
        await expect(host.entityFilter(filterArgs)).resolves.toEqual({
          kind: 'unsupported',
        });
        await expect(
          host.entityFilter({ ...filterArgs, mail: { view: 'INBOX' } })
        ).resolves.toEqual({ kind: 'unsupported' });
        expect(
          invokeMock.mock.calls.filter(
            ([command]) => command === 'graphql_cache_entity_filter'
          )
        ).toHaveLength(1);
        // Missing this additive command must not disable the existing cache API.
        await expect(host.readQuery({ query: '{ x }' })).resolves.toEqual({
          kind: 'miss',
        });
        await expect(
          host.hydrateQuery({
            generation: TEST_AUTHORITY_GENERATION,
            query: '{ x }',
            data: { x: 1 },
          })
        ).resolves.toEqual({
          kind: 'void',
          revision: INITIAL_CACHE_REVISION,
        });
      } finally {
        host.dispose();
      }
    }
  );

  it('falls back to full reads when native predates incremental watches', async () => {
    invokeMock.mockImplementation(async (command: string) => {
      if (command === 'graphql_cache_watch')
        throw 'Command graphql_cache_watch not found';
      if (command === 'graphql_cache_read')
        return { kind: 'hit', data: { x: 1 } };
      return null;
    });
    const host = createTauriCacheHost({ scope: 'old-native' });
    try {
      const args = { opKey: 1, query: '{ x }' };
      await expect(host.watchQuery?.(args)).resolves.toEqual({
        kind: 'unsupported',
      });
      await expect(host.watchQuery?.(args)).resolves.toEqual({
        kind: 'unsupported',
      });
      expect(
        invokeMock.mock.calls.filter(
          ([command]) => command === 'graphql_cache_watch'
        )
      ).toHaveLength(1);
      await expect(host.readQuery({ query: '{ x }' })).resolves.toEqual({
        kind: 'hit',
        data: { x: 1 },
      });
    } finally {
      host.dispose();
    }
  });

  it('surfaces watch failures other than a missing native command', async () => {
    invokeMock.mockImplementation(async (command: string) => {
      if (command === 'graphql_cache_watch') throw new Error('storage failed');
      return null;
    });
    const host = createTauriCacheHost({ scope: 'new-native' });
    try {
      await expect(
        host.watchQuery?.({ opKey: 1, query: '{ x }' })
      ).rejects.toThrow('storage failed');
    } finally {
      host.dispose();
    }
  });

  it('does not treat an unsupported predicate as a missing native command', async () => {
    const page = emptyMailPage;
    const filter = vi
      .fn()
      .mockResolvedValueOnce({ kind: 'unsupported' })
      .mockResolvedValueOnce(page);
    invokeMock.mockImplementation(async (command: string) =>
      command === 'graphql_cache_entity_filter' ? await filter() : null
    );
    const host = createTauriCacheHost({ scope: 'new-native' });
    try {
      await expect(host.entityFilter(filterArgs)).resolves.toEqual({
        kind: 'unsupported',
      });
      await expect(
        host.entityFilter({ ...filterArgs, mail: { view: 'INBOX' } })
      ).resolves.toEqual(page);
      expect(filter).toHaveBeenCalledTimes(2);
    } finally {
      host.dispose();
    }
  });

  it.each([
    'cache storage failed',
    'invalid entity-filter sort direction',
    'Command graphql_cache_entity_filter not allowed by ACL',
    'Command graphql_cache_read not found',
    'Command not found',
  ])(
    'propagates non-capability errors without disabling future filtering: %s',
    async (message) => {
      const page = emptyMailPage;
      const filter = vi
        .fn()
        .mockRejectedValueOnce(message)
        .mockResolvedValueOnce(page);
      invokeMock.mockImplementation(async (command: string) =>
        command === 'graphql_cache_entity_filter' ? await filter() : null
      );
      const host = createTauriCacheHost({ scope: 'new-native' });
      try {
        await expect(host.entityFilter(filterArgs)).rejects.toThrow(message);
        await expect(host.entityFilter(filterArgs)).resolves.toEqual(page);
        expect(filter).toHaveBeenCalledTimes(2);
      } finally {
        host.dispose();
      }
    }
  );

  it('does not hide native cache initialization failures', async () => {
    invokeMock.mockRejectedValue(new Error('cache initialization failed'));
    const host = createTauriCacheHost({ scope: 'old-native' });
    try {
      await expect(host.entityFilter(filterArgs)).rejects.toThrow(
        'cache initialization failed'
      );
      expect(invokeMock).toHaveBeenCalledTimes(1);
    } finally {
      host.dispose();
    }
  });

  it('does not suppress filter timeouts or permanently disable the command', async () => {
    vi.useFakeTimers();
    const host = createTauriCacheHost({
      scope: 'new-native',
      requestTimeoutMs: 50,
    });
    try {
      invokeMock.mockImplementation((command: string) =>
        command === 'graphql_cache_entity_filter'
          ? new Promise(() => {})
          : Promise.resolve(null)
      );
      const assertion = expect(host.entityFilter(filterArgs)).rejects.toThrow(
        'graphql cache ipc timeout: graphql_cache_entity_filter'
      );
      await vi.dynamicImportSettled();
      await vi.advanceTimersByTimeAsync(60);
      await assertion;
      invokeMock.mockResolvedValue({ kind: 'unsupported' });
      await expect(host.entityFilter(filterArgs)).resolves.toEqual({
        kind: 'unsupported',
      });
      expect(
        invokeMock.mock.calls.filter(
          ([command]) => command === 'graphql_cache_entity_filter'
        )
      ).toHaveLength(2);
    } finally {
      host.dispose();
      vi.useRealTimers();
    }
  });

  it('rechecks capabilities when a new native host is created', async () => {
    const filter = vi
      .fn()
      .mockRejectedValueOnce(missingFilterCommand)
      .mockResolvedValueOnce(emptyMailPage);
    invokeMock.mockImplementation(async (command: string) =>
      command === 'graphql_cache_entity_filter' ? await filter() : null
    );
    const oldHost = createTauriCacheHost({ scope: 'scope-1' });
    try {
      await expect(oldHost.entityFilter(filterArgs)).resolves.toEqual({
        kind: 'unsupported',
      });
    } finally {
      oldHost.dispose();
    }
    const newHost = createTauriCacheHost({ scope: 'scope-1' });
    try {
      await expect(newHost.entityFilter(filterArgs)).resolves.toEqual(
        emptyMailPage
      );
      expect(filter).toHaveBeenCalledTimes(2);
    } finally {
      newHost.dispose();
    }
  });

  it('sends writes with origin and dependency registration', async () => {
    const host = createTauriCacheHost({ scope: 'scope-1' });
    const writeResult = { changed: ['A:1'], affectedOps: [], reset: false };
    invokeMock.mockImplementation((command: string) =>
      Promise.resolve(command === 'graphql_cache_write' ? writeResult : null)
    );

    const result = await host.writeQuery({
      generation: TEST_AUTHORITY_GENERATION,
      opKey: 3,
      registerDependencies: true,
      query: '{ x }',
      data: { x: 1 },
      identity: 'user-1',
      entityResolvers: [
        {
          parentType: 'GraphqlUser',
          fieldName: 'emailThread',
          targetType: 'GraphqlSoupEmailThread',
          argumentPath: ['input', 'threadId'],
        },
      ],
    });
    expect(result).toEqual(writeResult);
    expect(invokeMock).toHaveBeenCalledWith('graphql_cache_write', {
      generation: TEST_AUTHORITY_GENERATION,
      originOpId: `${host.clientId}:3`,
      registration: {
        opId: `${host.clientId}:3`,
        entityResolvers: [
          {
            parentType: 'GraphqlUser',
            fieldName: 'emailThread',
            targetType: 'GraphqlSoupEmailThread',
            argumentPath: ['input', 'threadId'],
          },
        ],
      },
      query: '{ x }',
      operationName: undefined,
      variables: undefined,
      data: { x: 1 },
      identity: 'user-1',
    });
  });

  it('marks background writes and maps a native refusal', async () => {
    const host = createTauriCacheHost({ scope: 'scope-1' });
    invokeMock.mockImplementation((command: string) =>
      command === 'graphql_cache_write'
        ? Promise.reject(
            'graphql cache write superseded by a committed mutation; fetch the query again'
          )
        : Promise.resolve(null)
    );

    await expect(
      host.writeQuery({
        generation: TEST_AUTHORITY_GENERATION,
        query: '{ x }',
        data: { x: 1 },
        background: true,
      })
    ).rejects.toBeInstanceOf(CacheWriteSupersededError);
    expect(invokeMock).toHaveBeenCalledWith(
      'graphql_cache_write',
      expect.objectContaining({ background: true })
    );
  });

  it('returns only the native hydration projection', async () => {
    const host = createTauriCacheHost({ scope: 'scope-1' });
    const hydration = {
      kind: 'data' as const,
      data: { cursor: 'next' },
      revision: '1',
      revisionAdvanced: true,
    };
    invokeMock.mockImplementation((command: string) =>
      Promise.resolve(command === 'graphql_cache_hydrate' ? hydration : null)
    );

    await expect(
      host.hydrateQuery({
        generation: TEST_AUTHORITY_GENERATION,
        query: 'query Backfill { items @cacheOnly { id } cursor }',
        data: { items: [{ id: '1' }], cursor: 'next' },
        identity: 'user-1',
      })
    ).resolves.toEqual(hydration);
    expect(emitMock).toHaveBeenCalledWith('graphql-cache://cache-hydrated', {
      authorityGeneration: TEST_AUTHORITY_GENERATION,
      revision: '1',
    });
    expect(invokeMock).toHaveBeenCalledWith('graphql_cache_hydrate', {
      generation: TEST_AUTHORITY_GENERATION,
      query: 'query Backfill { items @cacheOnly { id } cursor }',
      operationName: undefined,
      variables: undefined,
      data: { items: [{ id: '1' }], cursor: 'next' },
      identity: 'user-1',
    });
  });

  it.each(['data', 'void'])(
    'skips native no-op hydration notifications (%s)',
    async (kind) => {
      const host = createTauriCacheHost({ scope: 'scope-1' });
      const hydration = {
        kind,
        data: null,
        revision: '5',
        revisionAdvanced: false,
      };
      invokeMock.mockImplementation(async (command: string) =>
        command === 'graphql_cache_hydrate' ? hydration : null
      );
      await expect(
        host.hydrateQuery({
          generation: TEST_AUTHORITY_GENERATION,
          query: '{ x }',
          data: { x: 1 },
        })
      ).resolves.toEqual(hydration);
      expect(emitMock).not.toHaveBeenCalled();
      host.dispose();
    }
  );

  it('deduplicates repeated and out-of-order legacy revisions without an extra IPC read', async () => {
    const host = createTauriCacheHost({ scope: 'scope-1' });
    const revisions = [
      '9007199254740993',
      '9007199254740993',
      '9007199254740992',
      '9007199254740994',
    ];
    invokeMock.mockImplementation(async (command: string) =>
      command === 'graphql_cache_hydrate'
        ? { kind: 'void', revision: revisions.shift() }
        : null
    );
    for (let i = 0; i < 4; i++)
      await host.hydrateQuery({
        generation: TEST_AUTHORITY_GENERATION,
        query: '{ x }',
        data: { x: 1 },
      });
    expect(emitMock.mock.calls).toEqual([
      [
        'graphql-cache://cache-hydrated',
        {
          revision: '9007199254740993',
          authorityGeneration: TEST_AUTHORITY_GENERATION,
        },
      ],
      [
        'graphql-cache://cache-hydrated',
        {
          revision: '9007199254740994',
          authorityGeneration: TEST_AUTHORITY_GENERATION,
        },
      ],
    ]);
    expect(invokeMock).not.toHaveBeenCalledWith(
      'graphql_cache_current_revision',
      expect.anything()
    );
    host.dispose();
  });

  it.each(['cache-changed', 'cache-hydrated'])(
    'does not re-announce a legacy revision already observed via %s',
    async (event) => {
      const host = createTauriCacheHost({ scope: 'scope-1' });
      eventCallbacks.get(`graphql-cache://${event}`)?.({
        payload: { revision: '7' },
      });
      invokeMock.mockImplementation(async (command: string) =>
        command === 'graphql_cache_hydrate'
          ? { kind: 'void', revision: '7' }
          : null
      );
      await host.hydrateQuery({
        generation: TEST_AUTHORITY_GENERATION,
        query: '{ x }',
        data: { x: 1 },
      });
      expect(emitMock).not.toHaveBeenCalled();
      host.dispose();
    }
  );

  it.each(
    [[], ['note']].map((searchChangedBuckets) => ({ searchChangedBuckets }))
  )(
    'forwards native bucket metadata $searchChangedBuckets across windows',
    async ({ searchChangedBuckets }) => {
      const host = createTauriCacheHost({ scope: 'scope-1' });
      const listener = vi.fn();
      host.onCacheChanged(listener, { includeHydration: true });
      invokeMock.mockImplementation(async (command: string) =>
        command === 'graphql_cache_hydrate'
          ? {
              kind: 'void',
              revision: '7',
              revisionAdvanced: true,
              searchChangedBuckets,
            }
          : null
      );
      await host.hydrateQuery({
        generation: TEST_AUTHORITY_GENERATION,
        query: '{ x }',
        data: { x: 1 },
      });
      expect(emitMock).toHaveBeenCalledWith('graphql-cache://cache-hydrated', {
        authorityGeneration: TEST_AUTHORITY_GENERATION,
        revision: '7',
        searchChangedBuckets,
      });
      eventCallbacks.get('graphql-cache://cache-hydrated')?.({
        payload: {
          revision: '7',
          searchChangedBuckets,
          authorityGeneration: TEST_AUTHORITY_GENERATION,
        },
      });
      expect(listener).toHaveBeenCalledWith('7', { searchChangedBuckets });
      host.dispose();
    }
  );

  it.each(
    [[], ['note']].map((searchChangedBuckets) => ({ searchChangedBuckets }))
  )(
    'forwards ordinary native writes and keeps resets conservative: $searchChangedBuckets',
    ({ searchChangedBuckets }) => {
      const host = createTauriCacheHost({ scope: 'scope-1' });
      const listener = vi.fn();
      host.onCacheChanged(listener);
      const notify = eventCallbacks.get('graphql-cache://cache-changed')!;
      notify({ payload: { revision: '7', searchChangedBuckets } });
      expect(listener).toHaveBeenLastCalledWith('7', { searchChangedBuckets });
      notify({ payload: { revision: '8', searchChangedBuckets, reset: true } });
      expect(listener).toHaveBeenLastCalledWith('8');
      host.dispose();
    }
  );

  it('delivers cross-window hydration only to opted-in listeners', async () => {
    const host = createTauriCacheHost({ scope: 'scope-1' });
    const foreground = vi.fn();
    const quickAccess = vi.fn();
    const operations = vi.fn();
    host.onCacheChanged(foreground);
    host.onOpsAffected(operations);
    const unsubscribe = host.onCacheChanged(quickAccess, {
      includeHydration: true,
    });
    const hydrated = () =>
      eventCallbacks.get('graphql-cache://cache-hydrated')?.({
        payload: { revision: INITIAL_CACHE_REVISION },
      });
    hydrated();
    expect(quickAccess).toHaveBeenCalledOnce();
    expect(foreground).not.toHaveBeenCalled();
    expect(operations).not.toHaveBeenCalled();
    unsubscribe();
    hydrated();
    expect(quickAccess).toHaveBeenCalledOnce();
    host.onCacheChanged(quickAccess, { includeHydration: true });
    host.dispose();
    hydrated();
    expect(quickAccess).toHaveBeenCalledOnce();
  });

  it('does not fail a committed hydration when its notification fails', async () => {
    const warning = vi.spyOn(console, 'warn').mockImplementation(() => {});
    const host = createTauriCacheHost({ scope: 'scope-1' });
    const hydration = { kind: 'void', revision: '1', revisionAdvanced: true };
    invokeMock.mockResolvedValue(hydration);
    emitMock.mockRejectedValueOnce(new Error('notification failed'));
    await expect(
      host.hydrateQuery({
        generation: TEST_AUTHORITY_GENERATION,
        query: '{ x }',
        data: { x: 1 },
      })
    ).resolves.toEqual(hydration);
    expect(emitMock).toHaveBeenCalledOnce();
    warning.mockRestore();
    host.dispose();
  });

  it('settles optimistic writes through the dedicated commands', async () => {
    const host = createTauriCacheHost({ scope: 'scope-1' });
    const optimistic = {
      transactionId: '1',
      changed: ['A:1'],
      affectedOps: [],
      reset: false,
      upsertKind: { kind: 'inserted' as const },
      initialClaim: { kind: 'not-runnable' as const },
    };
    invokeMock.mockImplementation((command: string) => {
      if (command === 'graphql_cache_enqueue_optimistic_mutation') {
        return Promise.resolve(optimistic);
      }
      if (command === 'graphql_cache_commit_optimistic_write') {
        return Promise.resolve({ changed: [], affectedOps: [], reset: false });
      }
      if (command === 'graphql_cache_rollback_optimistic_write') {
        return Promise.resolve({
          kind: 'rolled-back',
          changed: [],
          affectedOps: [],
          reset: false,
        });
      }
      return Promise.resolve(null);
    });

    const patch = {
      query: 'query { user { groupSoup { bins { items { id } } } } }',
      variablesJson: '{}',
      path: [
        { field: 'user' },
        { field: 'groupSoup' },
        { field: 'bins' },
        { field: 'items' },
      ],
      operation: { kind: 'remove' as const, entityKey: 'Thing:1' },
    };
    const begun = await host.enqueueOptimisticMutation(
      {
        generation: TEST_AUTHORITY_GENERATION,
        uuid: '00000000-0000-4000-8000-000000000004',
        query: 'mutation { m }',
        data: { m: 1 },
        linkPatches: [patch],
      },
      {
        owner: 'runner',
        nowMs: 123,
        leaseExpiresAtMs: 1_123,
      }
    );
    expect(begun).toEqual(optimistic);
    expect(invokeMock).toHaveBeenCalledWith(
      'graphql_cache_enqueue_optimistic_mutation',
      expect.objectContaining({
        uuid: '00000000-0000-4000-8000-000000000004',
        linkPatches: [patch],
        createdAtMs: 123,
        owner: 'runner',
        nowMs: 123,
        leaseExpiresAtMs: 1_123,
      })
    );

    const claim = { owner: 'runner', generation: '2' };
    await host.commitOptimisticWrite('1', claim, {
      generation: TEST_AUTHORITY_GENERATION,
      query: 'mutation { m }',
      data: { m: 2 },
    });
    expect(invokeMock).toHaveBeenCalledWith(
      'graphql_cache_commit_optimistic_write',
      expect.objectContaining({
        transactionId: '1',
        leaseOwner: 'runner',
        leaseGeneration: '2',
        data: { m: 2 },
      })
    );

    await host.rollbackOptimisticWrite('1', claim, 'invalid property');
    expect(invokeMock).toHaveBeenCalledWith(
      'graphql_cache_rollback_optimistic_write',
      {
        transactionId: '1',
        leaseOwner: 'runner',
        leaseGeneration: '2',
        error: 'invalid property',
      }
    );
    await host.rollbackOptimisticWrite(
      '2',
      claim,
      'already sent',
      'DRAFT_ALREADY_SENT'
    );
    expect(invokeMock).toHaveBeenCalledWith(
      'graphql_cache_rollback_optimistic_write',
      {
        transactionId: '2',
        leaseOwner: 'runner',
        leaseGeneration: '2',
        error: 'already sent',
        errorCode: 'DRAFT_ALREADY_SENT',
      }
    );
  });

  it('inspects generated query variants through the native commands', async () => {
    const variants = [{ variables: { input: { initial: { limit: 20 } } } }];
    const instances = variants.map((variant) => ({
      ...variant,
      value: { bins: [] },
    }));
    invokeMock.mockImplementation((command: string) =>
      Promise.resolve(
        command === 'graphql_cache_inspect_query'
          ? instances
          : command === 'graphql_cache_inspect_query_variants'
            ? variants
            : null
      )
    );
    const host = createTauriCacheHost({ scope: 'scope-1' });
    const variantRequest = {
      query:
        'query Views($input: GroupedSoupInput!) { user { groupSoup(input: $input) { bins { key } } } }',
      operationName: 'Views',
      path: [{ field: 'user' }, { field: 'groupSoup' }],
    };
    const request = {
      ...variantRequest,
      variableFilters: [
        { input: { initial: { groupBy: { field: 'PROPERTY' } } } },
      ],
    };

    await expect(host.inspectQueryVariants(variantRequest)).resolves.toEqual(
      variants
    );
    expect(invokeMock).toHaveBeenCalledWith(
      'graphql_cache_inspect_query_variants',
      variantRequest
    );
    await expect(host.inspectQuery(request)).resolves.toEqual(instances);
    expect(invokeMock).toHaveBeenCalledWith(
      'graphql_cache_inspect_query',
      request
    );
  });

  it('delivers only own-client op keys from the broadcast event', async () => {
    vi.useFakeTimers();
    const host = createTauriCacheHost({ scope: 'scope-1' });
    const seen: number[][] = [];
    host.onOpsAffected((opKeys) => seen.push(opKeys));
    // listen() resolves asynchronously; wait for registration.
    await Promise.resolve();
    expect(listenMock).toHaveBeenCalledWith(
      'graphql-cache://ops-affected',
      expect.any(Function)
    );

    eventCallbacks.get('graphql-cache://ops-affected')?.({
      payload: {
        opIds: [`${host.clientId}:5`, 'other-client:9', `${host.clientId}:8`],
        keys: ['A:1'],
      },
    });
    await vi.advanceTimersByTimeAsync(0);
    expect(seen).toEqual([[5, 8]]);

    // No delivery when nothing matches this client.
    eventCallbacks.get('graphql-cache://ops-affected')?.({
      payload: { opIds: ['other-client:9'], keys: ['A:1'] },
    });
    await vi.advanceTimersByTimeAsync(0);
    expect(seen).toEqual([[5, 8]]);
  });

  it('coalesces invalidations and preserves ordered patches and disposal', async () => {
    vi.useFakeTimers();
    const host = createTauriCacheHost({ scope: 'scope-1' });
    const seen = vi.fn();
    host.onOpsAffected(seen);
    await host.authority!.current();
    const notify = eventCallbacks.get('graphql-cache://ops-affected')!;
    for (let i = 0; i < 100; i++) {
      notify({ payload: { opIds: [`${host.clientId}:5`] } });
    }
    expect(seen).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(0);
    expect(seen).toHaveBeenCalledExactlyOnceWith([5]);
    seen.mockClear();
    notify({ payload: { opIds: [`${host.clientId}:6`] } });
    const patches = [{ kind: 'invalidate', key: 'Entity:1' }];
    notify({
      payload: {
        opIds: [`${host.clientId}:5`],
        fieldChanges: patches,
        authorityGeneration: TEST_AUTHORITY_GENERATION,
      },
    });
    expect(seen.mock.calls).toEqual([[[6]], [[5], patches]]);
    notify({ payload: { opIds: [`${host.clientId}:7`] } });
    host.dispose();
    await vi.advanceTimersByTimeAsync(0);
    expect(seen).toHaveBeenCalledTimes(2);
  });

  it.each([
    { event: 'cache-changed', payload: { revision: '7', reset: true } },
    { event: 'cache-hydrated', payload: { revision: '7' } },
    {
      event: 'mutation-settled',
      payload: { transactionId: '1', status: 'committed' },
    },
  ])(
    'flushes invalidations before $event observers run',
    ({ event, payload }) => {
      vi.useFakeTimers();
      const host = createTauriCacheHost({ scope: 'scope-1' });
      const seen: string[] = [];
      host.onOpsAffected(() => seen.push('affected'));
      host.onCacheChanged(() => seen.push('changed'), {
        includeHydration: true,
      });
      host.onCacheGenerationChanged(() => seen.push('generation'));
      host.onMutationSettled(() => seen.push('settled'));
      eventCallbacks.get('graphql-cache://ops-affected')!({
        payload: { opIds: [`${host.clientId}:5`] },
      });
      eventCallbacks.get(`graphql-cache://${event}`)!({ payload });
      expect(seen[0]).toBe('affected');
      expect(seen.length).toBeGreaterThan(1);
      host.dispose();
    }
  );

  it('delivers cache change notifications', async () => {
    const host = createTauriCacheHost({ scope: 'scope-1' });
    let calls = 0;
    host.onCacheChanged(() => calls++);
    await Promise.resolve();

    eventCallbacks.get('graphql-cache://cache-changed')?.({
      payload: { revision: INITIAL_CACHE_REVISION },
    });
    expect(calls).toBe(1);
  });

  it.each([undefined, 'DRAFT_ALREADY_SENT'])(
    'delivers queued mutation settlements with optional code %s',
    async (errorCode) => {
      const host = createTauriCacheHost({ scope: 'scope-1' });
      const seen: unknown[] = [];
      host.onMutationSettled((settlement) => seen.push(settlement));
      await Promise.resolve();

      const settlement = {
        transactionId: '12',
        status: 'permanently-failed' as const,
        error: 'invalid property',
        ...(errorCode === undefined ? {} : { errorCode }),
      };
      eventCallbacks.get('graphql-cache://mutation-settled')?.({
        payload: settlement,
      });

      expect(seen).toEqual([settlement]);
    }
  );

  it('normalizes string command errors to Error rejections', async () => {
    const host = createTauriCacheHost({ scope: 'scope-1' });
    invokeMock.mockImplementation((command: string) =>
      command === 'graphql_cache_read'
        ? Promise.reject('engine exploded')
        : Promise.resolve(null)
    );

    await expect(host.readQuery({ query: '{ x }' })).rejects.toThrow(
      'engine exploded'
    );
  });

  it('rejects hung requests after the timeout', async () => {
    vi.useFakeTimers();
    try {
      const host = createTauriCacheHost({
        scope: 'scope-1',
        requestTimeoutMs: 50,
      });
      invokeMock.mockImplementation((command: string) =>
        command === 'graphql_cache_init_with_schema' ||
        command === 'graphql_cache_inspect_mutations'
          ? Promise.resolve(null)
          : new Promise(() => {})
      );

      const read = host.readQuery({ query: '{ x }' });
      const assertion = expect(read).rejects.toThrow(
        'graphql cache ipc timeout: graphql_cache_read'
      );
      await vi.dynamicImportSettled();
      await vi.advanceTimersByTimeAsync(60);
      await assertion;
    } finally {
      vi.useRealTimers();
    }
  });

  it('abandons natively only the read it stopped waiting for', async () => {
    vi.useFakeTimers();
    try {
      const host = createTauriCacheHost({
        scope: 'scope-1',
        requestTimeoutMs: 50,
      });
      invokeMock.mockImplementation(
        (command: string, args: Record<string, unknown>) => {
          if (command === 'graphql_cache_read' && args.query === '{ hung }')
            return new Promise(() => {});
          // Binaries without the command reject it; nothing may surface.
          if (command === 'graphql_cache_abandon')
            return Promise.reject(
              new Error('Command graphql_cache_abandon not found')
            );
          return Promise.resolve(
            command === 'graphql_cache_read' ? { kind: 'miss' } : null
          );
        }
      );

      await host.readQuery({ query: '{ answered }' });
      const hung = host.readQuery({ query: '{ hung }' });
      const assertion = expect(hung).rejects.toThrow(
        'graphql cache ipc timeout: graphql_cache_read'
      );
      await vi.dynamicImportSettled();
      await vi.advanceTimersByTimeAsync(60);
      await assertion;

      const sent = requestIdMock.mock.calls.filter(
        ([command]) => command === 'graphql_cache_read'
      );
      expect(sent).toHaveLength(2);
      const [[, answered], [, timedOut]] = sent;
      expect(answered).not.toBe(timedOut);
      expect(
        requestIdMock.mock.calls.filter(
          ([command]) => command === 'graphql_cache_abandon'
        )
      ).toEqual([['graphql_cache_abandon', timedOut]]);
    } finally {
      vi.useRealTimers();
    }
  });

  it.each([
    'graphql_cache_people_context',
    'graphql_cache_people_search',
  ] as const)(
    'rejects hung person reads after the timeout: %s',
    async (command) => {
      vi.useFakeTimers();
      try {
        const host = createTauriCacheHost({
          scope: 'scope-1',
          requestTimeoutMs: 50,
        });
        if (!host.people) throw new Error('Missing person transport');
        const scope = {
          identity: 'macro|viewer@example.com',
          storageGeneration: '00000000-0000-4000-8000-000000000001',
        };
        invokeMock.mockImplementation((command: string) =>
          command === 'graphql_cache_init_with_schema' ||
          command === 'graphql_cache_inspect_mutations'
            ? Promise.resolve(null)
            : new Promise(() => {})
        );

        const read =
          command === 'graphql_cache_people_context'
            ? host.people.context(scope)
            : host.people.search({
                scope,
                query: '',
                excluded: [],
                limit: 2,
                mode: 'command',
                nowMs: 0,
              });
        const assertion = expect(read).rejects.toThrow(
          `graphql cache ipc timeout: ${command}`
        );
        await vi.dynamicImportSettled();
        await vi.advanceTimersByTimeAsync(60);
        await assertion;
        host.dispose();
      } finally {
        vi.useRealTimers();
      }
    }
  );

  it('does not time out an uncertain durable enqueue', async () => {
    vi.useFakeTimers();
    try {
      invokeMock.mockImplementation((command: string) =>
        command === 'graphql_cache_init_with_schema' ||
        command === 'graphql_cache_inspect_mutations'
          ? Promise.resolve(null)
          : new Promise(() => {})
      );
      const host = createTauriCacheHost({
        scope: 'scope-1',
        requestTimeoutMs: 50,
      });

      let settled = false;
      void host
        .enqueueOptimisticMutation(
          {
            generation: TEST_AUTHORITY_GENERATION,
            uuid: '00000000-0000-4000-8000-000000000101',
            query: 'mutation Rename { rename { id } }',
            data: {},
          },
          { owner: 'runner', nowMs: 10, leaseExpiresAtMs: 1_010 }
        )
        .then(
          () => {
            settled = true;
          },
          () => {
            settled = true;
          }
        );
      await vi.dynamicImportSettled();
      await vi.advanceTimersByTimeAsync(60);

      expect(settled).toBe(false);
      host.dispose();
    } finally {
      vi.useRealTimers();
    }
  });

  it('delivers the outcome of durable commands that outlast the read timeout', async () => {
    vi.useFakeTimers();
    try {
      const answers = new Map<string, (value: unknown) => void>();
      invokeMock.mockImplementation((command: string) =>
        command === 'graphql_cache_init_with_schema' ||
        command === 'graphql_cache_inspect_mutations'
          ? Promise.resolve(null)
          : new Promise((resolve) => answers.set(command, resolve))
      );
      const host = createTauriCacheHost({
        scope: 'scope-1',
        requestTimeoutMs: 50,
      });

      const write = host.writeQuery({
        generation: TEST_AUTHORITY_GENERATION,
        query: '{ x }',
        data: { x: 1 },
      });
      const hydrate = host.hydrateQuery({
        generation: TEST_AUTHORITY_GENERATION,
        query: '{ x }',
        data: { x: 1 },
      });
      const commit = host.commitOptimisticWrite(
        '7',
        { owner: 'runner', generation: '2' },
        {
          generation: TEST_AUTHORITY_GENERATION,
          query: 'mutation { m }',
          data: { m: 1 },
        }
      );
      const deletion = host.deleteRecords(['A:1']);
      await vi.dynamicImportSettled();
      // The engine is still applying earlier work long after a read would
      // have given up; these commands commit regardless of who is waiting.
      await vi.advanceTimersByTimeAsync(5_000);
      answers.get('graphql_cache_write')?.({
        changed: ['A:1'],
        affectedOps: [],
        reset: false,
        revision: '3',
      });
      answers.get('graphql_cache_hydrate')?.({
        kind: 'void',
        revision: '4',
        revisionAdvanced: false,
      });
      answers.get('graphql_cache_commit_optimistic_write')?.({
        kind: 'committed',
        changed: [],
        affectedOps: [],
        reset: false,
        revision: '5',
      });
      answers.get('graphql_cache_delete_records')?.({
        revision: '6',
        affectedOps: [],
      });

      await expect(write).resolves.toEqual({
        changed: ['A:1'],
        affectedOps: [],
        reset: false,
        revision: '3',
      });
      await expect(hydrate).resolves.toEqual({
        kind: 'void',
        revision: '4',
        revisionAdvanced: false,
      });
      await expect(commit).resolves.toEqual({
        kind: 'committed',
        changed: [],
        affectedOps: [],
        reset: false,
        revision: '5',
      });
      await expect(deletion).resolves.toEqual({
        revision: '6',
        affectedOps: [],
      });
      host.dispose();
    } finally {
      vi.useRealTimers();
    }
  });

  it('does not time out reads whose deadline passed while the page was stalled', async () => {
    vi.useFakeTimers();
    try {
      let now = 0;
      vi.spyOn(performance, 'now').mockImplementation(() => now);
      let answerWatch: (value: unknown) => void = () => {};
      invokeMock.mockImplementation((command: string) => {
        if (command === 'graphql_cache_watch')
          return new Promise((resolve) => {
            answerWatch = resolve;
          });
        if (command === 'graphql_cache_read') return new Promise(() => {});
        return Promise.resolve(null);
      });
      const host = createTauriCacheHost({
        scope: 'scope-1',
        requestTimeoutMs: 50,
      });

      const watch = host.watchQuery?.({ opKey: 1, query: '{ x }' });
      const read = host.readQuery({ query: '{ y }' });
      const readTimedOut = expect(read).rejects.toThrow(
        'graphql cache ipc timeout: graphql_cache_read'
      );
      await vi.dynamicImportSettled();
      // The page stops running for 20 s. The engine answered meanwhile, but
      // that answer is queued behind the overdue deadline timer.
      now = 20_000;
      await vi.advanceTimersByTimeAsync(50);
      answerWatch({ kind: 'hit', data: { x: 1 }, revision: '2' });

      await expect(watch).resolves.toEqual({
        kind: 'hit',
        data: { x: 1 },
        revision: '2',
      });
      const stillWaiting = Symbol('still waiting');
      await expect(Promise.race([read, stillWaiting])).resolves.toBe(
        stillWaiting
      );
      // An engine that still does not answer once the page runs on time
      // fails the read as before.
      now += 50;
      await vi.advanceTimersByTimeAsync(50);
      await readTimedOut;
      host.dispose();
    } finally {
      vi.useRealTimers();
    }
  });

  it('tolerates a failed listener setup (no unhandled rejection)', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    try {
      listenMock.mockRejectedValue(new Error('listen exploded'));
      const host = createTauriCacheHost({ scope: 'scope-1' });
      // Flush the rejection through the catch handler.
      await Promise.resolve();
      await Promise.resolve();
      expect(warn).toHaveBeenCalledWith(
        'graphql cache ops-affected listener failed',
        expect.any(Error)
      );
      // dispose must not throw or re-reject.
      host.dispose();
      await Promise.resolve();
    } finally {
      warn.mockRestore();
    }
  });

  it('unsubscribes the event listener on dispose', async () => {
    const host = createTauriCacheHost({ scope: 'scope-1' });
    await Promise.resolve();
    host.dispose();
    await Promise.resolve();
    expect(unlisten).toHaveBeenCalled();
  });

  it('absorbs unlisten rejections on dispose', async () => {
    const unhandled: unknown[] = [];
    const record = (reason: unknown) => unhandled.push(reason);
    process.on('unhandledRejection', record);
    try {
      const rejectingUnlisten = vi.fn(() =>
        Promise.reject(new Error('listener already gone'))
      );
      listenMock.mockResolvedValue(rejectingUnlisten);
      const host = createTauriCacheHost({ scope: 'scope-1' });
      host.dispose();

      await vi.waitFor(() =>
        expect(rejectingUnlisten).toHaveBeenCalledTimes(
          listenMock.mock.calls.length
        )
      );
      await new Promise((resolve) => setTimeout(resolve, 0));
      expect(unhandled).toEqual([]);
    } finally {
      process.off('unhandledRejection', record);
    }
  });

  describe('calendar ranges', () => {
    const rangeArgs = { startMs: 0, endMs: 10, startDay: 0, endDay: 1 };
    const range = {
      kind: 'range',
      revision: '4',
      occurrenceKeys: ['GraphqlCalendarOccurrence:e1:k'],
      gaps: [],
      freshness: 'fresh',
      uncertainEventKeys: [],
      optimistic: false,
      watermark: [{ linkId: 'l1', seq: '3' }],
    };

    it('reads ranges, commits, and forwards uncertain calendar events', async () => {
      invokeMock.mockImplementation(async (command: string) => {
        if (command === 'graphql_cache_calendar_range') return range;
        if (command === 'graphql_cache_calendar_commit')
          return {
            revision: '5',
            revisionAdvanced: true,
            changed: ['GraphqlCalendarEvent:e2'],
            affectedOps: [],
            reset: false,
            revalidations: [],
          };
        return null;
      });
      const host = createTauriCacheHost({ scope: 'calendar-native' });
      try {
        await expect(host.calendarRange(rangeArgs)).resolves.toEqual(range);
        expect(invokeMock).toHaveBeenLastCalledWith(
          'graphql_cache_calendar_range',
          { request: rangeArgs }
        );
        const commit = { deletedEventKeys: ['GraphqlCalendarEvent:e2'] };
        await expect(
          host.calendarCommit(commit, TEST_AUTHORITY_GENERATION)
        ).resolves.toEqual({
          kind: 'committed',
          revision: '5',
          changed: ['GraphqlCalendarEvent:e2'],
        });
        expect(invokeMock).toHaveBeenLastCalledWith(
          'graphql_cache_calendar_commit',
          { commit, generation: TEST_AUTHORITY_GENERATION }
        );
        invokeMock.mockResolvedValue(null);
        const enqueued = host.enqueueOptimisticMutation(
          {
            generation: TEST_AUTHORITY_GENERATION,
            query: 'mutation M { m }',
            data: {},
            uuid: '00000000-0000-4000-8000-000000000001',
            uncertainCalendarEventKeys: ['GraphqlCalendarEvent:e1'],
          },
          { owner: 'runner', nowMs: 0, leaseExpiresAtMs: 1 }
        );
        await vi.waitFor(() =>
          expect(invokeMock).toHaveBeenLastCalledWith(
            'graphql_cache_enqueue_optimistic_mutation',
            expect.objectContaining({
              uncertainCalendarEventKeys: ['GraphqlCalendarEvent:e1'],
            })
          )
        );
        await enqueued;
      } finally {
        host.dispose();
      }
    });

    it('reports old native binaries as unsupported and stops probing them', async () => {
      invokeMock.mockImplementation(async (command: string) => {
        if (command === 'graphql_cache_calendar_range')
          throw 'Command graphql_cache_calendar_range not found';
        if (command === 'graphql_cache_read') return { kind: 'miss' };
        return null;
      });
      const host = createTauriCacheHost({ scope: 'old-native-calendar' });
      try {
        await expect(host.calendarRange(rangeArgs)).resolves.toEqual({
          kind: 'unsupported',
        });
        await expect(
          host.calendarCommit({ reset: true }, TEST_AUTHORITY_GENERATION)
        ).resolves.toEqual({
          kind: 'unsupported',
        });
        expect(
          invokeMock.mock.calls.filter(([command]) =>
            String(command).startsWith('graphql_cache_calendar_')
          )
        ).toHaveLength(1);
        await expect(host.readQuery({ query: '{ x }' })).resolves.toEqual({
          kind: 'miss',
        });
      } finally {
        host.dispose();
      }
    });

    it('does not mistake other calendar failures for a missing command', async () => {
      invokeMock.mockImplementation(async (command: string) => {
        if (command === 'graphql_cache_calendar_range')
          throw 'invalid calendar cache key';
        return null;
      });
      const host = createTauriCacheHost({ scope: 'calendar-error' });
      try {
        await expect(host.calendarRange(rangeArgs)).rejects.toThrow(
          'invalid calendar cache key'
        );
        invokeMock.mockImplementation(async (command: string) =>
          command === 'graphql_cache_calendar_range' ? range : null
        );
        await expect(host.calendarRange(rangeArgs)).resolves.toEqual(range);
      } finally {
        host.dispose();
      }
    });
  });

  describe('streamed sync', () => {
    const syncArgs: SyncStartArgs = {
      url: 'https://example.test/items/soup/graphql/stream',
      headers: { 'x-macro-mail-cache-profile': 'v5' },
      pass: 'first',
      queries: {},
    };
    const completed: SyncRunOutcome = {
      ok: true,
      result: {
        reason: 'complete',
        durationMs: 12,
        bytes: 340,
        lanes: [{ id: 'tasks', pages: 1, items: 2, writeMs: 3, done: true }],
      },
    };

    it('runs natively for as long as the stream lasts', async () => {
      vi.useFakeTimers();
      const host = createTauriCacheHost({
        scope: 'sync-start',
        requestTimeoutMs: 50,
      });
      try {
        const run = Promise.withResolvers<SyncRunOutcome>();
        invokeMock.mockImplementation((command: string) =>
          command === 'graphql_cache_sync_start'
            ? run.promise
            : Promise.resolve(null)
        );
        const outcome = host.sync!.start(syncArgs);
        await vi.dynamicImportSettled();
        // Longer than the IPC timeout every other command has.
        await vi.advanceTimersByTimeAsync(60);
        run.resolve(completed);

        await expect(outcome).resolves.toEqual(completed);
        expect(invokeMock).toHaveBeenCalledWith('graphql_cache_sync_start', {
          args: syncArgs,
        });
      } finally {
        host.dispose();
        vi.useRealTimers();
      }
    });

    it('answers a failed call as stopped and stops the run it may have started', async () => {
      invokeMock.mockImplementation(async (command: string) => {
        if (command === 'graphql_cache_sync_start')
          throw 'graphql cache not initialized';
        return null;
      });
      const host = createTauriCacheHost({ scope: 'sync-failures' });
      try {
        await expect(host.sync!.start(syncArgs)).resolves.toEqual({
          ok: false,
          failure: { kind: 'aborted' },
        });
        // A run the failed call may have started would have no owner.
        await vi.waitFor(() =>
          expect(invokeMock).toHaveBeenCalledWith('graphql_cache_sync_stop', {})
        );
      } finally {
        host.dispose();
      }
    });

    it('stops runs through the native command', async () => {
      invokeMock.mockImplementation(async () => null);
      const host = createTauriCacheHost({ scope: 'sync-stop' });
      try {
        await host.sync!.stop();
        expect(invokeMock).toHaveBeenCalledWith('graphql_cache_sync_stop', {});
      } finally {
        host.dispose();
      }
    });

    it('never sends a start that a stop overtook while the cache opened', async () => {
      const opened = Promise.withResolvers<null>();
      invokeMock.mockImplementation((command: string) =>
        command === 'graphql_cache_init_with_schema'
          ? opened.promise
          : Promise.resolve(null)
      );
      const host = createTauriCacheHost({ scope: 'sync-start-overtaken' });
      try {
        const outcome = host.sync!.start(syncArgs);
        const stopped = host.sync!.stop();
        opened.resolve(null);
        await expect(outcome).resolves.toEqual({
          ok: false,
          failure: { kind: 'aborted' },
        });
        await stopped;
        expect(invokeMock).not.toHaveBeenCalledWith(
          'graphql_cache_sync_start',
          expect.anything()
        );
      } finally {
        host.dispose();
      }
    });

    it('stops again when a start sent before the stop is still unsettled', async () => {
      const run = Promise.withResolvers<SyncRunOutcome>();
      invokeMock.mockImplementation((command: string) =>
        command === 'graphql_cache_sync_start'
          ? run.promise
          : Promise.resolve(null)
      );
      const host = createTauriCacheHost({ scope: 'sync-start-in-flight' });
      const stops = () =>
        invokeMock.mock.calls.filter(
          ([command]) => command === 'graphql_cache_sync_stop'
        ).length;
      try {
        const outcome = host.sync!.start(syncArgs);
        await vi.waitFor(() =>
          expect(invokeMock).toHaveBeenCalledWith('graphql_cache_sync_start', {
            args: syncArgs,
          })
        );
        // The stop may have reached the plugin before the start registered.
        await host.sync!.stop();
        expect(stops()).toBe(2);
        run.resolve(completed);
        await outcome;
        // With no start in flight, one stop is all it sends.
        await host.sync!.stop();
        expect(stops()).toBe(3);
      } finally {
        host.dispose();
      }
    });

    it('asks an older native build without the sync fence only once', async () => {
      invokeMock.mockImplementation((command: string) =>
        command === 'graphql_cache_sync_fence'
          ? Promise.reject(
              new Error('Command graphql_cache_sync_fence not found')
            )
          : Promise.resolve(null)
      );
      const host = createTauriCacheHost({ scope: 'sync-fence-missing' });
      try {
        const keys = ['GraphqlSoupEmailThread:thread-1'];
        await expect(host.sync!.fence(keys)).resolves.toBeUndefined();
        await expect(host.sync!.fence(keys)).resolves.toBeUndefined();
        expect(
          invokeMock.mock.calls.filter(
            ([command]) => command === 'graphql_cache_sync_fence'
          )
        ).toHaveLength(1);
      } finally {
        host.dispose();
      }
    });

    it('reads saved lane state, and says when an older native build cannot', async () => {
      const lanes = [
        {
          id: 'tasks',
          resume: null,
          pages: 2,
          items: 40,
          passStartedAt: '2026-11-02T11:00:00.000Z',
          completedAt: '2026-11-02T11:00:04.000Z',
          watermark: '2026-11-02T11:00:00.000Z',
        },
      ];
      let missing = false;
      invokeMock.mockImplementation((command: string) => {
        if (command !== 'graphql_cache_sync_lanes')
          return Promise.resolve(null);
        // Tauri rejects with the error string, not an `Error`.
        return missing
          ? Promise.reject('Command graphql_cache_sync_lanes not found')
          : Promise.resolve(lanes);
      });
      const host = createTauriCacheHost({ scope: 'sync-lanes' });
      try {
        await expect(host.sync!.lanes()).resolves.toEqual(lanes);
        missing = true;
        await expect(host.sync!.lanes()).resolves.toBeUndefined();
      } finally {
        host.dispose();
      }
    });

    it('has no run to stop when the native cache failed to start', async () => {
      invokeMock.mockImplementation((command: string) =>
        command === 'graphql_cache_init_with_schema'
          ? Promise.reject(new Error('init failed'))
          : Promise.resolve(null)
      );
      const host = createTauriCacheHost({
        scope: 'sync-no-cache',
        onInitializationError: () => {},
      });
      try {
        await expect(host.sync!.stop()).resolves.toBeUndefined();
        expect(invokeMock).not.toHaveBeenCalledWith(
          'graphql_cache_sync_stop',
          expect.anything()
        );
      } finally {
        host.dispose();
      }
    });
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
