/**
 * @vitest-environment jsdom
 */

import 'fake-indexeddb/auto';
import { createNoopCacheHost } from '@graphql-cache/host/noop-host';
import type { CacheHost } from '@graphql-cache/host/types';
import type { PersistedQueryEntry } from '@queries/persistence/per-query-idb';
import { IDBFactory } from 'fake-indexeddb';
import { afterEach, expect, it, vi } from 'vitest';

const { client, drafts, platform, spans, soupSession } = vi.hoisted(() => ({
  client: {
    current: undefined as
      | {
          queryClient: unknown;
          queryPersistence: unknown;
          queryPersistenceScope: string;
        }
      | undefined,
  },
  platform: { tauri: false },
  spans: [] as {
    name: string;
    attributes: Map<string, unknown>;
    errors: unknown[];
  }[],
  soupSession: { fail: undefined as Error | undefined },
  drafts: { cleared: undefined as Promise<void> | undefined },
}));

// Records spans in place of the exporter: names, attributes and errors.
vi.mock('@macro-inc/observability', () => {
  const start = (name: string) => {
    const record = {
      name,
      attributes: new Map<string, unknown>(),
      errors: [] as unknown[],
    };
    spans.push(record);
    return {
      setAttr: (key: string, value: unknown) =>
        record.attributes.set(key, value),
      error: (error: unknown) => record.errors.push(error),
      span: (child: string, operation: (span: unknown) => Promise<unknown>) =>
        operation(start(child)),
    };
  };
  return {
    Telemetry: {
      span: (name: string, operation: (span: unknown) => Promise<unknown>) =>
        operation(start(name)),
    },
  };
});
vi.mock('@core/util/platform', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@core/util/platform')>()),
  isTauri: () => platform.tauri,
}));
// `signIn` sets up the real query persistence as `@queries/client` does, on
// fresh modules for each test; only the UI, network and native edges are
// stubbed. A mocked module outlives `vi.resetModules`, so this one reads it.
vi.mock('@queries/client', () => ({
  get queryClient() {
    return client.current?.queryClient;
  },
  get queryPersistence() {
    return client.current?.queryPersistence;
  },
  get queryPersistenceScope() {
    return client.current?.queryPersistenceScope;
  },
}));
vi.mock('@app/observability/reload', () => ({ reloadApp: vi.fn() }));
vi.mock('@app/lib/analytics/analytics-context', () => ({
  useAnalytics: () => ({ track: vi.fn(), reset: vi.fn() }),
}));
vi.mock('@ui', () => ({ confirmDialog: vi.fn(async () => true) }));
vi.mock('@queries/email/local-drafts', () => ({
  clearLocalDrafts: () => drafts.cleared ?? Promise.resolve(),
  flushLocalDrafts: vi.fn(async () => {}),
  listLocalDrafts: vi.fn(async () => []),
}));
vi.mock('@queries/email/send-queue', () => ({
  readEmailSendIntents: vi.fn(async () => []),
  settledSendAttempt: () => ({ status: 'SENT' }),
}));
vi.mock('@queries/email/outbox-session', () => ({
  setEmailOutboxSession: vi.fn(),
}));
vi.mock('@service-storage/graphql-soup', () => ({
  closeGraphqlSoupWebSockets: vi.fn(),
  recordGraphqlMutationQueueCleared: vi.fn(async () => {}),
  setGraphqlSoupSessionActive: () => {
    if (soupSession.fail) throw soupSession.fail;
  },
}));
vi.mock('@service-auth/client', async () => {
  const { ok } = await import('neverthrow');
  return { authServiceClient: { logout: vi.fn(async () => ok({})) } };
});
// No network: a real refresh would wait out its deadline.
vi.mock('./session-refresh', async () => {
  const { ok } = await import('neverthrow');
  return {
    ensureFreshSession: vi.fn(async () => ok(undefined)),
    suspendSessionRefresh: vi.fn(async () => {}),
    resumeSessionRefresh: vi.fn(),
    refreshSessionForSignOut: vi.fn(async () => ok(undefined)),
  };
});
vi.mock('./push-registration-lifecycle', () => ({
  unregisterPushRegistrationsForLogout: vi.fn(async () => {}),
}));

