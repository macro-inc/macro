import type * as PlatformModule from '@core/util/platform';
import { ThrownResultError } from '@core/util/result';
import {
  keepPreviousData,
  onlineManager,
  partialMatchKey,
  QueryObserver,
  type QueryObserverResult,
} from '@tanstack/query-core';
import { QueryClient } from '@tanstack/solid-query';
import { describe, expect, it, vi } from 'vitest';
import { authKeys } from './auth/keys';
import { calendarKeys } from './calendar/keys';
import { channelKeys } from './channel/keys';
import { retiredByCrmDenial, retiredByCrmTeamChange } from './crm-cache-scope';
import { queryReadyGate } from './gate';
import { messageKeys } from './messages/keys';
import { type PersistScope, setupQueryPersistence } from './persistence';
import type {
  ClearablePerQueryPersistence,
  PersistedQueryEntry,
} from './persistence/per-query-idb';
import {
  createQueryPersistenceScopes,
  shouldPersistCalendarQuery,
  shouldPersistChannelQuery,
} from './persistence-scopes';
import { teamKeys } from './team/keys';

vi.mock('@core/util/platform', async (importOriginal) => ({
  ...(await importOriginal<typeof PlatformModule>()),
  isTauri: () => true,
}));
vi.mock('@core/mobile/isNativeMobilePlatform', () => ({
  isNativeMobilePlatform: () => true,
}));
vi.mock('@core/util/cookies', () => ({ hasLoginCookie: () => true }));

function createMockStore(): ClearablePerQueryPersistence & {
  entries: Map<string, PersistedQueryEntry>;
  get: ReturnType<typeof vi.fn>;
  set: ReturnType<typeof vi.fn>;
  remove: ReturnType<typeof vi.fn>;
  prune: ReturnType<typeof vi.fn>;
  flush: ReturnType<typeof vi.fn>;
} {
  const entries = new Map<string, PersistedQueryEntry>();
  return {
    entries,
    get: vi.fn(async (hash: string) => entries.get(hash)),
    set: vi.fn((entry: PersistedQueryEntry) => {
      entries.set(entry.queryHash, entry);
    }),
    remove: vi.fn((hash: string) => {
      entries.delete(hash);
    }),
    prune: vi.fn(async (keep: (entry: PersistedQueryEntry) => boolean) => {
      for (const [hash, entry] of entries) {
        if (!keep(entry)) entries.delete(hash);
      }
    }),
    flush: vi.fn(async () => {}),
    clear: vi.fn(async () => {
      entries.clear();
    }),
    dispose: vi.fn(),
  };
}

function createScope(
  prefix: readonly unknown[],
  store: ClearablePerQueryPersistence,
  overrides?: Partial<PersistScope>
): PersistScope {
  return {
    store,
    maxAge: { value: 7, unit: 'd' },
    buster: 'test',
    shouldPersist: (key) => partialMatchKey(key, prefix),
    ...overrides,
  };
}

