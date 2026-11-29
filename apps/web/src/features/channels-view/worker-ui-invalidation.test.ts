import { type ChannelEntity, isChannelEntity } from '@entity';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { type Client, CombinedError, type OperationResult } from '@urql/core';
import {
  createComponent,
  createComputed,
  createMemo,
  createRoot,
  createSignal,
} from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { makeSubject } from 'wonka';
import {
  TEST_AUTHORITY_GENERATION,
  testAuthority,
} from '../../lib/graphql-cache/authority-fixture';
import type { CacheHost } from '../../lib/graphql-cache/host/types';
import { createWorkerCacheHost } from '../../lib/graphql-cache/host/worker-host';
import {
  LinkedMessageChannel,
  type LinkedMessagePort,
  originLocks,
} from '../../lib/graphql-cache/host/worker-host.integration-helpers';
import {
  type EntityFilterCacheArgs,
  type EntityFilterCacheResult,
  parseCacheRevision,
} from '../../lib/graphql-cache/protocol';
import { installCacheCoordinatorWorker } from '../../lib/graphql-cache/worker/cache-coordinator-runtime';
import { installCacheEngineWorker } from '../../lib/graphql-cache/worker/cache-engine-runtime';
import { CoordinatorRouter } from '../../lib/graphql-cache/worker/coordinator-router';
import { CacheWorkerCore } from '../../lib/graphql-cache/worker/worker-core';

const runtimeState = vi.hoisted(() => ({
  engine: undefined as ReturnType<typeof createChannelCacheEngine> | undefined,
  host: undefined as CacheHost | undefined,
  client: undefined as Client | undefined,
}));

vi.mock('../../lib/graphql-cache/worker/wasm-module', async () => {
  const { cacheDatabaseIdentity } = await import(
    '../../lib/graphql-cache/worker/coordinator-protocol'
  );
  return {
    cacheWasmLinearMemoryBytes: () => 0,
    setCompiledEngineExchange: () => {},
    loadCacheWasm: async () => ({
      cacheDatabaseIdentity,
      openCache: async () => {
        if (!runtimeState.engine)
          throw new Error('test engine not initialized');
        return runtimeState.engine;
      },
      openCacheWithOutcome: async (
        _scope: string,
        _hotCapacity?: number,
        awaitStorageGrant?: () => Promise<void>
      ) => {
        if (!runtimeState.engine)
          throw new Error('test engine not initialized');
        await awaitStorageGrant?.();
        return {
          engine: runtimeState.engine,
          outcome: 'opened-existing' as const,
        };
      },
    }),
  };
});

vi.mock('@core/context/user', () => ({
  useUserId: () => () => 'user-1',
  useIsAuthenticated: () => () => true,
}));

vi.mock(
  '../../lib/service-clients/service-storage/graphql-soup',
  async (importOriginal) => {
    const actual =
      await importOriginal<
        typeof import('../../lib/service-clients/service-storage/graphql-soup')
      >();
    return {
      ...actual,
      getGraphqlSoupCacheHost: () => runtimeState.host,
      getGraphqlSoupClient: () => {
        if (!runtimeState.client)
          throw new Error('test client not initialized');
        return runtimeState.client;
      },
      hasGraphqlCacheHost: () => Boolean(runtimeState.host),
    };
  }
);
vi.mock(
  '../../lib/service-clients/service-storage/graphql-soup-transport',
  async (importOriginal) => ({
    ...(await importOriginal<
      typeof import('../../lib/service-clients/service-storage/graphql-soup-transport')
    >()),
    graphqlSoupProjectionSupported: () => true,
  })
);

import { useCachedChannelsByIds } from '../../lib/queries/channel/by-ids';
import {
  channelNotificationRefresh,
  disposeChannelNotificationRefresh,
} from '../../lib/queries/channel/notification-refresh';
import { channelListRow } from '../../lib/queries/soup/graphql/channel-list-row';
import { createGraphqlSoupItemsQuery } from '../../lib/queries/soup/graphql/items';

type WireNotification = {
  id: string;
  state: 'UNREAD' | 'READ';
  createdAt: string;
};

type WireChannel = {
  __typename: 'GraphqlSoupChannel';
  id: string;
  channelName: string;
  channelType: 'TEAM';
  ownerId: string;
  organizationId: string | null;
  channelTeamId: string | null;
  createdAt: string;
  updatedAt: string;
  isFavorited: boolean;
  isParticipant: boolean;
  viewedAt: string | null;
  interactedAt: string | null;
  latestMessage: null;
  latestNonThreadMessage: null;
  participants: Array<{
    channelId: string;
    userId: string;
    role: string;
    joinedAt: string;
    leftAt: string | null;
  }>;
  notifications: [];
  unreadNotifications: WireNotification[];
  unreadMentions: [];
};

function makeWireChannel(
  id: string,
  overrides: Partial<WireChannel> = {}
): WireChannel {
  return {
    __typename: 'GraphqlSoupChannel',
    id,
    channelName: `Channel ${id}`,
    channelType: 'TEAM',
    ownerId: 'owner-1',
    organizationId: 'org-1',
    channelTeamId: 'team-1',
    createdAt: '2026-11-25T10:00:00.000Z',
    updatedAt: '2026-11-25T10:00:00.000Z',
    isFavorited: false,
    isParticipant: true,
    viewedAt: null,
    interactedAt: null,
    latestMessage: null,
    latestNonThreadMessage: null,
    participants: [
      {
        channelId: id,
        userId: 'user-1',
        role: 'MEMBER',
        joinedAt: '2026-11-25T10:00:00.000Z',
        leftAt: null,
      },
    ],
    notifications: [],
    unreadNotifications: [],
    unreadMentions: [],
    ...overrides,
  };
}

type TrackedView = {
  id: string;
  observationId: string;
  filter: (channel: WireChannel) => boolean;
  lastKeys: string[];
  lastRecords: Map<string, string>;
};

function predicateForFilter(
  filters: Record<string, unknown> | undefined
): (channel: WireChannel) => boolean {
  const serialized = JSON.stringify(filters ?? {});
  const ids = serialized.match(/ch-[a-z0-9-]+/g);
  if (ids && ids.length > 0) {
    const allowed = new Set(ids);
    return (channel) => allowed.has(channel.id);
  }
  return (channel) => channel.isParticipant;
}

/**
 * Stateful in-memory channel cache engine behind the real `CacheWorkerCore`.
 * Computes real `observationId`s and `unchangedViews` proofs from each view's
 * matching keys and projected record contents.
 */