const USER = 'user-a@example.com';
const SCOPED_STORES = [
  'channels',
  'email-threads',
  'soup-list-queries',
  'calendar',
  'user-info',
];
/** The scoped stores a web page opens. */
const WEB_STORES = 2;
/** Longer than the persistence write debounce. */
const PAST_WRITE_DEBOUNCE_MS = 1_200;

const entry = (queryKey: unknown[]): PersistedQueryEntry => ({
  queryHash: JSON.stringify(queryKey),
  queryKey,
  data: { owner: USER },
  dataUpdatedAt: 1,
  persistedAt: 1,
  buster: 'test',
});

const databaseNames = async () =>
  (await indexedDB.databases()).flatMap((database) =>
    database.name ? [database.name] : []
  );

/** The page's storage-backed cache host, which a logout wipes in place. */
const storageHost = (): CacheHost => ({
  ...createNoopCacheHost(),
  disabled: false,
});

/** A page signed in as the user, with fresh modules on a fresh device. */
async function signIn(host: CacheHost = storageHost()) {
  const { registerCacheHost } = await import('@graphql-cache/lifecycle');
  registerCacheHost(host);
  const { beginCacheWriteSession } = await import(
    '@graphql-cache/session-writes'
  );
  await beginCacheWriteSession(async () => {}).ready;
  const { createPersistenceKey } = await import('@queries/persistence');
  const { createPerQueryIDBStore } = await import(
    '@queries/persistence/per-query-idb'
  );
  const { QueryClient } = await import('@tanstack/query-core');
  const { getOrCreateCacheScope } = await import('@graphql-cache/scope');
  const { setupQueryPersistence } = await import('@queries/persistence');
  const { createQueryPersistenceScopes } = await import(
    '@queries/persistence-scopes'
  );
  const queryClient = new QueryClient();
  const queryPersistenceScope = getOrCreateCacheScope();
  client.current = {
    queryClient,
    queryPersistenceScope,
    queryPersistence: setupQueryPersistence({
      queryClient,
      scopes: createQueryPersistenceScopes('test', queryPersistenceScope),
    }),
  };
  const { clearLocalAuthSession } = await import('./logout');
  const storeName = (name: string, scope: string) =>
    createPersistenceKey(`${name}-${scope}`, 1);
  const store = (name: string, scope = queryPersistenceScope) =>
    createPerQueryIDBStore({ dbName: storeName(name, scope) });
  return {
    clearLocalAuthSession,
    queryClient,
    // Read before logout: a rotation must not make the old stores look empty
    // by reading new ones.
    scope: queryPersistenceScope,
    store,
    /** The scoped stores of `scope` that exist on the device. */
    storesOf: async (scope: string) =>
      (await databaseNames()).filter((name) =>
        SCOPED_STORES.some((store) => name === storeName(store, scope))
      ),
    /** Writes a record of the user into each of `scope`'s stores. */
    populate: async (scope: string) => {
      for (const name of SCOPED_STORES) {
        const target = store(name, scope);
        target.set(entry([name, USER]));
        await target.flush();
      }
    },
  };
}

const span = (name: string) => {
  const found = spans.filter((span) => span.name === name);
  expect(found).toHaveLength(1);
  return found[0];
};

// Transform the logout graph while collecting, which has no time budget; the
// first test's imports would otherwise do it inside its 5 s. Tests still
// evaluate fresh modules.
await import('./logout');
vi.resetModules();

afterEach(() => {
  vi.restoreAllMocks();
  vi.resetModules();
  localStorage.clear();
  globalThis.indexedDB = new IDBFactory();
  platform.tauri = false;
  soupSession.fail = undefined;
  drafts.cleared = undefined;
  spans.length = 0;
  client.current = undefined;
});