describe('setupQueryPersistence', () => {
  it('allowlists persisted channel query families', () => {
    expect(shouldPersistChannelQuery(channelKeys.directory._def)).toBe(false);
    expect(shouldPersistChannelQuery(['channel', 'directory', ''])).toBe(false);
    // The REST list and activity reads are gone; what they saved is pruned.
    expect(shouldPersistChannelQuery(['channel', 'listChannels', 'v'])).toBe(
      false
    );
    expect(shouldPersistChannelQuery(['channel', 'activity', 'v'])).toBe(false);
    expect(shouldPersistChannelQuery(channelKeys.withID('a').queryKey)).toBe(
      false
    );
    expect(
      shouldPersistChannelQuery(channelKeys.directory('viewer').queryKey)
    ).toBe(true);
    expect(
      shouldPersistChannelQuery(
        messageKeys.messages({ type: 'channel', id: 'a' }, null).queryKey
      )
    ).toBe(false);
    expect(shouldPersistChannelQuery(['channel', 'future-family', 'a'])).toBe(
      false
    );
  });

  it('persists calendar reads only when their key names an account', () => {
    const range = {
      start: '2026-11-08T05:00:00.000Z',
      end: '2026-11-15T05:00:00.000Z',
      startDate: '2026-11-08',
      endDate: '2026-11-15',
    };
    const now = Date.parse('2026-11-10T12:00:00.000Z');
    const occurrences = calendarKeys.occurrences('viewer', range);

    expect(shouldPersistCalendarQuery(occurrences.queryKey, now)).toBe(true);
    expect(
      shouldPersistCalendarQuery(occurrences._ctx.graphql.queryKey, now)
    ).toBe(true);
    expect(
      shouldPersistCalendarQuery(
        calendarKeys.visibleCalendars('viewer').queryKey
      )
    ).toBe(true);
    expect(
      shouldPersistCalendarQuery(
        calendarKeys.occurrences('', range).queryKey,
        now
      )
    ).toBe(false);
    expect(
      shouldPersistCalendarQuery(
        calendarKeys.visibleCalendars(undefined).queryKey
      )
    ).toBe(false);
    expect(
      shouldPersistCalendarQuery(
        calendarKeys.teamOutOfOffice('viewer', range).queryKey
      )
    ).toBe(false);
  });

  it('writes only the changed query on update', () => {
    const queryClient = new QueryClient();
    const store = createMockStore();
    const scope = createScope(['channel'], store);

    setupQueryPersistence({ queryClient, scopes: [scope] });

    queryClient.setQueryData(['channel', 'a'], { value: 1 });
    queryClient.setQueryData(['channel', 'b'], { value: 2 });

    expect(store.set).toHaveBeenCalledTimes(2);
    const firstCall = store.set.mock.calls[0]![0] as PersistedQueryEntry;
    const secondCall = store.set.mock.calls[1]![0] as PersistedQueryEntry;
    expect(firstCall.queryKey).toEqual(['channel', 'a']);
    expect(firstCall.data).toEqual({ value: 1 });
    expect(secondCall.queryKey).toEqual(['channel', 'b']);
    expect(secondCall.data).toEqual({ value: 2 });
  });

  it('isolates writes to the matching scope store', () => {
    const queryClient = new QueryClient();
    const channelStore = createMockStore();
    const calendarStore = createMockStore();

    setupQueryPersistence({
      queryClient,
      scopes: [
        createScope(['channel'], channelStore),
        createScope(['calendar'], calendarStore),
      ],
    });

    queryClient.setQueryData(['channel', 'a'], { value: 'ch' });
    queryClient.setQueryData(['calendar', 't-1'], { value: 'cal' });

    expect(channelStore.set).toHaveBeenCalledTimes(1);
    expect(calendarStore.set).toHaveBeenCalledTimes(1);
    expect(
      (channelStore.set.mock.calls[0]![0] as PersistedQueryEntry).queryKey
    ).toEqual(['channel', 'a']);
    expect(
      (calendarStore.set.mock.calls[0]![0] as PersistedQueryEntry).queryKey
    ).toEqual(['calendar', 't-1']);
  });

  it('ignores queries that match no scope', () => {
    const queryClient = new QueryClient();
    const store = createMockStore();
    const scope = createScope(['channel'], store);

    setupQueryPersistence({ queryClient, scopes: [scope] });

    queryClient.setQueryData(['preview', 'x'], { value: 'ignored' });

    expect(store.set).not.toHaveBeenCalled();
  });

  it('does not restore or persist channel message queries', async () => {
    const queryClient = new QueryClient();
    const store = createMockStore();
    const scope = createScope(['channel'], store, {
      shouldPersist: shouldPersistChannelQuery,
    });
    const messageQueryKey = [
      'channel',
      'a',
      { loadAroundMessageId: null },
    ] as const;

    store.entries.set(JSON.stringify(messageQueryKey), {
      queryHash: JSON.stringify(messageQueryKey),
      queryKey: messageQueryKey,
      data: { value: 'from-idb' },
      dataUpdatedAt: Date.now() - 1000,
      persistedAt: Date.now() - 1000,
      buster: 'test',
    });

    setupQueryPersistence({ queryClient, scopes: [scope] });

    queryClient.prefetchQuery({
      queryKey: messageQueryKey,
      queryFn: () => new Promise(() => {}),
    });

    await Promise.resolve();
    await Promise.resolve();

    expect(store.get).not.toHaveBeenCalled();
    expect(queryClient.getQueryData(messageQueryKey)).toBeUndefined();

    queryClient.setQueryData(messageQueryKey, { value: 'skip' });
    expect(store.set).not.toHaveBeenCalled();

    queryClient.setQueryData(channelKeys.directory('viewer').queryKey, {
      value: 'persist',
    });
    expect(store.set).toHaveBeenCalledTimes(1);
    expect(
      (store.set.mock.calls[0]![0] as PersistedQueryEntry).queryKey
    ).toEqual(channelKeys.directory('viewer').queryKey);
  });

  it('restores query data from store on added event', async () => {
    const queryClient = new QueryClient();
    const store = createMockStore();

    store.entries.set('["channel","a"]', {
      queryHash: '["channel","a"]',
      queryKey: ['channel', 'a'],
      data: { value: 'from-idb' },
      dataUpdatedAt: Date.now() - 1000,
      persistedAt: Date.now() - 1000,
      buster: 'test',
    });

    const scope = createScope(['channel'], store);
    setupQueryPersistence({ queryClient, scopes: [scope] });

    // Trigger an 'added' event by fetching (prefetchQuery triggers added)
    queryClient.prefetchQuery({
      queryKey: ['channel', 'a'],
      queryFn: () => new Promise(() => {}), // never resolves
    });

    // Let the IDB read promise resolve
    await Promise.resolve();
    await Promise.resolve();

    expect(queryClient.getQueryData(['channel', 'a'])).toEqual({
      value: 'from-idb',
    });
  });

  it('does not overwrite fresh fetch data with stale IDB read (race guard)', async () => {
    const queryClient = new QueryClient();
    const store = createMockStore();

    let resolveGet!: (value: PersistedQueryEntry | undefined) => void;
    store.get = vi.fn(
      () =>
        new Promise<PersistedQueryEntry | undefined>((resolve) => {
          resolveGet = resolve;
        })
    );

    const scope = createScope(['channel'], store);
    setupQueryPersistence({ queryClient, scopes: [scope] });

    // Trigger added event
    queryClient.prefetchQuery({
      queryKey: ['channel', 'a'],
      queryFn: () => new Promise(() => {}),
    });

    await Promise.resolve();

    // Simulate fetch completing before IDB read resolves
    queryClient.setQueryData(['channel', 'a'], { value: 'fresh' });

    // Now resolve the IDB read with stale data
    resolveGet({
      queryHash: '["channel","a"]',
      queryKey: ['channel', 'a'],
      data: { value: 'stale-idb' },
      dataUpdatedAt: Date.now() - 60000,
      persistedAt: Date.now() - 60000,
      buster: 'test',
    });

    await Promise.resolve();
    await Promise.resolve();

    // Fresh data should not be overwritten
    expect(queryClient.getQueryData(['channel', 'a'])).toEqual({
      value: 'fresh',
    });
  });

  it('removes expired entries instead of restoring', async () => {
    const queryClient = new QueryClient();
    const store = createMockStore();
    const maxAgeMs = 1000;

    store.entries.set('["channel","old"]', {
      queryHash: '["channel","old"]',
      queryKey: ['channel', 'old'],
      data: { value: 'expired' },
      dataUpdatedAt: Date.now() - maxAgeMs - 1,
      persistedAt: Date.now() - maxAgeMs - 1,
      buster: 'test',
    });

    const scope = createScope(['channel'], store, {
      maxAge: { value: maxAgeMs, unit: 'ms' },
    });
    setupQueryPersistence({ queryClient, scopes: [scope] });

    queryClient.prefetchQuery({
      queryKey: ['channel', 'old'],
      queryFn: () => new Promise(() => {}),
    });

    await Promise.resolve();
    await Promise.resolve();

    expect(queryClient.getQueryData(['channel', 'old'])).toBeUndefined();
    expect(store.remove).toHaveBeenCalledWith('["channel","old"]');
  });

  it('restores entries regardless of age when the scope has no max age', async () => {
    const queryClient = new QueryClient();
    const store = createMockStore();
    const tenYearsAgo = Date.now() - 10 * 365 * 24 * 60 * 60 * 1000;

    store.entries.set('["identity","user"]', {
      queryHash: '["identity","user"]',
      queryKey: ['identity', 'user'],
      data: { authenticated: true },
      dataUpdatedAt: tenYearsAgo,
      persistedAt: tenYearsAgo,
      buster: 'test',
    });

    const scope = createScope(['identity'], store, { maxAge: undefined });
    setupQueryPersistence({ queryClient, scopes: [scope] });

    queryClient.prefetchQuery({
      queryKey: ['identity', 'user'],
      queryFn: () => new Promise(() => {}),
    });

    await Promise.resolve();
    await Promise.resolve();

    expect(queryClient.getQueryData(['identity', 'user'])).toEqual({
      authenticated: true,
    });
    expect(store.remove).not.toHaveBeenCalled();
  });

  it.each([
    { id: '', authenticated: false },
    { id: 'viewer', authenticated: false },
    { id: '', authenticated: true },
    { authenticated: true },
    { id: 42, authenticated: true },
    null,
  ])(
    'does not hydrate a non-identity native user-info record: %j',
    async (data) => {
      const queryClient = new QueryClient();
      const store = createMockStore();
      const queryKey = authKeys.userInfo.queryKey;
      const queryHash = JSON.stringify(queryKey);
      const scope = createQueryPersistenceScopes('test').find((scope) =>
        scope.shouldPersist(queryKey)
      )!;
      store.entries.set(queryHash, {
        queryHash,
        queryKey,
        data,
        dataUpdatedAt: Date.now(),
        persistedAt: Date.now(),
        buster: 'test',
      });
      const persistence = setupQueryPersistence({
        queryClient,
        scopes: [{ ...scope, store }],
      });
      await persistence.restoreQuery(queryKey);
      expect(queryClient.getQueryData(queryKey)).toBeUndefined();
      expect(store.remove).toHaveBeenCalledWith(queryHash);
      expect(store.set).not.toHaveBeenCalled();
      persistence.dispose();
      queryClient.clear();
    }
  );

  it('persists logout over the previous identity but treats that marker as a cache miss on restart', async () => {
    const store = createMockStore();
    const queryKey = authKeys.userInfo.queryKey;
    const queryHash = JSON.stringify(queryKey);
    const scope = {
      ...createQueryPersistenceScopes('test').find((scope) =>
        scope.shouldPersist(queryKey)
      )!,
      store,
    };
    const firstClient = new QueryClient();
    const first = setupQueryPersistence({
      queryClient: firstClient,
      scopes: [scope],
    });
    firstClient.setQueryData(queryKey, {
      id: 'old-viewer',
      authenticated: true,
    });
    firstClient.setQueryData(queryKey, { id: '', authenticated: false });
    expect(store.entries.get(queryHash)?.data).toEqual({
      id: '',
      authenticated: false,
    });
    first.dispose();
    firstClient.clear();
    const queryClient = new QueryClient();
    const restarted = setupQueryPersistence({ queryClient, scopes: [scope] });
    await restarted.restoreQuery(queryKey);
    expect(queryClient.getQueryData(queryKey)).toBeUndefined();
    expect(store.entries.has(queryHash)).toBe(false);
    restarted.dispose();
    queryClient.clear();
  });

  it('does not remove a new identity when an old logout marker finishes restoring', async () => {
    const queryClient = new QueryClient();
    const store = createMockStore();
    const read = Promise.withResolvers<PersistedQueryEntry | undefined>();
    store.get.mockReturnValue(read.promise);
    const queryKey = authKeys.userInfo.queryKey;
    const queryHash = JSON.stringify(queryKey);
    const scope = createQueryPersistenceScopes('test').find((scope) =>
      scope.shouldPersist(queryKey)
    )!;
    const persistence = setupQueryPersistence({
      queryClient,
      scopes: [{ ...scope, store }],
    });
    const restored = persistence.restoreQuery(queryKey);
    const identity = { id: 'new-viewer', authenticated: true };
    queryClient.setQueryData(queryKey, identity);
    read.resolve({
      queryHash,
      queryKey,
      data: { id: '', authenticated: false },
      dataUpdatedAt: Date.now(),
      persistedAt: Date.now(),
      buster: 'test',
    });
    await restored;
    expect(queryClient.getQueryData(queryKey)).toEqual(identity);
    expect(store.entries.get(queryHash)?.data).toEqual(identity);
    expect(store.remove).not.toHaveBeenCalled();
    persistence.dispose();
    queryClient.clear();
  });

  it('does not persist shared name values or unscoped own-name keys', () => {
    const scopes = createQueryPersistenceScopes('test');
    const keys = [
      authKeys.userName(
        'macro|viewer@example.com',
        1,
        2,
        'macro|person@example.com'
      ).queryKey,
      authKeys.userNameSelf('', -1).queryKey,
      ['auth', 'userName', 'macro|person@example.com'],
      ['auth', 'userNameSelf'],
    ];
    for (const key of keys)
      expect(scopes.some((scope) => scope.shouldPersist(key))).toBe(false);
  });

  // An offline relaunch would otherwise show Account settings' name fields
  // empty, as if the user had no name.
  it('persists the viewer-scoped own name on native', () => {
    const scopes = createQueryPersistenceScopes('test');
    const key = authKeys.userNameSelf('macro|viewer@example.com', 0).queryKey;
    expect(scopes.some((scope) => scope.shouldPersist(key))).toBe(true);
  });

  it('configures only native user-info persistence without an expiry', () => {
    const scopes = createQueryPersistenceScopes('test');
    const userInfoScope = scopes.find((scope) =>
      scope.shouldPersist(authKeys.userInfo.queryKey)
    );

    expect(userInfoScope).toBeDefined();
    expect(userInfoScope?.maxAge).toBeUndefined();
    expect(
      scopes
        .filter((scope) => scope !== userInfoScope)
        .every((scope) => scope.maxAge !== undefined)
    ).toBe(true);
  });

  it('removes buster-mismatched entries instead of restoring', async () => {
    const queryClient = new QueryClient();
    const store = createMockStore();

    store.entries.set('["channel","v"]', {
      queryHash: '["channel","v"]',
      queryKey: ['channel', 'v'],
      data: { value: 'old-version' },
      dataUpdatedAt: Date.now() - 1000,
      persistedAt: Date.now() - 1000,
      buster: 'old-buster',
    });

    const scope = createScope(['channel'], store, { buster: 'new-buster' });
    setupQueryPersistence({ queryClient, scopes: [scope] });

    queryClient.prefetchQuery({
      queryKey: ['channel', 'v'],
      queryFn: () => new Promise(() => {}),
    });

    await Promise.resolve();
    await Promise.resolve();

    expect(queryClient.getQueryData(['channel', 'v'])).toBeUndefined();
    expect(store.remove).toHaveBeenCalledWith('["channel","v"]');
  });

  it('keeps an entry that outlives its query, restores it stale, and sweeps old ones', async () => {
    const queryClient = new QueryClient();
    const store = createMockStore();
    const entry = (hash: string, ageMs: number): PersistedQueryEntry => ({
      queryHash: hash,
      queryKey: JSON.parse(hash),
      data: { value: hash },
      dataUpdatedAt: Date.now() - ageMs,
      persistedAt: Date.now() - ageMs,
      buster: 'test',
    });
    const week = 7 * 24 * 60 * 60 * 1000;
    store.entries.set('["range","recent"]', entry('["range","recent"]', 1000));
    store.entries.set('["range","old"]', entry('["range","old"]', week + 1));

    const scope = createScope(['range'], store, { outlivesQuery: true });
    setupQueryPersistence({ queryClient, scopes: [scope] });
    await Promise.resolve();

    expect([...store.entries.keys()]).toEqual(['["range","recent"]']);

    queryClient.prefetchQuery({
      queryKey: ['range', 'recent'],
      queryFn: () => new Promise(() => {}),
    });
    await Promise.resolve();
    await Promise.resolve();

    const restored = queryClient.getQueryState(['range', 'recent']);
    expect(restored?.data).toEqual({ value: '["range","recent"]' });
    expect(restored?.dataUpdatedAt).toBe(0);
    // The stale stamp is not written over the entry's real age.
    expect(store.set).not.toHaveBeenCalled();

    queryClient.removeQueries({ queryKey: ['range', 'recent'] });

    expect(store.remove).not.toHaveBeenCalled();
    expect(store.entries.has('["range","recent"]')).toBe(true);
  });

  it('stops persistence on unsubscribe', () => {
    const queryClient = new QueryClient();
    const store = createMockStore();
    const scope = createScope(['channel'], store);

    const persistence = setupQueryPersistence({
      queryClient,
      scopes: [scope],
    });

    queryClient.setQueryData(['channel', 'a'], { value: 1 });
    expect(store.set).toHaveBeenCalledTimes(1);

    persistence.dispose();

    queryClient.setQueryData(['channel', 'b'], { value: 2 });
    expect(store.set).toHaveBeenCalledTimes(1);
  });

  it('shares an awaitable restore without starting or waiting for a network fetch', async () => {
    const queryClient = new QueryClient();
    const store = createMockStore();
    const read = Promise.withResolvers<PersistedQueryEntry | undefined>();
    store.get.mockReturnValue(read.promise);
    const persistence = setupQueryPersistence({
      queryClient,
      scopes: [createScope(['identity'], store)],
    });
    const queryKey = ['identity', 'user'];
    const first = persistence.restoreQuery(queryKey);
    const second = persistence.restoreQuery(queryKey);
    expect(first).toBe(second);
    expect(queryClient.getQueryState(queryKey)?.fetchStatus).toBe('idle');
    queryClient.prefetchQuery({
      queryKey,
      queryFn: () => new Promise(() => {}),
    });
    read.resolve({
      queryHash: JSON.stringify(queryKey),
      queryKey,
      data: { id: 'viewer' },
      dataUpdatedAt: Date.now(),
      persistedAt: Date.now(),
      buster: 'test',
    });
    await first;
    expect(store.get).toHaveBeenCalledOnce();
    expect(queryClient.getQueryData(queryKey)).toEqual({ id: 'viewer' });
    expect(queryClient.getQueryState(queryKey)?.fetchStatus).toBe('fetching');
    persistence.dispose();
    queryClient.clear();
  });

  it.each([
    'removed',
    'recreated',
    'disposed',
    'logged-out',
    'denied',
  ] as const)(
    'fences a pending restore when the query is %s',
    async (change) => {
      const queryClient = new QueryClient();
      const store = createMockStore();
      const read = Promise.withResolvers<PersistedQueryEntry | undefined>();
      store.get
        .mockReturnValueOnce(read.promise)
        .mockImplementation(() => new Promise(() => {}));
      let allowed = true;
      const persistence = setupQueryPersistence({
        queryClient,
        scopes: [
          createScope(['identity'], store, { shouldRestore: () => allowed }),
        ],
      });
      const queryKey = ['identity', 'user'];
      const pending = persistence.restoreQuery(queryKey);
      if (change === 'removed' || change === 'recreated')
        queryClient.removeQueries({ queryKey });
      if (change === 'recreated')
        queryClient.getQueryCache().build(queryClient, { queryKey });
      if (change === 'disposed') persistence.dispose();
      if (change === 'logged-out')
        queryClient.setQueryData(queryKey, { authenticated: false });
      if (change === 'denied') allowed = false;
      read.resolve({
        queryHash: JSON.stringify(queryKey),
        queryKey,
        data: { id: 'old-viewer' },
        dataUpdatedAt: Date.now(),
        persistedAt: Date.now(),
        buster: 'test',
      });
      await pending;
      expect(queryClient.getQueryData(queryKey)).toEqual(
        change === 'logged-out' ? { authenticated: false } : undefined
      );
      expect(store.set).not.toHaveBeenCalledWith(
        expect.objectContaining({ data: { id: 'old-viewer' } })
      );
      persistence.dispose();
      queryClient.clear();
    }
  );

  it('does not remove a newer persisted value when an old read has the wrong buster', async () => {
    const queryClient = new QueryClient();
    const store = createMockStore();
    const read = Promise.withResolvers<PersistedQueryEntry | undefined>();
    store.get.mockReturnValue(read.promise);
    const persistence = setupQueryPersistence({
      queryClient,
      scopes: [createScope(['identity'], store)],
    });
    const queryKey = ['identity', 'user'];
    const pending = persistence.restoreQuery(queryKey);
    queryClient.setQueryData(queryKey, { id: 'new-viewer' });
    read.resolve({
      queryHash: JSON.stringify(queryKey),
      queryKey,
      data: { id: 'old-viewer' },
      dataUpdatedAt: 1,
      persistedAt: 1,
      buster: 'old-buster',
    });
    await pending;
    expect(queryClient.getQueryData(queryKey)).toEqual({ id: 'new-viewer' });
    expect(store.remove).not.toHaveBeenCalled();
    persistence.dispose();
    queryClient.clear();
  });

  it('removes entry from store on query removal', () => {
    const queryClient = new QueryClient();
    const store = createMockStore();
    const scope = createScope(['channel'], store);

    setupQueryPersistence({ queryClient, scopes: [scope] });

    queryClient.setQueryData(['channel', 'a'], { value: 1 });
    expect(store.set).toHaveBeenCalledTimes(1);

    queryClient.removeQueries({ queryKey: ['channel', 'a'] });
    expect(store.remove).toHaveBeenCalledWith('["channel","a"]');
  });
});