function createChannelCacheEngine(initial: WireChannel[]) {
  const channels = new Map<string, WireChannel>(
    initial.map((ch) => [`GraphqlSoupChannel:${ch.id}`, structuredClone(ch)])
  );
  const views = new Map<string, TrackedView>();
  const entityFilterCalls = new Map<string, number>();
  let revision = 1;

  const evaluateMatches = (filter: (channel: WireChannel) => boolean) => {
    const matched = [...channels.entries()]
      .filter(([, record]) => filter(record))
      .sort(([a], [b]) => a.localeCompare(b));
    return {
      keys: matched.map(([key]) => key),
      serialized: new Map(
        matched.map(([key, record]) => [key, JSON.stringify(record)])
      ),
      records: matched,
    };
  };

  const applyChannelData = (data: unknown): string[] => {
    const payload = data as { channels?: WireChannel[] } | undefined;
    const changed: string[] = [];
    for (const incoming of payload?.channels ?? []) {
      const key = `GraphqlSoupChannel:${incoming.id}`;
      channels.set(key, structuredClone(incoming));
      changed.push(key);
    }
    return changed;
  };

  const computeUnchangedViews = (): string[] => {
    const unchanged: string[] = [];
    for (const view of views.values()) {
      const next = evaluateMatches(view.filter);
      const sameKeys =
        next.keys.length === view.lastKeys.length &&
        next.keys.every((key, index) => key === view.lastKeys[index]);
      const sameRows =
        sameKeys &&
        next.keys.every(
          (key) => next.serialized.get(key) === view.lastRecords.get(key)
        );
      if (sameRows) unchanged.push(view.observationId);
    }
    return unchanged;
  };

  return {
    entityFilterCalls,
    evictChannel: (id: string) => {
      channels.delete(`GraphqlSoupChannel:${id}`);
    },
    currentAuthority: async (identity: string) => testAuthority(identity),
    currentRevision: async () => parseCacheRevision(String(revision)),
    currentStorageGeneration: async () =>
      '00000000-0000-7000-8000-000000000001',
    readQuery: async () => ({ kind: 'miss' as const }),
    readRecordsByKeys: async () => ({
      revision: parseCacheRevision(String(revision)),
      records: [],
    }),
    entityFilter: async (
      args: EntityFilterCacheArgs
    ): Promise<EntityFilterCacheResult> => {
      const live = args.liveQuery;
      if (!live) {
        return {
          kind: 'reconciled',
          revision: parseCacheRevision(String(revision)),
          keys: [],
          retainedKeys: [],
          optimistic: false,
        };
      }
      if (live.release) {
        views.delete(live.id);
        return {
          kind: 'live-query',
          revision: parseCacheRevision(String(revision)),
          reset: false,
          upserts: [],
          patches: [],
          removed: [],
          retainedKeys: [],
          optimistic: false,
        };
      }

      entityFilterCalls.set(live.id, (entityFilterCalls.get(live.id) ?? 0) + 1);
      // A view that asks for channel-list rows gets them shaped, as the engine
      // shapes them; a changed shaped row is sent whole.
      const sent = (record: WireChannel) =>
        live.row
          ? channelListRow(structuredClone(record) as never)
          : structuredClone(record);
      const filter = predicateForFilter(
        args.filters as Record<string, unknown> | undefined
      );
      const next = evaluateMatches(filter);
      const existing = views.get(live.id);
      const observationId = existing?.observationId ?? `obs:${live.id}`;

      if (!existing) {
        views.set(live.id, {
          id: live.id,
          observationId,
          filter,
          lastKeys: next.keys,
          lastRecords: next.serialized,
        });
        return {
          kind: 'live-query',
          revision: parseCacheRevision(String(revision)),
          observationId,
          reset: true,
          keys: next.keys,
          upserts: next.records.map(([recordKey, record]) => ({
            recordKey,
            record: sent(record),
            identity: { mutationUuid: null, pending: false },
          })),
          patches: [],
          removed: [],
          retainedKeys: [],
          optimistic: false,
        };
      }

      const prevKeySet = new Set(existing.lastKeys);
      const nextKeySet = new Set(next.keys);
      const removed = existing.lastKeys.filter((key) => !nextKeySet.has(key));
      const upserts: Array<{
        recordKey: string;
        record: unknown;
        identity: { mutationUuid: null; pending: false };
      }> = [];
      const patches: Array<{
        recordKey: string;
        fields: Array<{ path: string[]; value: unknown }>;
        identity: { mutationUuid: null; pending: false };
      }> = [];

      for (const [recordKey, record] of next.records) {
        const prevJson = existing.lastRecords.get(recordKey);
        const nextJson = next.serialized.get(recordKey);
        if (
          !prevKeySet.has(recordKey) ||
          (live.row !== undefined && prevJson !== nextJson)
        ) {
          upserts.push({
            recordKey,
            record: sent(record),
            identity: { mutationUuid: null, pending: false },
          });
          continue;
        }
        if (prevJson !== nextJson && prevJson !== undefined) {
          const prevRecord = JSON.parse(prevJson) as WireChannel;
          const fields: Array<{ path: string[]; value: unknown }> = [];
          for (const field of [
            'unreadNotifications',
            'channelName',
            'isParticipant',
            'updatedAt',
          ] as const) {
            if (
              JSON.stringify(prevRecord[field]) !==
              JSON.stringify(record[field])
            ) {
              fields.push({
                path: [field],
                value: structuredClone(record[field]),
              });
            }
          }
          if (fields.length > 0) {
            patches.push({
              recordKey,
              fields,
              identity: { mutationUuid: null, pending: false },
            });
          }
        }
      }

      existing.lastKeys = next.keys;
      existing.lastRecords = next.serialized;
      return {
        kind: 'live-query',
        revision: parseCacheRevision(String(revision)),
        observationId,
        reset: false,
        keys: next.keys,
        upserts,
        patches,
        removed,
        retainedKeys: [],
        optimistic: false,
      };
    },
    hydrateQuery: async (
      _query: string,
      _operationName: string | undefined,
      _variables: Record<string, unknown> | undefined,
      data: unknown
    ) => {
      const changed = applyChannelData(data);
      revision += 1;
      return {
        data: null,
        revision: parseCacheRevision(String(revision)),
        revisionAdvanced: true,
        reset: false,
        changed,
        affectedOps: [],
        unchangedViews: computeUnchangedViews(),
      };
    },
    writeQuery: async (
      _meta: unknown,
      _query: string,
      _operationName: string | undefined,
      _variables: Record<string, unknown> | undefined,
      data: unknown
    ) => {
      const changed = applyChannelData(data);
      revision += 1;
      // Foreground write_query omits unchangedViews in cache-wasm shell.rs:539.
      return {
        revision: parseCacheRevision(String(revision)),
        revisionAdvanced: true,
        reset: false,
        changed,
        affectedOps: [],
      };
    },
  };
}

