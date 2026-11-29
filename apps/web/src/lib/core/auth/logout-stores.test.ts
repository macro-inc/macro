/**
 * @vitest-environment jsdom
 */

import 'fake-indexeddb/auto';
import { afterEach, expect, it, vi } from 'vitest';

// The real query persistence, cache lifecycle and IndexedDB stores; only the
// UI, network and native edges are stubbed.
vi.mock('@queries/client', async () => {
  const { QueryClient } = await import('@tanstack/query-core');
  const { setupQueryPersistence } = await import('@queries/persistence');
  const { createQueryPersistenceScopes } = await import(
    '@queries/persistence-scopes'
  );
  const queryClient = new QueryClient();
  return {
    queryClient,
    queryPersistence: setupQueryPersistence({
      queryClient,
      scopes: createQueryPersistenceScopes('test'),
    }),
  };
});
vi.mock('@app/observability/reload', () => ({ reloadApp: vi.fn() }));
vi.mock('@app/lib/analytics/analytics-context', () => ({
  useAnalytics: () => ({ track: vi.fn(), reset: vi.fn() }),
}));
vi.mock('@ui', () => ({ confirmDialog: vi.fn(async () => true) }));
vi.mock('@queries/email/local-drafts', () => ({
  clearLocalDrafts: vi.fn(async () => {}),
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
  recordGraphqlMutationQueueCleared: vi.fn(async () => {}),
  setGraphqlSoupSessionActive: vi.fn(),
}));
vi.mock('@service-auth/client', () => ({
  authServiceClient: { logout: vi.fn() },
}));
vi.mock('./push-registration-lifecycle', () => ({
  unregisterPushRegistrationsForLogout: vi.fn(async () => {}),
}));

import { createNoopCacheHost } from '@graphql-cache/host/noop-host';
import { registerCacheHost } from '@graphql-cache/lifecycle';
import { getOrCreateCacheScope } from '@graphql-cache/scope';
import { beginCacheWriteSession } from '@graphql-cache/session-writes';
import { type Span, Telemetry } from '@macro-inc/observability';
import { createPersistenceKey } from '@queries/persistence';
import {
  createPerQueryIDBStore,
  type PersistedQueryEntry,
} from '@queries/persistence/per-query-idb';
import { clearLocalAuthSession } from './logout';

const USER = 'user-a@example.com';

const entry = (queryKey: unknown[]): PersistedQueryEntry => ({
  queryHash: JSON.stringify(queryKey),
  queryKey,
  data: { owner: USER },
  dataUpdatedAt: 1,
  persistedAt: 1,
  buster: 'test',
});

// Named once, before logout: a logout that rotates the cache scope must not
// make the old stores look empty by reading new ones.
const scope = getOrCreateCacheScope();
const store = (name: string) =>
  createPerQueryIDBStore({
    dbName: createPersistenceKey(`${name}-${scope}`, 1),
  });

// The page's storage-backed cache host, which a logout wipes in place.
registerCacheHost({ ...createNoopCacheHost(), disabled: false });

it("leaves none of a signed-out user's Soup backfill checkpoints or channel and email thread stores", async () => {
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

const SCOPED_STORES = [
  'channels',
  'email-threads',
  'soup-list-queries',
  'calendar',
  'user-info',
];

const databaseNames = async () =>
  (await indexedDB.databases()).flatMap((database) =>
    database.name ? [database.name] : []
  );

/** The scoped stores of `scope` that exist on the device. */
const storesOf = async (scope: string) =>
  (await databaseNames()).filter((name) =>
    SCOPED_STORES.some(
      (store) => name === createPersistenceKey(`${store}-${scope}`, 1)
    )
  );

/** Writes a record of the signed-out user under another cache scope. */
async function populate(scope: string) {
  for (const name of SCOPED_STORES) {
    const other = createPerQueryIDBStore({
      dbName: createPersistenceKey(`${name}-${scope}`, 1),
    });
    other.set(entry([name, USER]));
    await other.flush();
  }
}

const signIn = () => beginCacheWriteSession(async () => {}).ready;

afterEach(() => {
  vi.restoreAllMocks();
});

it('deletes the stores of a cache scope an earlier logout could not wipe', async () => {
  await signIn();
  // An earlier logout whose wipe failed rotated the scope and left these.
  const earlier = crypto.randomUUID();
  await populate(earlier);
  expect(await storesOf(earlier)).toHaveLength(SCOPED_STORES.length);

  await clearLocalAuthSession();

  expect(await storesOf(earlier)).toEqual([]);
  expect(localStorage.getItem('graphql-cache:scope')).toBe(scope);
});

it('finishes logout while another connection blocks deleting a retired store', async () => {
  await signIn();
  const earlier = crypto.randomUUID();
  await populate(earlier);
  const name = createPersistenceKey(`channels-${earlier}`, 1);
  // A connection that ignores versionchange holds the deletion open.
  const holder = await new Promise<IDBDatabase>((resolve, reject) => {
    const request = indexedDB.open(name, 1);
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });

  await expect(clearLocalAuthSession()).resolves.toBeUndefined();

  expect(await storesOf(earlier)).toEqual([name]);
  holder.close();
  await vi.waitFor(async () => expect(await storesOf(earlier)).toEqual([]));
});

it('records what logout cleared on its span, and no account identifiers', async () => {
  const attributes = new Map<string, unknown>();
  const span = vi.spyOn(Telemetry, 'span').mockImplementation(((
    _name: string,
    operation: (span: Span) => Promise<unknown>
  ) =>
    operation({
      setAttr: (key: string, value: unknown) => attributes.set(key, value),
    } as unknown as Span)) as typeof Telemetry.span);
  await signIn();
  await populate(crypto.randomUUID());

  await clearLocalAuthSession('session-expired');

  expect(span).toHaveBeenCalledWith(
    'auth.logout.clear_local',
    expect.any(Function)
  );
  expect(Object.fromEntries(attributes)).toEqual({
    'auth.logout.cause': 'session-expired',
    'auth.logout.stores_cleared': 2,
    'auth.logout.failed_steps': 0,
    'auth.logout.retired_stores_deleted': SCOPED_STORES.length,
    'auth.logout.retired_stores_blocked': 0,
    'auth.logout.retired_stores_failed': 0,
    'auth.logout.retired_stores_timed_out': false,
  });
});

it("deletes this session's stores when wiping them in place fails", async () => {
  await signIn();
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