// The first test pays for `signIn`'s imports on freshly reset modules, a few
// seconds locally and past the 5 s default on loaded CI runners.
const FIRST_IMPORT_TIMEOUT_MS = 20_000;

it("leaves none of a signed-out user's Soup backfill checkpoints or channel and email thread stores", {
  timeout: FIRST_IMPORT_TIMEOUT_MS,
}, async () => {
  const { clearLocalAuthSession, store } = await signIn();
  const backfill = [
    `graphql-soup-backfill:v19:${USER}:core`,
    `graphql-soup-backfill:c3:${USER}:email`,
  ];
  for (const key of backfill) localStorage.setItem(key, '{"cursor":"c"}');
  const channelKey = ['channel', 'directory', USER];
  const threadKey = ['email', 'thread', USER, 'thread-1'];
  const channels = store('channels');
  const threads = store('email-threads');
  channels.set(entry(channelKey));
  threads.set(entry(threadKey));
  await Promise.all([channels.flush(), threads.flush()]);
  expect(await channels.get(JSON.stringify(channelKey))).toBeDefined();
  expect(await threads.get(JSON.stringify(threadKey))).toBeDefined();

  await clearLocalAuthSession();

  for (const key of backfill) expect(localStorage.getItem(key)).toBeNull();
  expect(
    await store('channels').get(JSON.stringify(channelKey))
  ).toBeUndefined();
  expect(
    await store('email-threads').get(JSON.stringify(threadKey))
  ).toBeUndefined();
});

it("leaves none of the signed-out user's recent background images", async () => {
  const { clearLocalAuthSession } = await signIn();
  const state = await import('@core/media/recent-background-state');
  const images = await import('@core/media/recent-background-images');
  await state.rememberRecentBackgroundImage({
    id: 'image-1',
    path: 'data:image/jpeg;base64,AAAA',
  });
  expect(await images.loadRecentBackgroundImages()).toHaveLength(1);

  await clearLocalAuthSession();

  expect(await images.loadRecentBackgroundImages()).toEqual([]);
  expect(state.recent()).toEqual([]);
});

it('deletes the stores of a cache scope an earlier logout could not wipe', async () => {
  const { clearLocalAuthSession, populate, scope, storesOf } = await signIn();
  // An earlier logout whose wipe failed rotated the scope and left these.
  const earlier = crypto.randomUUID();
  await populate(earlier);
  expect(await storesOf(earlier)).toHaveLength(SCOPED_STORES.length);

  await clearLocalAuthSession();

  expect(await storesOf(earlier)).toEqual([]);
  expect(localStorage.getItem('graphql-cache:scope')).toBe(scope);
});

it('finishes logout while another connection blocks deleting a retired store', async () => {
  const { clearLocalAuthSession, populate, storesOf } = await signIn();
  const earlier = crypto.randomUUID();
  await populate(earlier);
  const name = (await storesOf(earlier)).find((name) =>
    name.startsWith('channels-')
  );
  if (!name) throw new Error('missing channel store');
  // A connection that ignores versionchange holds the deletion open.
  const holder = await new Promise<IDBDatabase>((resolve, reject) => {
    const request = indexedDB.open(name, 1);
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });

  await expect(clearLocalAuthSession()).resolves.toBeUndefined();

  expect(await storesOf(earlier)).toEqual([name]);
  expect(
    Object.fromEntries(span('auth.logout.delete_retired_stores').attributes)
  ).toMatchObject({
    'auth.logout.retired_stores_deleted': SCOPED_STORES.length - 1,
    'auth.logout.retired_stores_blocked': 1,
  });
  holder.close();
  await vi.waitFor(async () => expect(await storesOf(earlier)).toEqual([]));
});