describe('account persistence reset', () => {
  it('clears entries that were never hydrated and fences a pending old-account read', async () => {
    const store = createMockStore();
    const queryClient = new QueryClient();
    const persistence = setupQueryPersistence({
      queryClient,
      scopes: [createScope(['private'], store)],
    });
    const entry: PersistedQueryEntry = {
      queryHash: '["private","alice"]',
      queryKey: ['private', 'alice'],
      data: { owner: 'alice' },
      dataUpdatedAt: Date.now(),
      persistedAt: Date.now(),
      buster: 'test',
    };
    store.entries.set(entry.queryHash, entry);
    store.entries.set('["private","unhydrated"]', {
      ...entry,
      queryHash: '["private","unhydrated"]',
      queryKey: ['private', 'unhydrated'],
    });
    let finishRead!: (entry: PersistedQueryEntry) => void;
    store.get.mockImplementationOnce(
      () =>
        new Promise<PersistedQueryEntry>((resolve) => {
          finishRead = resolve;
        })
    );
    const restore = persistence.restoreQuery(entry.queryKey);
    await persistence.clear();
    queryClient.setQueryData(entry.queryKey, { owner: 'bob' });
    finishRead(entry);
    await restore;
    expect(queryClient.getQueryData(entry.queryKey)).toEqual({ owner: 'bob' });
    expect(store.entries.has('["private","unhydrated"]')).toBe(false);
    persistence.dispose();
    queryClient.clear();
  });

  it('keeps mounted observers receiving query updates across a reset', async () => {
    const queryClient = new QueryClient();
    const persistence = setupQueryPersistence({
      queryClient,
      scopes: [createScope(['private'], createMockStore())],
    });
    const queryKey = ['session', 'user'];
    queryClient.setQueryData(queryKey, { owner: 'alice' });
    queryClient.setQueryData(['session', 'unobserved'], { owner: 'alice' });
    const observer = new QueryObserver(queryClient, {
      queryKey,
      queryFn: () => new Promise<never>(() => {}),
      enabled: false,
    });
    const results: unknown[] = [];
    const unsubscribe = observer.subscribe((result) => {
      results.push(result.data);
    });

    await persistence.clear();
    expect(observer.getCurrentResult().data).toBeUndefined();
    expect(
      queryClient.getQueryCache().find({ queryKey: ['session', 'unobserved'] })
    ).toBeUndefined();

    queryClient.setQueryData(queryKey, { owner: 'bob' });
    expect(observer.getCurrentResult().data).toEqual({ owner: 'bob' });
    expect(results.at(-1)).toEqual({ owner: 'bob' });
    unsubscribe();
    persistence.dispose();
    queryClient.clear();
  });

  it('removes account seeds without refetching or stranding mounted observers', async () => {
    const queryClient = new QueryClient();
    const persistence = setupQueryPersistence({
      queryClient,
      scopes: [createScope(['private'], createMockStore())],
    });
    const queryKey = ['private', 'seeded'];
    const queryFn = vi.fn(async () => ({ owner: 'bob' }));
    const observer = new QueryObserver(queryClient, {
      queryKey,
      queryFn,
      initialData: { owner: 'alice' },
      placeholderData: { owner: 'alice' },
      staleTime: Infinity,
    });
    const unsubscribe = observer.subscribe(() => {});
    expect(observer.getCurrentResult().data).toEqual({ owner: 'alice' });

    await persistence.clear();
    expect(observer.getCurrentResult().data).toBeUndefined();
    expect(queryFn).not.toHaveBeenCalled();
    observer.setOptions(observer.options);
    expect(observer.getCurrentResult().data).toBeUndefined();
    observer.setOptions({
      ...observer.options,
      placeholderData: keepPreviousData,
    });
    expect(observer.getCurrentResult().data).toBeUndefined();

    // A later ordinary reset must not restore the old constructor's seed.
    observer.setOptions({ ...observer.options, enabled: false });
    await queryClient.resetQueries({ queryKey });
    expect(observer.getCurrentResult().data).toBeUndefined();

    queryClient.setQueryData(queryKey, { owner: 'bob' });
    expect(observer.getCurrentResult().data).toEqual({ owner: 'bob' });
    unsubscribe();
    persistence.dispose();
    queryClient.clear();
  });

  it('keeps periodic refetches working after clearing an observed query', async () => {
    vi.useFakeTimers();
    const queryClient = new QueryClient();
    const persistence = setupQueryPersistence({
      queryClient,
      scopes: [createScope(['private'], createMockStore())],
    });
    const queryFn = vi.fn(async () => ({ owner: 'bob' }));
    const observer = new QueryObserver(queryClient, {
      queryKey: ['private', 'polling'],
      queryFn,
      initialData: { owner: 'alice' },
      staleTime: Infinity,
      refetchInterval: 1_000,
      refetchIntervalInBackground: true,
    });
    const unsubscribe = observer.subscribe(() => {});
    try {
      await persistence.clear();
      expect(queryFn).not.toHaveBeenCalled();
      await vi.advanceTimersByTimeAsync(1_000);
      expect(queryFn).toHaveBeenCalledOnce();
      expect(observer.getCurrentResult().data).toEqual({ owner: 'bob' });
    } finally {
      unsubscribe();
      persistence.dispose();
      queryClient.clear();
      vi.useRealTimers();
    }
  });

  it('attempts every durable wipe even when one store fails', async () => {
    const failing = createMockStore();
    failing.clear = vi.fn(async () => {
      throw new Error('disk failure');
    });
    const other = createMockStore();
    const queryClient = new QueryClient();
    const persistence = setupQueryPersistence({
      queryClient,
      scopes: [createScope(['a'], failing), createScope(['b'], other)],
    });
    await expect(persistence.clear()).rejects.toThrow('disk failure');
    expect(other.entries.size).toBe(0);
    persistence.dispose();
    queryClient.clear();
  });
});