describe('worker-to-UI invalidation through CacheWorkerCore and CoordinatorCore', () => {
  beforeEach(() => {
    const locks = originLocks();
    localStorage.clear();
    localStorage.setItem('graphql-cache:scope', 'worker-ui-test');

    const router = new CoordinatorRouter({
      verifyTabLockHeld: async () => true,
      watchTabLock: () => () => undefined,
    });

    vi.stubGlobal('MessageChannel', LinkedMessageChannel);
    vi.stubGlobal(
      'SharedWorker',
      class {
        onerror: ((event: ErrorEvent) => unknown) | null = null;
        readonly port: LinkedMessagePort;

        constructor() {
          const channel = new LinkedMessageChannel();
          this.port = channel.port1;
          installCacheCoordinatorWorker({
            endpoint: channel.port2 as unknown as MessagePort,
            router,
          });
        }
      }
    );
    vi.stubGlobal(
      'Worker',
      class {
        onerror: ((event: ErrorEvent) => unknown) | null = null;
        onmessageerror: ((event: MessageEvent) => unknown) | null = null;
        private readonly scope = {
          onmessage: null as ((event: MessageEvent<unknown>) => void) | null,
          close: () => {},
        };

        constructor() {
          installCacheEngineWorker({
            scope: this.scope,
            createCore: (options) => new CacheWorkerCore(options),
            findOwnerLock: async () => ({}),
          });
        }

        postMessage(message: unknown, transfer: Transferable[]): void {
          this.scope.onmessage?.({
            data: message,
            ports: transfer,
          } as unknown as MessageEvent);
        }

        terminate(): void {}
      }
    );
    vi.stubGlobal('navigator', {
      locks,
      storage: { getDirectory: vi.fn() },
    });

    runtimeState.client = {
      executeQuery: () => makeSubject().source,
    } as unknown as Client;
  });

  afterEach(async () => {
    if (runtimeState.client) {
      disposeChannelNotificationRefresh(runtimeState.client);
    }
    await runtimeState.host?.dispose();
    runtimeState.host = undefined;
    runtimeState.engine = undefined;
    runtimeState.client = undefined;
    vi.unstubAllGlobals();
  });

  it('propagates membership and unread-count changes from the cache worker to the UI while skipping unchanged views', async () => {
    const engine = createChannelCacheEngine([
      makeWireChannel('ch-1', { isParticipant: true }),
      makeWireChannel('ch-2', { isParticipant: true }),
      makeWireChannel('ch-3', { isParticipant: false }),
      makeWireChannel('ch-4', { isParticipant: false }),
      makeWireChannel('ch-other', { isParticipant: false }),
    ]);
    runtimeState.engine = engine;
    const host = createWorkerCacheHost({
      scope: 'worker-ui-test',
      requestTimeoutMs: 2_000,
      onInitializationError: vi.fn(),
      telemetry: { record: vi.fn(), flush: vi.fn() },
    });
    runtimeState.host = host;

    const joinedInput = () => ({
      limit: 50,
      sortMethod: 'CREATED_AT' as const,
      filters: { channelFilter: { literal: { isParticipant: true } } },
    });
    const byIdInput = () => ({
      limit: 50,
      sortMethod: 'CREATED_AT' as const,
      filters: {
        channelFilter: {
          or: {
            left: { literal: { channelId: 'ch-3' } },
            right: { literal: { channelId: 'ch-4' } },
          },
        },
      },
    });

    const {
      joinedQuery,
      byIdQuery,
      joinedIds,
      joinedUnread,
      byIdUnread,
      dispose,
    } = createRoot((dispose) => {
      const joinedQuery = createGraphqlSoupItemsQuery(joinedInput, () => ({
        enabled: true,
        projection: 'channel-list',
        cacheFirstEntities: [
          { entityType: 'CHANNEL', entityId: 'ch-1' },
          { entityType: 'CHANNEL', entityId: 'ch-2' },
        ],
      }));
      const byIdQuery = createGraphqlSoupItemsQuery(byIdInput, () => ({
        enabled: true,
        projection: 'channel-list',
        cacheFirstEntities: [
          { entityType: 'CHANNEL', entityId: 'ch-3' },
          { entityType: 'CHANNEL', entityId: 'ch-4' },
        ],
      }));
      const joinedChannels = createMemo(() =>
        (joinedQuery.data()?.entities ?? []).filter(isChannelEntity)
      );
      const byIdChannels = createMemo(() =>
        (byIdQuery.data()?.entities ?? []).filter(isChannelEntity)
      );
      const joinedIds = createMemo(() => joinedChannels().map((ch) => ch.id));
      const joinedUnread = createMemo(() =>
        Object.fromEntries(
          joinedChannels().map((ch) => [
            ch.id,
            ch.unreadNotifications?.length ?? 0,
          ])
        )
      );
      const byIdUnread = createMemo(() =>
        Object.fromEntries(
          byIdChannels().map((ch) => [
            ch.id,
            ch.unreadNotifications?.length ?? 0,
          ])
        )
      );
      return {
        joinedQuery,
        byIdQuery,
        joinedIds,
        joinedUnread,
        byIdUnread,
        dispose,
      };
    });

    try {
      await vi.waitFor(() => {
        expect(joinedQuery.cacheStatus?.()).toBe('ready');
        expect(byIdQuery.cacheStatus?.()).toBe('ready');
      });
      expect(joinedIds()).toEqual(['ch-1', 'ch-2']);
      expect(joinedUnread()).toEqual({ 'ch-1': 0, 'ch-2': 0 });
      expect(byIdUnread()).toEqual({ 'ch-3': 0, 'ch-4': 0 });

      const initialCalls = new Map(engine.entityFilterCalls);
      expect(initialCalls.size).toBe(2);
      const [joinedViewId, byIdViewId] = [...initialCalls.keys()];
      const ch2Before = joinedQuery
        .data()
        ?.entities.find(
          (entity): entity is ChannelEntity =>
            isChannelEntity(entity) && entity.id === 'ch-2'
        );

      // 1. Unrelated hydration flows through CacheWorkerCore -> Coordinator ->
      // WorkerCacheHost with unchangedViews covering both live queries:
      // neither view should re-run entityFilter.
      await host.hydrateQuery({
        generation: TEST_AUTHORITY_GENERATION,
        query: 'query HydrateUnrelated { channels { id } }',
        data: {
          channels: [
            makeWireChannel('ch-other', {
              isParticipant: false,
              channelName: 'Renamed unrelated channel',
            }),
          ],
        },
      });
      await new Promise((resolve) => setTimeout(resolve, 25));
      expect(engine.entityFilterCalls.get(joinedViewId)).toBe(
        initialCalls.get(joinedViewId)
      );
      expect(engine.entityFilterCalls.get(byIdViewId)).toBe(
        initialCalls.get(byIdViewId)
      );

      // 2. Real unread-count change on ch-1 through the worker: joinedView
      // refreshes and updates the UI unread count while byIdView skips.
      await host.hydrateQuery({
        generation: TEST_AUTHORITY_GENERATION,
        query:
          'query HydrateUnread { channels { id unreadNotifications { id } } }',
        data: {
          channels: [
            makeWireChannel('ch-1', {
              isParticipant: true,
              unreadNotifications: [
                {
                  id: 'notif-1',
                  state: 'UNREAD',
                  createdAt: '2026-11-25T12:00:00.000Z',
                },
              ],
            }),
          ],
        },
      });
      await vi.waitFor(() => {
        expect(joinedUnread()).toEqual({ 'ch-1': 1, 'ch-2': 0 });
      });
      expect(engine.entityFilterCalls.get(joinedViewId)).toBe(
        (initialCalls.get(joinedViewId) ?? 0) + 1
      );
      expect(engine.entityFilterCalls.get(byIdViewId)).toBe(
        initialCalls.get(byIdViewId)
      );
      // Unchanged sibling ch-2 keeps its projected ChannelEntity identity.
      const ch2AfterUnread = joinedQuery
        .data()
        ?.entities.find(
          (entity): entity is ChannelEntity =>
            isChannelEntity(entity) && entity.id === 'ch-2'
        );
      expect(ch2AfterUnread).toBe(ch2Before);

      // 3. Real membership change through the worker: viewer leaves ch-1 and
      // joins ch-5. joinedView drops ch-1 and adds ch-5 in the UI while
      // byIdView still skips.
      await host.hydrateQuery({
        generation: TEST_AUTHORITY_GENERATION,
        query: 'query HydrateMembership { channels { id isParticipant } }',
        data: {
          channels: [
            makeWireChannel('ch-1', { isParticipant: false }),
            makeWireChannel('ch-5', { isParticipant: true }),
          ],
        },
      });
      await vi.waitFor(() => {
        expect(joinedIds()).toEqual(['ch-2', 'ch-5']);
      });
      expect(engine.entityFilterCalls.get(byIdViewId)).toBe(
        initialCalls.get(byIdViewId)
      );

      // 4. Foreground writeQuery (which omits unchangedViews, matching
      // cache-wasm shell.rs) updates ch-3's unread count in the UI.
      await host.writeQuery({
        generation: TEST_AUTHORITY_GENERATION,
        query:
          'query WriteUnread { channels { id unreadNotifications { id } } }',
        data: {
          channels: [
            makeWireChannel('ch-3', {
              isParticipant: false,
              unreadNotifications: [
                {
                  id: 'notif-3a',
                  state: 'UNREAD',
                  createdAt: '2026-11-25T12:01:00.000Z',
                },
                {
                  id: 'notif-3b',
                  state: 'UNREAD',
                  createdAt: '2026-11-25T12:02:00.000Z',
                },
              ],
            }),
          ],
        },
      });
      await vi.waitFor(() => {
        expect(byIdUnread()).toEqual({ 'ch-3': 2, 'ch-4': 0 });
      });
    } finally {
      dispose();
    }
  });

  it('keeps a compacted channel visible across a cache miss and a 50 ms network fetch', async () => {
    const initialIds = Array.from(
      { length: 1501 },
      (_, index) => `ch-${String(index).padStart(4, '0')}`
    );
    const engine = createChannelCacheEngine(
      initialIds.map((id) => makeWireChannel(id, { isParticipant: true }))
    );
    runtimeState.engine = engine;
    const host = createWorkerCacheHost({
      scope: 'worker-ui-test',
      requestTimeoutMs: 2_000,
      onInitializationError: vi.fn(),
      telemetry: { record: vi.fn(), flush: vi.fn() },
    });
    runtimeState.host = host;

    let networkFetches = 0;
    const pendingFetches: Promise<void>[] = [];
    let fetchStarted!: () => void;
    const fetchStartedPromise = new Promise<void>((resolve) => {
      fetchStarted = resolve;
    });
    let releaseFetch!: () => void;
    const releaseFetchPromise = new Promise<void>((resolve) => {
      releaseFetch = resolve;
    });

    runtimeState.client = {
      executeQuery: (
        request: { variables?: unknown },
        opts?: Record<string, unknown>
      ) => {
        const subject = makeSubject<OperationResult>();
        const serialized = JSON.stringify(request?.variables ?? {});
        if (serialized.includes('ch-0000')) {
          networkFetches += 1;
          fetchStarted();
          pendingFetches.push(
            (async () => {
              await releaseFetchPromise;
              const restored = makeWireChannel('ch-0000', {
                isParticipant: true,
                channelName: 'Restored ch-0000',
              });
              await host.writeQuery({
                generation: TEST_AUTHORITY_GENERATION,
                query:
                  'query MissingChannels { user { soup { items { id } } } }',
                data: { channels: [restored] },
              });
              subject.next({
                operation: { ...request, context: opts ?? {} } as never,
                data: {
                  user: {
                    soup: {
                      items: [restored],
                      nextCursor: null,
                    },
                  },
                },
                stale: false,
                hasNext: false,
              });
              subject.complete();
            })()
          );
        }
        return subject.source;
      },
    } as unknown as Client;

    const queryClient = new QueryClient();
    let result!: ReturnType<typeof useCachedChannelsByIds>;
    let setIds!: (next: string[]) => void;
    let watchCompaction = false;
    const missingSnapshots: Array<{ ids: string[]; loading: boolean }> = [];

    const dispose = createRoot((dispose) => {
      const [ids, updateIds] = createSignal(initialIds);
      setIds = updateIds;
      createComponent(QueryClientProvider, {
        client: queryClient,
        get children() {
          result = useCachedChannelsByIds(ids, () => true);
          createComputed(() => {
            const list = result.channels();
            if (watchCompaction && !list.some((ch) => ch.id === 'ch-0000')) {
              missingSnapshots.push({
                ids: list.map((ch) => ch.id).sort(),
                loading: result.isLoading(),
              });
            }
          });
          return null;
        },
      });
      return dispose;
    });

    try {
      await vi.waitFor(
        () => {
          expect(result.channels()).toHaveLength(1501);
        },
        { timeout: 10_000 }
      );

      // Evict ch-0000 from the local cache so the receiving batch's predicate
      // misses it after compaction and falls back to the network fetch.
      engine.evictChannel('ch-0000');
      watchCompaction = true;

      const surviving = ['ch-0000', 'ch-0500', 'ch-1000', 'ch-1500'];
      setIds(surviving);

      // Wait until the real missing-entity network lookup starts, hold it open
      // for 50 ms, and confirm ch-0000 stays visible the entire time.
      await fetchStartedPromise;
      await new Promise((resolve) => setTimeout(resolve, 50));
      expect(
        result
          .channels()
          .map((ch) => ch.id)
          .sort()
      ).toEqual(surviving);
      expect(missingSnapshots).toEqual([]);

      releaseFetch();
      await Promise.all(pendingFetches);
      await vi.waitFor(() => {
        const ch0 = result.channels().find((ch) => ch.id === 'ch-0000');
        expect(ch0?.name).toBe('Restored ch-0000');
      });
      expect(networkFetches).toBeGreaterThanOrEqual(1);
      expect(missingSnapshots).toEqual([]);
    } finally {
      releaseFetch();
      dispose();
      queryClient.clear();
    }
  });

  it('keeps a compacted channel visible across a 50 ms fetch even after a previous lookup in the receiving batch failed for another ID', async () => {
    const initialIds = Array.from(
      { length: 1501 },
      (_, index) => `ch-${String(index).padStart(4, '0')}`
    );
    const engine = createChannelCacheEngine(
      initialIds.map((id) => makeWireChannel(id, { isParticipant: true }))
    );
    // Evict ch-0501 before initial mount so Batch 1's first missing-entity
    // lookup fails and leaves a stale batch error on Batch 1.
    engine.evictChannel('ch-0501');
    runtimeState.engine = engine;
    const host = createWorkerCacheHost({
      scope: 'worker-ui-test',
      requestTimeoutMs: 2_000,
      onInitializationError: vi.fn(),
      telemetry: { record: vi.fn(), flush: vi.fn() },
    });
    runtimeState.host = host;

    const pendingFetches: Promise<void>[] = [];
    let ch0000Started!: () => void;
    const ch0000StartedPromise = new Promise<void>((resolve) => {
      ch0000Started = resolve;
    });
    let releaseCh0000!: () => void;
    const releaseCh0000Promise = new Promise<void>((resolve) => {
      releaseCh0000 = resolve;
    });

    runtimeState.client = {
      executeQuery: (
        request: { variables?: unknown },
        opts?: Record<string, unknown>
      ) => {
        const subject = makeSubject<OperationResult>();
        const serialized = JSON.stringify(request?.variables ?? {});
        if (serialized.includes('ch-0501')) {
          pendingFetches.push(
            (async () => {
              await Promise.resolve();
              subject.next({
                operation: { ...request, context: opts ?? {} } as never,
                error: new CombinedError({
                  networkError: new Error('ch-0501 lookup failed'),
                }),
                stale: false,
                hasNext: false,
              });
              subject.complete();
            })()
          );
        } else if (serialized.includes('ch-0000')) {
          ch0000Started();
          pendingFetches.push(
            (async () => {
              await releaseCh0000Promise;
              const restored = makeWireChannel('ch-0000', {
                isParticipant: true,
                channelName: 'Restored ch-0000 after stale error',
              });
              await host.writeQuery({
                generation: TEST_AUTHORITY_GENERATION,
                query:
                  'query MissingChannels { user { soup { items { id } } } }',
                data: { channels: [restored] },
              });
              subject.next({
                operation: { ...request, context: opts ?? {} } as never,
                data: {
                  user: {
                    soup: {
                      items: [restored],
                      nextCursor: null,
                    },
                  },
                },
                stale: false,
                hasNext: false,
              });
              subject.complete();
            })()
          );
        }
        return subject.source;
      },
    } as unknown as Client;

    const queryClient = new QueryClient();
    let result!: ReturnType<typeof useCachedChannelsByIds>;
    let setIds!: (next: string[]) => void;
    let watchCompaction = false;
    const missingSnapshots: Array<{
      ids: string[];
      error: string | undefined;
    }> = [];

    const dispose = createRoot((dispose) => {
      const [ids, updateIds] = createSignal(initialIds);
      setIds = updateIds;
      createComponent(QueryClientProvider, {
        client: queryClient,
        get children() {
          result = useCachedChannelsByIds(ids, () => true);
          createComputed(() => {
            const list = result.channels();
            if (watchCompaction && !list.some((ch) => ch.id === 'ch-0000')) {
              missingSnapshots.push({
                ids: list.map((ch) => ch.id).sort(),
                error: result.error()?.message,
              });
            }
          });
          return null;
        },
      });
      return dispose;
    });

    try {
      await vi.waitFor(
        () => {
          expect(result.channels()).toHaveLength(1500);
          expect([...result.failedIds()]).toEqual(['ch-0501']);
          expect(result.error()).toBeDefined();
        },
        { timeout: 10_000 }
      );

      // Evict ch-0000, remove ch-0501 (and bucket 3), and leave bucket 0 (1 ID),
      // bucket 1 (2 IDs, previously errored on ch-0501), and bucket 2 (3 IDs) so
      // compaction merges bucket 0 directly into bucket 1.
      engine.evictChannel('ch-0000');
      watchCompaction = true;
      const surviving = [
        'ch-0000',
        'ch-0500',
        'ch-0502',
        'ch-1000',
        'ch-1001',
        'ch-1002',
      ];
      setIds(surviving);

      await ch0000StartedPromise;
      await new Promise((resolve) => setTimeout(resolve, 50));
      expect(
        result
          .channels()
          .map((ch) => ch.id)
          .sort()
      ).toEqual(surviving);
      expect(result.error()).toBeUndefined();
      expect(missingSnapshots).toEqual([]);

      releaseCh0000();
      await Promise.all(pendingFetches);
      await vi.waitFor(() => {
        const ch0 = result.channels().find((ch) => ch.id === 'ch-0000');
        expect(ch0?.name).toBe('Restored ch-0000 after stale error');
      });
      expect([...result.failedIds()]).toEqual([]);
      expect(result.error()).toBeUndefined();
      expect(missingSnapshots).toEqual([]);
    } finally {
      releaseCh0000();
      dispose();
      queryClient.clear();
    }
  });

  it('keeps a compacted channel visible while pending when another failed ID stays in the receiving batch, then retires and retries on a new failure', async () => {
    const initialIds = Array.from(
      { length: 1501 },
      (_, index) => `ch-${String(index).padStart(4, '0')}`
    );
    const engine = createChannelCacheEngine(
      initialIds.map((id) => makeWireChannel(id, { isParticipant: true }))
    );
    engine.evictChannel('ch-0501');
    runtimeState.engine = engine;
    const host = createWorkerCacheHost({
      scope: 'worker-ui-test',
      requestTimeoutMs: 2_000,
      onInitializationError: vi.fn(),
      telemetry: { record: vi.fn(), flush: vi.fn() },
    });
    runtimeState.host = host;

    const pendingFetches: Promise<void>[] = [];
    let combinedAttempts = 0;
    let combinedStarted!: () => void;
    const combinedStartedPromise = new Promise<void>((resolve) => {
      combinedStarted = resolve;
    });
    let releaseCombinedFailure!: () => void;
    const releaseCombinedFailurePromise = new Promise<void>((resolve) => {
      releaseCombinedFailure = resolve;
    });

    runtimeState.client = {
      executeQuery: (
        request: { variables?: unknown },
        opts?: Record<string, unknown>
      ) => {
        const subject = makeSubject<OperationResult>();
        const serialized = JSON.stringify(request?.variables ?? {});
        if (serialized.includes('ch-0000') && serialized.includes('ch-0501')) {
          combinedAttempts += 1;
          const attempt = combinedAttempts;
          if (attempt === 1) {
            combinedStarted();
            pendingFetches.push(
              (async () => {
                await releaseCombinedFailurePromise;
                subject.next({
                  operation: { ...request, context: opts ?? {} } as never,
                  error: new CombinedError({
                    networkError: new Error('combined lookup failed'),
                  }),
                  stale: false,
                  hasNext: false,
                });
                subject.complete();
              })()
            );
          } else {
            pendingFetches.push(
              (async () => {
                await Promise.resolve();
                const restored = makeWireChannel('ch-0000', {
                  isParticipant: true,
                  channelName: 'Recovered ch-0000 on retry',
                });
                await host.writeQuery({
                  generation: TEST_AUTHORITY_GENERATION,
                  query:
                    'query MissingChannels { user { soup { items { id } } } }',
                  data: { channels: [restored] },
                });
                subject.next({
                  operation: { ...request, context: opts ?? {} } as never,
                  data: {
                    user: {
                      soup: {
                        items: [restored],
                        nextCursor: null,
                      },
                    },
                  },
                  stale: false,
                  hasNext: false,
                });
                subject.complete();
              })()
            );
          }
        } else if (serialized.includes('ch-0501')) {
          pendingFetches.push(
            (async () => {
              await Promise.resolve();
              subject.next({
                operation: { ...request, context: opts ?? {} } as never,
                error: new CombinedError({
                  networkError: new Error('initial ch-0501 failure'),
                }),
                stale: false,
                hasNext: false,
              });
              subject.complete();
            })()
          );
        }
        return subject.source;
      },
    } as unknown as Client;

    const queryClient = new QueryClient();
    let result!: ReturnType<typeof useCachedChannelsByIds>;
    let setIds!: (next: string[]) => void;
    let watchPending = false;
    const missingWhilePending: string[][] = [];

    const dispose = createRoot((dispose) => {
      const [ids, updateIds] = createSignal(initialIds);
      setIds = updateIds;
      createComponent(QueryClientProvider, {
        client: queryClient,
        get children() {
          result = useCachedChannelsByIds(ids, () => true);
          createComputed(() => {
            const list = result.channels();
            if (watchPending && !list.some((ch) => ch.id === 'ch-0000')) {
              missingWhilePending.push(list.map((ch) => ch.id).sort());
            }
          });
          return null;
        },
      });
      return dispose;
    });

    try {
      await vi.waitFor(
        () => {
          expect(result.channels()).toHaveLength(1500);
          expect([...result.failedIds()]).toEqual(['ch-0501']);
        },
        { timeout: 10_000 }
      );

      // Keep failed ch-0501 in bucket 1 while compacting evicted ch-0000 into it.
      engine.evictChannel('ch-0000');
      watchPending = true;
      setIds([
        'ch-0000',
        'ch-0500',
        'ch-0501',
        'ch-1000',
        'ch-1001',
        'ch-1002',
      ]);

      await combinedStartedPromise;
      await new Promise((resolve) => setTimeout(resolve, 50));
      expect(
        result
          .channels()
          .map((ch) => ch.id)
          .sort()
      ).toEqual(['ch-0000', 'ch-0500', 'ch-1000', 'ch-1001', 'ch-1002']);
      expect(missingWhilePending).toEqual([]);

      // Now fail the post-handoff lookup for [ch-0000, ch-0501]: ch-0000 must
      // retire from handoff so both missing IDs report failure and retry works.
      watchPending = false;
      releaseCombinedFailure();
      await vi.waitFor(() => {
        expect([...result.failedIds()].sort()).toEqual(['ch-0000', 'ch-0501']);
        expect(result.error()?.message).toContain('combined lookup failed');
      });
      expect(result.channels().some((ch) => ch.id === 'ch-0000')).toBe(false);

      // Retry restores ch-0000 and marks deleted ch-0501 as unavailable.
      await result.retry();
      await Promise.all(pendingFetches);
      await vi.waitFor(() => {
        expect(result.channels().find((ch) => ch.id === 'ch-0000')?.name).toBe(
          'Recovered ch-0000 on retry'
        );
        expect([...result.failedIds()]).toEqual([]);
        expect([...result.unavailableIds()]).toEqual(['ch-0501']);
      });
    } finally {
      releaseCombinedFailure();
      dispose();
      queryClient.clear();
    }
  });

  it('keeps a compacted channel visible when compaction interrupts an in-flight retry on the receiving batch', async () => {
    const initialIds = Array.from(
      { length: 1501 },
      (_, index) => `ch-${String(index).padStart(4, '0')}`
    );
    const engine = createChannelCacheEngine(
      initialIds.map((id) => makeWireChannel(id, { isParticipant: true }))
    );
    engine.evictChannel('ch-0501');
    runtimeState.engine = engine;
    const host = createWorkerCacheHost({
      scope: 'worker-ui-test',
      requestTimeoutMs: 2_000,
      onInitializationError: vi.fn(),
      telemetry: { record: vi.fn(), flush: vi.fn() },
    });
    runtimeState.host = host;

    const pendingFetches: Promise<void>[] = [];
    let ch0501Attempts = 0;
    let retryStarted!: () => void;
    const retryStartedPromise = new Promise<void>((resolve) => {
      retryStarted = resolve;
    });
    let releaseOldRetry!: () => void;
    const releaseOldRetryPromise = new Promise<void>((resolve) => {
      releaseOldRetry = resolve;
    });
    let ch0000Started!: () => void;
    const ch0000StartedPromise = new Promise<void>((resolve) => {
      ch0000Started = resolve;
    });
    let releaseCh0000!: () => void;
    const releaseCh0000Promise = new Promise<void>((resolve) => {
      releaseCh0000 = resolve;
    });

    runtimeState.client = {
      executeQuery: (
        request: { variables?: unknown },
        opts?: Record<string, unknown>
      ) => {
        const subject = makeSubject<OperationResult>();
        const serialized = JSON.stringify(request?.variables ?? {});
        if (serialized.includes('ch-0501')) {
          ch0501Attempts += 1;
          const attempt = ch0501Attempts;
          if (attempt === 1) {
            pendingFetches.push(
              (async () => {
                await Promise.resolve();
                subject.next({
                  operation: { ...request, context: opts ?? {} } as never,
                  error: new CombinedError({
                    networkError: new Error('ch-0501 failed'),
                  }),
                  stale: false,
                  hasNext: false,
                });
                subject.complete();
              })()
            );
          } else {
            retryStarted();
            pendingFetches.push(
              (async () => {
                await releaseOldRetryPromise;
                subject.next({
                  operation: { ...request, context: opts ?? {} } as never,
                  error: new CombinedError({
                    networkError: new Error('stale retry failed'),
                  }),
                  stale: false,
                  hasNext: false,
                });
                subject.complete();
              })()
            );
          }
        } else if (serialized.includes('ch-0000')) {
          ch0000Started();
          pendingFetches.push(
            (async () => {
              await releaseCh0000Promise;
              const restored = makeWireChannel('ch-0000', {
                isParticipant: true,
                channelName: 'Restored ch-0000 after interrupted retry',
              });
              await host.writeQuery({
                generation: TEST_AUTHORITY_GENERATION,
                query:
                  'query MissingChannels { user { soup { items { id } } } }',
                data: { channels: [restored] },
              });
              subject.next({
                operation: { ...request, context: opts ?? {} } as never,
                data: {
                  user: {
                    soup: {
                      items: [restored],
                      nextCursor: null,
                    },
                  },
                },
                stale: false,
                hasNext: false,
              });
              subject.complete();
            })()
          );
        }
        return subject.source;
      },
    } as unknown as Client;

    const queryClient = new QueryClient();
    let result!: ReturnType<typeof useCachedChannelsByIds>;
    let setIds!: (next: string[]) => void;
    let watchCompaction = false;
    const missingSnapshots: string[][] = [];

    const dispose = createRoot((dispose) => {
      const [ids, updateIds] = createSignal(initialIds);
      setIds = updateIds;
      createComponent(QueryClientProvider, {
        client: queryClient,
        get children() {
          result = useCachedChannelsByIds(ids, () => true);
          createComputed(() => {
            const list = result.channels();
            if (watchCompaction && !list.some((ch) => ch.id === 'ch-0000')) {
              missingSnapshots.push(list.map((ch) => ch.id).sort());
            }
          });
          return null;
        },
      });
      return dispose;
    });

    try {
      await vi.waitFor(
        () => {
          expect(result.channels()).toHaveLength(1500);
          expect([...result.failedIds()]).toEqual(['ch-0501']);
        },
        { timeout: 10_000 }
      );

      // Start retrying Batch 1 and hold the retry in flight.
      const retryPromise = result.retry();
      await retryStartedPromise;

      // Compact evicted ch-0000 into Batch 1 while Batch 1 is mid-retry.
      engine.evictChannel('ch-0000');
      watchCompaction = true;
      const surviving = [
        'ch-0000',
        'ch-0500',
        'ch-0502',
        'ch-1000',
        'ch-1001',
        'ch-1002',
      ];
      setIds(surviving);

      await ch0000StartedPromise;
      // Fail the superseded ch-0501 retry while ch-0000's fetch is held open.
      releaseOldRetry();
      await retryPromise;
      await new Promise((resolve) => setTimeout(resolve, 50));
      expect(
        result
          .channels()
          .map((ch) => ch.id)
          .sort()
      ).toEqual(surviving);
      expect(missingSnapshots).toEqual([]);

      releaseCh0000();
      await Promise.all(pendingFetches);
      await vi.waitFor(() => {
        expect(result.channels().find((ch) => ch.id === 'ch-0000')?.name).toBe(
          'Restored ch-0000 after interrupted retry'
        );
      });
      expect(missingSnapshots).toEqual([]);
    } finally {
      releaseOldRetry();
      releaseCh0000();
      dispose();
      queryClient.clear();
    }
  });

  it('clears pending handoff rows immediately when disabled and reloads cleanly when re-enabled', async () => {
    const initialIds = Array.from(
      { length: 1501 },
      (_, index) => `ch-${String(index).padStart(4, '0')}`
    );
    const engine = createChannelCacheEngine(
      initialIds.map((id) => makeWireChannel(id, { isParticipant: true }))
    );
    runtimeState.engine = engine;
    const host = createWorkerCacheHost({
      scope: 'worker-ui-test',
      requestTimeoutMs: 2_000,
      onInitializationError: vi.fn(),
      telemetry: { record: vi.fn(), flush: vi.fn() },
    });
    runtimeState.host = host;

    const pendingFetches: Promise<void>[] = [];
    let fetchCount = 0;
    let firstFetchStarted!: () => void;
    const firstFetchStartedPromise = new Promise<void>((resolve) => {
      firstFetchStarted = resolve;
    });
    let releaseFirstFetch!: () => void;
    const releaseFirstFetchPromise = new Promise<void>((resolve) => {
      releaseFirstFetch = resolve;
    });

    runtimeState.client = {
      executeQuery: (
        request: { variables?: unknown },
        opts?: Record<string, unknown>
      ) => {
        const subject = makeSubject<OperationResult>();
        const serialized = JSON.stringify(request?.variables ?? {});
        if (serialized.includes('ch-0000')) {
          fetchCount += 1;
          const attempt = fetchCount;
          if (attempt === 1) {
            firstFetchStarted();
            pendingFetches.push(
              (async () => {
                await releaseFirstFetchPromise;
                subject.complete();
              })()
            );
          } else {
            pendingFetches.push(
              (async () => {
                await Promise.resolve();
                const restored = makeWireChannel('ch-0000', {
                  isParticipant: true,
                  channelName: 'Reloaded ch-0000 after re-enable',
                });
                await host.writeQuery({
                  generation: TEST_AUTHORITY_GENERATION,
                  query:
                    'query MissingChannels { user { soup { items { id } } } }',
                  data: { channels: [restored] },
                });
                subject.next({
                  operation: { ...request, context: opts ?? {} } as never,
                  data: {
                    user: {
                      soup: {
                        items: [restored],
                        nextCursor: null,
                      },
                    },
                  },
                  stale: false,
                  hasNext: false,
                });
                subject.complete();
              })()
            );
          }
        }
        return subject.source;
      },
    } as unknown as Client;

    const queryClient = new QueryClient();
    let result!: ReturnType<typeof useCachedChannelsByIds>;
    let setIds!: (next: string[]) => void;
    let setEnabled!: (next: boolean) => void;

    const dispose = createRoot((dispose) => {
      const [ids, updateIds] = createSignal(initialIds);
      const [enabled, updateEnabled] = createSignal(true);
      setIds = updateIds;
      setEnabled = updateEnabled;
      createComponent(QueryClientProvider, {
        client: queryClient,
        get children() {
          result = useCachedChannelsByIds(ids, enabled);
          return null;
        },
      });
      return dispose;
    });

    try {
      await vi.waitFor(
        () => {
          expect(result.channels()).toHaveLength(1501);
        },
        { timeout: 10_000 }
      );

      engine.evictChannel('ch-0000');
      const surviving = [
        'ch-0000',
        'ch-0500',
        'ch-0502',
        'ch-1000',
        'ch-1001',
        'ch-1002',
      ];
      setIds(surviving);
      await firstFetchStartedPromise;
      expect(
        result
          .channels()
          .map((ch) => ch.id)
          .sort()
      ).toEqual(surviving);

      // Disabling mid-handoff immediately disposes batches and drops handoff rows.
      setEnabled(false);
      expect(result.channels()).toEqual([]);
      expect(result.isLoading()).toBe(false);
      expect(result.error()).toBeUndefined();

      // Re-enabling mounts fresh batches and resolves ch-0000 cleanly.
      setEnabled(true);
      releaseFirstFetch();
      await vi.waitFor(() => {
        expect(result.channels().find((ch) => ch.id === 'ch-0000')?.name).toBe(
          'Reloaded ch-0000 after re-enable'
        );
      });
      await Promise.all(pendingFetches);
      expect(
        result
          .channels()
          .map((ch) => ch.id)
          .sort()
      ).toEqual(surviving);
    } finally {
      releaseFirstFetch();
      dispose();
      queryClient.clear();
    }
  });

  it('keeps a compacted channel visible when compaction happens during a notification-driven refetch on the receiving batch', async () => {
    const initialIds = Array.from(
      { length: 1501 },
      (_, index) => `ch-${String(index).padStart(4, '0')}`
    );
    const engine = createChannelCacheEngine(
      initialIds.map((id) => makeWireChannel(id, { isParticipant: true }))
    );
    runtimeState.engine = engine;
    const host = createWorkerCacheHost({
      scope: 'worker-ui-test',
      requestTimeoutMs: 2_000,
      onInitializationError: vi.fn(),
      telemetry: { record: vi.fn(), flush: vi.fn() },
    });
    runtimeState.host = host;

    const pendingFetches: Promise<void>[] = [];
    let notifRefetchStarted!: () => void;
    const notifRefetchStartedPromise = new Promise<void>((resolve) => {
      notifRefetchStarted = resolve;
    });
    let releaseNotifRefetch!: () => void;
    const releaseNotifRefetchPromise = new Promise<void>((resolve) => {
      releaseNotifRefetch = resolve;
    });
    let ch0000Started!: () => void;
    const ch0000StartedPromise = new Promise<void>((resolve) => {
      ch0000Started = resolve;
    });
    let releaseCh0000!: () => void;
    const releaseCh0000Promise = new Promise<void>((resolve) => {
      releaseCh0000 = resolve;
    });

    runtimeState.client = {
      query: (_doc: unknown, variables?: unknown) => ({
        toPromise: async () => {
          const serialized = JSON.stringify(variables ?? {});
          if (serialized.includes('ch-0500')) {
            notifRefetchStarted();
            await releaseNotifRefetchPromise;
            // Old notification refetch writes updated ch-0500 (not ch-0000) into
            // the cache while ch-0000's missing-entity fetch is still in flight.
            const updatedCh0500 = makeWireChannel('ch-0500', {
              isParticipant: true,
              unreadNotifications: [
                {
                  id: 'notif-500',
                  state: 'UNREAD',
                  createdAt: '2026-11-25T13:00:00.000Z',
                },
              ],
            });
            await host.writeQuery({
              generation: TEST_AUTHORITY_GENERATION,
              query:
                'query NotificationRefetch { user { soup { items { id } } } }',
              data: { channels: [updatedCh0500] },
            });
            return {
              data: {
                user: { soup: { items: [updatedCh0500], nextCursor: null } },
              },
            };
          }
          return { data: { user: { soup: { items: [], nextCursor: null } } } };
        },
      }),
      executeQuery: (
        request: { variables?: unknown },
        opts?: Record<string, unknown>
      ) => {
        const subject = makeSubject<OperationResult>();
        const serialized = JSON.stringify(request?.variables ?? {});
        if (serialized.includes('ch-0000')) {
          ch0000Started();
          pendingFetches.push(
            (async () => {
              await releaseCh0000Promise;
              const restored = makeWireChannel('ch-0000', {
                isParticipant: true,
                channelName: 'Restored ch-0000 after notification refetch',
              });
              await host.writeQuery({
                generation: TEST_AUTHORITY_GENERATION,
                query:
                  'query MissingChannels { user { soup { items { id } } } }',
                data: { channels: [restored] },
              });
              subject.next({
                operation: { ...request, context: opts ?? {} } as never,
                data: {
                  user: {
                    soup: {
                      items: [restored],
                      nextCursor: null,
                    },
                  },
                },
                stale: false,
                hasNext: false,
              });
              subject.complete();
            })()
          );
        }
        return subject.source;
      },
    } as unknown as Client;

    const queryClient = new QueryClient();
    let result!: ReturnType<typeof useCachedChannelsByIds>;
    let setIds!: (next: string[]) => void;
    let watchCompaction = false;
    const missingSnapshots: string[][] = [];

    const dispose = createRoot((dispose) => {
      const [ids, updateIds] = createSignal(initialIds);
      setIds = updateIds;
      createComponent(QueryClientProvider, {
        client: queryClient,
        get children() {
          result = useCachedChannelsByIds(ids, () => true);
          createComputed(() => {
            const list = result.channels();
            if (watchCompaction && !list.some((ch) => ch.id === 'ch-0000')) {
              missingSnapshots.push(list.map((ch) => ch.id).sort());
            }
          });
          return null;
        },
      });
      return dispose;
    });

    try {
      await vi.waitFor(
        () => {
          expect(result.channels()).toHaveLength(1501);
        },
        { timeout: 10_000 }
      );

      // Deliver a notification patch for ch-0500 so ChannelNotificationRefresh
      // starts a background network-only refetch on Batch 1.
      const coordinator = channelNotificationRefresh(runtimeState.client);
      coordinator.onPatch(
        {
          __typename: 'GraphqlNewNotification',
          notification: {
            id: 'notif-500',
            entityId: 'ch-0500',
            entityType: 'CHANNEL',
            state: 'UNREAD',
            createdAt: '2026-11-25T13:00:00.000Z',
          },
        } as never,
        false
      );
      await notifRefetchStartedPromise;

      // Compact evicted ch-0000 into Batch 1 while the notification refetch is
      // still in flight.
      engine.evictChannel('ch-0000');
      watchCompaction = true;
      const surviving = [
        'ch-0000',
        'ch-0500',
        'ch-0502',
        'ch-1000',
        'ch-1001',
        'ch-1002',
      ];
      setIds(surviving);

      await ch0000StartedPromise;
      // Let the old notification refetch settle and trigger a predicate refresh
      // on Batch 1 while ch-0000's fetch is held open for 50 ms.
      releaseNotifRefetch();
      await vi.waitFor(() => {
        const ch500 = result.channels().find((ch) => ch.id === 'ch-0500');
        expect(ch500?.unreadNotifications?.length).toBe(1);
      });
      await new Promise((resolve) => setTimeout(resolve, 50));
      expect(
        result
          .channels()
          .map((ch) => ch.id)
          .sort()
      ).toEqual(surviving);
      expect(missingSnapshots).toEqual([]);

      releaseCh0000();
      await Promise.all(pendingFetches);
      await vi.waitFor(() => {
        expect(result.channels().find((ch) => ch.id === 'ch-0000')?.name).toBe(
          'Restored ch-0000 after notification refetch'
        );
      });
      expect(missingSnapshots).toEqual([]);
    } finally {
      releaseNotifRefetch();
      releaseCh0000();
      dispose();
      queryClient.clear();
    }
  });
});