it('records what logout cleared on its spans, and no account identifiers', async () => {
  const { clearLocalAuthSession, populate, scope } = await signIn();
  const earlier = crypto.randomUUID();
  await populate(earlier);

  await clearLocalAuthSession('session-expired');

  expect(
    Object.fromEntries(span('auth.logout.clear_local').attributes)
  ).toEqual({
    'auth.logout.cause': 'session-expired',
    'auth.logout.scopes_cleared': WEB_STORES,
    'auth.logout.failed_steps': 0,
    'auth.logout.recent_backgrounds_cleared': true,
  });
  expect(
    Object.fromEntries(span('auth.logout.delete_retired_stores').attributes)
  ).toEqual({
    'auth.logout.retired_stores_deleted': SCOPED_STORES.length,
    'auth.logout.retired_stores_blocked': 0,
    'auth.logout.retired_stores_failed': 0,
    'auth.logout.retired_stores_timed_out': false,
  });
  // Emptying the recent background list creates no database for it.
  expect(await databaseNames()).not.toContain('macro-recent-background-images');
  const recorded = JSON.stringify(
    spans.map((span) => [...span.attributes.values()])
  );
  for (const identifier of [USER, scope, earlier]) {
    expect(recorded).not.toContain(identifier);
  }
});

it('records a failed logout on its span and rejects with the failure', async () => {
  const { clearLocalAuthSession } = await signIn();
  const failure = new Error('session teardown failed');
  soupSession.fail = failure;

  await expect(clearLocalAuthSession()).rejects.toBe(failure);

  expect(span('auth.logout.clear_local').errors).toEqual([failure]);
});

it("deletes this session's stores when wiping them in place fails", async () => {
  const { clearLocalAuthSession, scope, store, storesOf } = await signIn();
  const channels = store('channels');
  channels.set(entry(['channel', 'directory', USER]));
  await channels.flush();
  vi.spyOn(IDBObjectStore.prototype, 'clear').mockImplementation(() => {
    throw new DOMException('The store is unavailable', 'UnknownError');
  });

  await clearLocalAuthSession();

  // The failed wipe moves the next session to a new scope; nothing of the
  // old one stays on the device.
  expect(localStorage.getItem('graphql-cache:scope')).not.toBe(scope);
  expect(await storesOf(scope)).toEqual([]);
});

it('leaves no desktop store of the old scope when the cache host wipe fails', async () => {
  platform.tauri = true;
  const { clearLocalAuthSession, scope, store, storesOf } = await signIn({
    ...storageHost(),
    clear: async () => {
      throw new Error('cache wipe failed');
    },
  });
  const userInfo = store('user-info');
  userInfo.set(entry(['auth', 'user-info']));
  await userInfo.flush();
  expect(await storesOf(scope)).toContainEqual(
    expect.stringMatching(/^user-info-/)
  );

  await clearLocalAuthSession();
  // The signed-out marker logout sets must not recreate a retired store.
  await new Promise((resolve) => setTimeout(resolve, PAST_WRITE_DEBOUNCE_MS));

  expect(localStorage.getItem('graphql-cache:scope')).not.toBe(scope);
  expect(await storesOf(scope)).toEqual([]);
});

it('leaves no store of the old scope when a query is written while logout waits on other wipes', async () => {
  const { clearLocalAuthSession, queryClient, scope, storesOf } = await signIn({
    ...storageHost(),
    clear: async () => {
      throw new Error('cache wipe failed');
    },
  });
  let settleDrafts!: () => void;
  drafts.cleared = new Promise<void>((resolve) => {
    settleDrafts = resolve;
  });

  const logout = clearLocalAuthSession();
  // After the in-place clear, a late response lands before drafts settle.
  await vi.waitFor(() =>
    expect(
      span('auth.logout.clear_local').attributes.has(
        'auth.logout.scopes_cleared'
      )
    ).toBe(true)
  );
  queryClient.setQueryData(['channel', 'directory', USER], [{ id: 'c-1' }]);
  settleDrafts();
  await logout;
  await new Promise((resolve) => setTimeout(resolve, PAST_WRITE_DEBOUNCE_MS));

  expect(localStorage.getItem('graphql-cache:scope')).not.toBe(scope);
  expect(await storesOf(scope)).toEqual([]);
});