describe('permission snapshot retirement', () => {
  it('fences pending matching restores and removes unseen disk entries while preserving other data', async () => {
    const queryClient = new QueryClient();
    const store = createMockStore();
    const entry = (key: readonly string[]): PersistedQueryEntry => ({
      queryKey: key,
      queryHash: JSON.stringify(key),
      data: { value: 'retained' },
      dataUpdatedAt: Date.now(),
      persistedAt: Date.now(),
      buster: 'test',
    });
    const email = entry(['email', 'threadMessages', 'open']);
    const unseen = entry(['email', 'threadMessages', 'closed']);
    const channel = entry(['channel', 'a']);
    for (const row of [email, unseen, channel])
      store.entries.set(row.queryHash, row);
    let deliver!: (value: PersistedQueryEntry) => void;
    store.get.mockImplementation((hash: string) =>
      hash === email.queryHash
        ? new Promise<PersistedQueryEntry>((resolve) => {
            deliver = resolve;
          })
        : Promise.resolve(store.entries.get(hash))
    );
    const persistence = setupQueryPersistence({
      queryClient,
      scopes: [createScope([], store)],
    });
    const restore = persistence.restoreQuery(email.queryKey);
    const other = persistence.restoreQuery(channel.queryKey);
    await persistence.retire((key) => key[0] === 'email');
    deliver(email);
    await Promise.all([restore, other]);
    expect(queryClient.getQueryData(email.queryKey)).toBeUndefined();
    expect(queryClient.getQueryData(channel.queryKey)).toEqual({
      value: 'retained',
    });
    expect(store.entries.has(email.queryHash)).toBe(false);
    expect(store.entries.has(unseen.queryHash)).toBe(false);
    expect(store.entries.has(channel.queryHash)).toBe(true);
    persistence.dispose();
    queryClient.clear();
  });
});

