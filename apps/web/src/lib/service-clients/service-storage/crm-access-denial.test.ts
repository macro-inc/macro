import type {
  CacheAuthority,
  CacheAuthorityHost,
} from '@graphql-cache/authority';
import { cacheSession } from '@graphql-cache/cache-session';
import { createNoopCacheHost } from '@graphql-cache/host/noop-host';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import type { PersistedQueryEntry } from '@queries/persistence/per-query-idb';
import { QueryObserver } from '@tanstack/query-core';
import { expect, it, vi } from 'vitest';
import type { CrmMemberAccessResponse } from './generated/schemas/crmMemberAccessResponse';

const fixture = vi.hoisted(() => ({
  entries: new Map<string, PersistedQueryEntry>(),
  prunes: 0,
  clears: 0,
}));
vi.mock('@queries/persistence-scopes', () => ({
  createQueryPersistenceScopes: () => [
    {
      buster: 'test',
      shouldPersist: (key: readonly unknown[]) => key[0] === 'email',
      store: {
        get: async (hash: string) => fixture.entries.get(hash),
        set: (entry: PersistedQueryEntry) =>
          fixture.entries.set(entry.queryHash, entry),
        remove: (hash: string) => fixture.entries.delete(hash),
        flush: async () => {},
        clear: async () => {
          fixture.clears += 1;
        },
        dispose: () => {},
        prune: async () => {
          fixture.prunes += 1;
        },
      },
    },
  ],
}));

import { queryClient, queryPersistence } from '@queries/client';
import {
  installCacheSessionHost,
  setCacheSessionAccount,
} from './cache-session-host';
import { createCrmAccessAuthority } from './crm-access-authority';

const team = '00000000-0000-4000-8000-000000000001';

/** Every call to the cache store, counted from the moment it is read. */
function spyOnStore(host: object) {
  const spies = Object.entries(host)
    .filter(([, value]) => typeof value === 'function')
    .map(([key]) => {
      const spy = vi.spyOn(host as Record<string, () => unknown>, key);
      spy.mockClear();
      return [key, spy] as const;
    });
  return () => spies.flatMap(([key, spy]) => spy.mock.calls.map(() => key));
}

it('changes no generation and cancels, purges or reads nothing again when CRM access is denied', async () => {
  const authority: CacheAuthority = {
    identity: 'profile',
    account: 'viewer',
    generation: crypto.randomUUID(),
    ready: false,
  };
  const owner: CacheAuthorityHost = {
    current: vi.fn(async () => authority),
    snapshot: () => authority,
    onChanged: () => () => {},
  };
  const host = { ...createNoopCacheHost(), disabled: false, authority: owner };
  installCacheSessionHost(host);
  setCacheSessionAccount('viewer');
  await cacheSession.initialize();
  const generation = cacheSessionGeneration.capture();
  expect(generation).toBe(authority.generation);

  const record = ['crm', 'company', 'acme'];
  const mail = ['email', 'threadMessages', 'messages', 'thread'];
  const pending = ['crm', 'contact', 'in-flight'];
  const readRecord = vi.fn(async () => ({ name: 'Acme' }));
  const readMail = vi.fn(async () => ({ body: 'first' }));
  const late = Promise.withResolvers<{ name: string }>();
  const observers = [
    new QueryObserver(queryClient, {
      queryKey: record,
      queryFn: readRecord,
      staleTime: Number.POSITIVE_INFINITY,
    }),
    new QueryObserver(queryClient, {
      queryKey: mail,
      queryFn: readMail,
      staleTime: Number.POSITIVE_INFINITY,
    }),
  ];
  const stops = observers.map((observer) => observer.subscribe(() => {}));
  await vi.waitFor(() =>
    expect(
      observers.every(
        (observer) => observer.getCurrentResult().status === 'success'
      )
    ).toBe(true)
  );
  const inFlight = new QueryObserver(queryClient, {
    queryKey: pending,
    queryFn: () => late.promise,
  });
  stops.push(inFlight.subscribe(() => {}));

  const fetchAccess = vi
    .fn<(signal: AbortSignal) => Promise<CrmMemberAccessResponse>>()
    .mockResolvedValue({ allowed: true, team_id: team });
  const access = createCrmAccessAuthority({
    queryClient: () => queryClient,
    fetchAccess,
  });
  access.setSession('viewer');
  await vi.waitFor(() => expect(access.state()).toBe('allowed'));
  const changed = vi.fn();
  const stopChanged = cacheSessionGeneration.onChanged(changed);
  const storeCalls = spyOnStore(host);
  const ownerCalls = spyOnStore(owner);
  const clientCalls = [
    'cancelQueries',
    'refetchQueries',
    'invalidateQueries',
    'resetQueries',
    'removeQueries',
  ].map((method) => vi.spyOn(queryClient, method as 'cancelQueries'));

  fetchAccess.mockResolvedValue({ allowed: false, team_id: team });
  await access.refresh();
  late.resolve({ name: 'Read before the denial' });

  expect(access.state()).toBe('denied');
  expect(access.provenAllowed()).toBe(false);
  expect(cacheSessionGeneration.capture()).toBe(generation);
  expect(cacheSessionGeneration.isCurrent(generation)).toBe(true);
  expect(changed).not.toHaveBeenCalled();
  expect(storeCalls()).toEqual([]);
  expect(ownerCalls()).toEqual([]);
  for (const spy of clientCalls) expect(spy).not.toHaveBeenCalled();
  // A read in flight lands; what is cached stays until the server is asked
  // again, as for a document.
  await vi.waitFor(() =>
    expect(inFlight.getCurrentResult().data).toEqual({
      name: 'Read before the denial',
    })
  );
  expect(queryClient.getQueryData(record)).toEqual({ name: 'Acme' });
  expect(readRecord).toHaveBeenCalledOnce();
  expect(readMail).toHaveBeenCalledOnce();
  expect(fixture.prunes).toBe(0);
  expect(fixture.clears).toBe(0);
  queryClient.setQueryData(mail, { body: 'second' });
  expect(fixture.entries.get(JSON.stringify(mail))?.data).toEqual({
    body: 'second',
  });

  stopChanged();
  for (const stop of stops) stop();
  access.setSession(undefined);
  queryPersistence.dispose();
  queryClient.clear();
});