it('keeps owner privacy controls through denial but clears them on account retirement', async () => {
  const store = createMockStore();
  const queryClient = new QueryClient();
  const persistence = setupQueryPersistence({
    queryClient,
    scopes: [createScope([], store)],
  });
  const controls = [
    ['crm', 'emailPolicy', 'owner'],
    ['crm', 'emailPolicyPreview', 'owner'],
    ['crm', 'emailPolicyHistory', 'owner', undefined],
    ['crm', 'emailPolicyRevision', 'owner', 1],
    ['crm', 'emailPrivacy', 'team', 'owner'],
    ['crm', 'emailConsent', 'team', 'owner', 1],
    ['crm', 'excludedEmailThreads', 'team', 'owner', 1, undefined, undefined],
  ];
  const company = ['crm', 'company', 'company'];
  for (const key of [...controls, company])
    queryClient.setQueryData(key, { value: 'saved' });
  const updates: string[] = [];
  const observer = new QueryObserver(queryClient, {
    queryKey: controls[0],
    enabled: false,
  });
  const unsubscribe = observer.subscribe((result) =>
    updates.push(result.status)
  );
  await persistence.retire(retiredByCrmDenial);
  expect(queryClient.getQueryData(company)).toBeUndefined();
  for (const key of controls)
    expect(queryClient.getQueryData(key)).toEqual({ value: 'saved' });
  expect(updates).not.toContain('pending');
  await persistence.retire(() => true);
  for (const key of controls)
    expect(queryClient.getQueryData(key)).toBeUndefined();
  unsubscribe();
  persistence.dispose();
  queryClient.clear();
});

it('keeps the signed-in identity through denial but clears it on account retirement', async () => {
  const store = createMockStore();
  const queryClient = new QueryClient();
  const persistence = setupQueryPersistence({
    queryClient,
    scopes: [createScope([], store)],
  });
  const viewer = { id: 'viewer', authenticated: true };
  const readIdentity = vi.fn(async () => viewer);
  const record = ['crm', 'company', 'now-private'];
  queryClient.setQueryData(authKeys.userInfo.queryKey, viewer);
  queryClient.setQueryData(record, { name: 'Now private' });
  const identity = new QueryObserver(queryClient, {
    queryKey: authKeys.userInfo.queryKey,
    queryFn: readIdentity,
    staleTime: Number.POSITIVE_INFINITY,
  });
  const unsubscribe = identity.subscribe(() => {});
  const identityHash = queryClient
    .getQueryCache()
    .find({ queryKey: authKeys.userInfo.queryKey, exact: true })?.queryHash;

  await persistence.retire(retiredByCrmDenial);
  expect(queryReadyGate(identity.getCurrentResult())).toBe(true);
  const reread = queryClient.refetchQueries({ type: 'active' });
  expect(queryReadyGate(identity.getCurrentResult())).toBe(true);
  await reread;
  expect(readIdentity).toHaveBeenCalledOnce();
  expect(identity.getCurrentResult().data).toEqual(viewer);
  expect(queryClient.getQueryData(record)).toBeUndefined();
  expect(store.entries.has(identityHash ?? '')).toBe(true);

  await persistence.retire(() => true);
  expect(queryReadyGate(identity.getCurrentResult())).toBe(false);
  expect(store.entries.has(identityHash ?? '')).toBe(false);
  unsubscribe();
  persistence.dispose();
  queryClient.clear();
});

it('restores an allowed cache without scanning every persisted payload until a denial', async () => {
  const store = createMockStore();
  const queryClient = new QueryClient();
  const key = ['email', 'threadMessages', 'thread'];
  const queryHash = JSON.stringify(key);
  store.entries.set(queryHash, {
    queryKey: key,
    queryHash,
    data: { body: 'offline mail' },
    dataUpdatedAt: Date.now(),
    persistedAt: Date.now(),
    buster: 'test',
  });
  let denied = false;
  const persistence = setupQueryPersistence({
    queryClient,
    scopes: [createScope([], store)],
    exclude: (queryKey) => denied && queryKey[0] === 'email',
  });
  expect(store.prune).not.toHaveBeenCalled();
  await persistence.restoreQuery(key);
  expect(queryClient.getQueryData(key)).toEqual({ body: 'offline mail' });
  denied = true;
  await persistence.retire((queryKey) => queryKey[0] === 'email');
  expect(store.prune).toHaveBeenCalledOnce();
  expect(store.entries.has(queryHash)).toBe(false);
  expect(queryClient.getQueryData(key)).toBeUndefined();
  persistence.dispose();
  queryClient.clear();
});

it('never restores or persists excluded content, even when another instance flushes it after pruning', async () => {
  const store = createMockStore();
  const olderClient = new QueryClient();
  const currentClient = new QueryClient();
  const older = setupQueryPersistence({
    queryClient: olderClient,
    scopes: [createScope([], store)],
  });
  const current = setupQueryPersistence({
    queryClient: currentClient,
    scopes: [createScope([], store)],
    exclude: (key) => key[0] === 'email',
  });
  await current.retire((key) => key[0] === 'email');
  const protectedKey = ['email', 'threadMessages', 'thread'];
  olderClient.setQueryData(protectedKey, { body: 'old response' });
  await older.flush();
  await current.restoreQuery(protectedKey);
  expect(currentClient.getQueryData(protectedKey)).toBeUndefined();
  store.set.mockClear();
  currentClient.setQueryData(protectedKey, { body: 'fresh response' });
  expect(store.set).not.toHaveBeenCalled();
  currentClient.setQueryData(['document', 'ordinary'], {
    body: 'offline document',
  });
  expect(store.set).toHaveBeenCalledTimes(1);
  older.dispose();
  current.dispose();
  olderClient.clear();
  currentClient.clear();
});

it('drops excluded entries from disk without clearing memory or the entries it keeps', async () => {
  const store = createMockStore();
  const queryClient = new QueryClient();
  let denied = false;
  const persistence = setupQueryPersistence({
    queryClient,
    scopes: [createScope([], store)],
    exclude: (key) => denied && key[0] !== 'identity',
  });
  const channels = ['channel', 'list'];
  const identity = ['identity'];
  queryClient.setQueryData(channels, { rows: ['fetched'] });
  queryClient.setQueryData(identity, { id: 'viewer' });
  expect(store.entries.size).toBe(2);
  denied = true;
  await persistence.pruneExcluded();
  expect(store.entries.has(JSON.stringify(channels))).toBe(false);
  expect(store.entries.has(JSON.stringify(identity))).toBe(true);
  // Memory holds what this page fetched; only the disk is swept.
  expect(queryClient.getQueryData(channels)).toEqual({ rows: ['fetched'] });
  persistence.dispose();
  queryClient.clear();
});

it('does not scan the disk for a sweep when no policy excludes anything', async () => {
  const store = createMockStore();
  const queryClient = new QueryClient();
  const persistence = setupQueryPersistence({
    queryClient,
    scopes: [createScope([], store)],
  });
  await persistence.pruneExcluded();
  expect(store.prune).not.toHaveBeenCalled();
  persistence.dispose();
  queryClient.clear();
});

it('quarantines disk snapshots after a failed retirement until a later prune succeeds', async () => {
  const store = createMockStore();
  const queryClient = new QueryClient();
  const persistence = setupQueryPersistence({
    queryClient,
    scopes: [createScope([], store)],
  });
  const key = ['email', 'threadMessages', 'thread'];
  store.flush.mockRejectedValueOnce(new Error('disk failure'));
  await expect(persistence.retire((key) => key[0] === 'email')).rejects.toThrow(
    'disk failure'
  );
  queryClient.setQueryData(key, { body: 'fresh allowed response' });
  expect(queryClient.getQueryData(key)).toEqual({
    body: 'fresh allowed response',
  });
  expect(store.set).not.toHaveBeenCalled();
  await persistence.restoreQuery(key);
  expect(store.get).not.toHaveBeenCalled();
  await persistence.flush();
  queryClient.setQueryData(key, { body: 'after prune' });
  expect(store.entries.get(JSON.stringify(key))?.data).toEqual({
    body: 'after prune',
  });
  persistence.dispose();
  queryClient.clear();
});

describe('disposed query persistence', () => {
  it('disposes every store and makes a later clear a no-op', async () => {
    const queryClient = new QueryClient();
    const stores = [createMockStore(), createMockStore()];
    const persistence = setupQueryPersistence({
      queryClient,
      scopes: stores.map((store, index) =>
        createScope([`scope-${index}`], store)
      ),
    });

    persistence.dispose();
    persistence.dispose();

    // Overlapping logouts: the second must not reopen closed stores.
    await expect(persistence.clear()).resolves.toBe(0);
    for (const store of stores) {
      expect(store.dispose).toHaveBeenCalledTimes(1);
      expect(store.clear).not.toHaveBeenCalled();
    }
  });
});

/** What a record view shows: kept data, a skeleton while pending, or unavailable. */
function shows(result: QueryObserverResult<unknown>) {
  if (result.isPending) return 'loading';
  return result.isError || result.data == null ? 'unavailable' : 'record';
}

function watch(observer: QueryObserver<unknown>) {
  const seen = [shows(observer.getCurrentResult())];
  const stop = observer.subscribe((result) => {
    const next = shows(result);
    if (seen.at(-1) !== next) seen.push(next);
  });
  return { seen, stop };
}

const refused = () =>
  new ThrownResultError([{ code: 'NOT_FOUND', message: 'Not found' }]);

function visibilityFixture() {
  const store = createMockStore();
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  const persistence = setupQueryPersistence({
    queryClient,
    scopes: [createScope(['crm'], store)],
  });
  const record = (
    key: readonly unknown[],
    read: (context: { signal: AbortSignal }) => Promise<unknown>
  ) =>
    new QueryObserver<unknown>(queryClient, {
      queryKey: key,
      queryFn: read,
      staleTime: Number.POSITIVE_INFINITY,
    });
  return { store, queryClient, persistence, record };
}

it('keeps shown views through a visibility retirement and shows a refused record unavailable once', async () => {
  const { store, queryClient, persistence, record } = visibilityFixture();
  const visibleKey = ['crm', 'company', 'still-visible'];
  const hiddenKey = ['crm', 'company', 'now-private'];
  const unshownKey = ['crm', 'company', 'closed-earlier'];
  queryClient.setQueryData(visibleKey, { name: 'Echo' });
  queryClient.setQueryData(hiddenKey, { name: 'Foxtrot' });
  queryClient.setQueryData(unshownKey, { name: 'Golf' });
  queryClient.setQueryData(teamKeys.currentTeam.queryKey, {
    team: { id: 'team-a' },
  });
  const readVisible = vi.fn(async () => ({ name: 'Echo' }));
  const visible = record(visibleKey, readVisible);
  const hidden = record(hiddenKey, async () => {
    throw refused();
  });
  const team = record(teamKeys.currentTeam.queryKey, async () => ({
    team: { id: 'team-a' },
  }));
  const visibleView = watch(visible);
  const teamView = watch(team);
  const stopHidden = hidden.subscribe(() => {});
  await hidden.refetch();
  const hiddenView = watch(hidden);
  const hiddenHash = queryClient
    .getQueryCache()
    .find({ queryKey: hiddenKey, exact: true })?.queryHash;
  expect(store.entries.has(hiddenHash ?? '')).toBe(true);

  const { shown, retired, pruned } =
    persistence.retireUnshown(retiredByCrmDenial);
  await pruned;
  const counts = await persistence.readAgain(shown, 1_000);

  expect({
    visible: visibleView.seen,
    team: teamView.seen,
    hidden: hiddenView.seen,
  }).toEqual({
    visible: ['record'],
    team: ['record'],
    hidden: ['unavailable'],
  });
  expect(readVisible).toHaveBeenCalledOnce();
  expect(hidden.getCurrentResult().data).toBeUndefined();
  expect(store.entries.has(hiddenHash ?? '')).toBe(false);
  expect(queryClient.getQueryData(unshownKey)).toBeUndefined();
  expect(retired).toBe(1);
  expect(counts).toEqual({ kept: 1, refused: 1, retired: 0 });

  await persistence.retire(() => true);
  expect(visible.getCurrentResult().isPending).toBe(true);
  expect(team.getCurrentResult().isPending).toBe(true);
  visibleView.stop();
  teamView.stop();
  hiddenView.stop();
  stopHidden();
  persistence.dispose();
  queryClient.clear();
});

it('retires a shown view whose read cannot answer, as before', async () => {
  const { queryClient, persistence, record } = visibilityFixture();
  const key = ['crm', 'company', 'offline'];
  queryClient.setQueryData(key, { name: 'Hotel' });
  const view = record(key, async () => ({ name: 'Hotel' }));
  const stop = view.subscribe(() => {});
  onlineManager.setOnline(false);
  try {
    const { shown, pruned } = persistence.retireUnshown(retiredByCrmDenial);
    await pruned;
    const counts = await persistence.readAgain(shown, 1_000);
    expect(counts).toEqual({ kept: 0, refused: 0, retired: 1 });
    expect(view.getCurrentResult().data).toBeUndefined();
  } finally {
    onlineManager.setOnline(true);
    stop();
    persistence.dispose();
    queryClient.clear();
  }
});

it('retires a refused view whose read again is still running, so cancelling it cannot bring the record back', async () => {
  const { queryClient, persistence, record } = visibilityFixture();
  const key = ['crm', 'company', 'now-private'];
  queryClient.setQueryData(key, { name: 'Foxtrot' });
  let reads = 0;
  const view = record(key, async ({ signal }) => {
    reads += 1;
    if (reads === 1) throw refused();
    return new Promise((_, reject) =>
      signal.addEventListener('abort', () => reject(signal.reason))
    );
  });
  const stop = view.subscribe(() => {});
  await view.refetch();
  expect(view.getCurrentResult().data).toEqual({ name: 'Foxtrot' });

  const { shown, pruned } = persistence.retireUnshown(retiredByCrmDenial);
  await pruned;
  const counts = await persistence.readAgain(shown, 20);
  await queryClient.cancelQueries({ queryKey: key });

  expect(counts).toEqual({ kept: 0, refused: 0, retired: 1 });
  expect(queryClient.getQueryData(key)).toBeUndefined();
  stop();
  persistence.dispose();
  queryClient.clear();
});

it('keeps a shown view off disk until its read again answers', async () => {
  const { store, queryClient, persistence, record } = visibilityFixture();
  const key = ['crm', 'company', 'still-visible'];
  queryClient.setQueryData(key, { name: 'Echo' });
  const answer = Promise.withResolvers<unknown>();
  const view = record(key, () => answer.promise);
  const stop = view.subscribe(() => {});
  const hash = queryClient.getQueryCache().find({ queryKey: key })?.queryHash;
  expect(store.entries.get(hash ?? '')?.data).toEqual({ name: 'Echo' });

  const { shown, pruned } = persistence.retireUnshown(retiredByCrmDenial);
  await pruned;
  const reading = persistence.readAgain(shown, 1_000);
  await vi.waitFor(() =>
    expect(view.getCurrentResult().fetchStatus).toBe('fetching')
  );
  expect(store.entries.has(hash ?? '')).toBe(false);
  answer.resolve({ name: 'Echo, renamed' });

  expect(await reading).toEqual({ kept: 1, refused: 0, retired: 0 });
  expect(store.entries.get(hash ?? '')?.data).toEqual({
    name: 'Echo, renamed',
  });
  stop();
  persistence.dispose();
  queryClient.clear();
});

it('reads shown views again and refetches what it retires when disk pruning fails', async () => {
  const { store, queryClient, persistence, record } = visibilityFixture();
  store.prune.mockRejectedValue(new Error('IndexedDB unavailable'));
  const hiddenKey = ['crm', 'company', 'now-private'];
  const slowKey = ['crm', 'company', 'slow'];
  queryClient.setQueryData(hiddenKey, { name: 'Foxtrot' });
  queryClient.setQueryData(slowKey, { name: 'India' });
  const hidden = record(hiddenKey, async () => {
    throw refused();
  });
  let slowReads = 0;
  const slow = record(slowKey, async ({ signal }) => {
    slowReads += 1;
    if (slowReads > 1) return { name: 'India, renamed' };
    return new Promise((_, reject) =>
      signal.addEventListener('abort', () => reject(signal.reason))
    );
  });
  const stopHidden = hidden.subscribe(() => {});
  const stopSlow = slow.subscribe(() => {});

  const { shown, pruned } = persistence.retireUnshown(retiredByCrmDenial);
  await expect(pruned).rejects.toThrow('IndexedDB unavailable');
  await expect(persistence.readAgain(shown, 20)).rejects.toThrow(
    'IndexedDB unavailable'
  );

  expect(hidden.getCurrentResult().data).toBeUndefined();
  await vi.waitFor(() =>
    expect(slow.getCurrentResult().data).toEqual({ name: 'India, renamed' })
  );
  stopHidden();
  stopSlow();
  persistence.dispose();
  queryClient.clear();
});

it('keeps the team through a same-team retirement but not a change of team', async () => {
  const queryClient = new QueryClient();
  const persistence = setupQueryPersistence({
    queryClient,
    scopes: [createScope([], createMockStore())],
  });
  const current = { team: { id: 'team-a' } };
  const readTeam = vi.fn(async () => current);
  queryClient.setQueryData(teamKeys.currentTeam.queryKey, current);
  const team = new QueryObserver(queryClient, {
    queryKey: teamKeys.currentTeam.queryKey,
    queryFn: readTeam,
    staleTime: Number.POSITIVE_INFINITY,
  });
  const stop = team.subscribe(() => {});

  await persistence.retire(retiredByCrmDenial);
  expect(queryReadyGate(team.getCurrentResult())).toBe(true);
  await persistence.retire(retiredByCrmTeamChange);
  expect(queryReadyGate(team.getCurrentResult())).toBe(false);
  await queryClient.refetchQueries({ type: 'active' });
  expect(queryReadyGate(team.getCurrentResult())).toBe(true);
  await persistence.retire(() => true);
  expect(queryReadyGate(team.getCurrentResult())).toBe(false);
  stop();
  persistence.dispose();
  queryClient.clear();
});
