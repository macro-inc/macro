/**
 * @vitest-environment jsdom
 */

import 'fake-indexeddb/auto';
import { hashKey, QueryClient, type QueryKey } from '@tanstack/query-core';
import { expect, it, vi } from 'vitest';
import { calendarKeys } from './calendar/keys';
import { setupQueryPersistence } from './persistence';
import { accountScopedStoreName } from './persistence/account-scoped-stores';
import { createPerQueryIDBStore } from './persistence/per-query-idb';
import { createQueryPersistenceScopes } from './persistence-scopes';

vi.mock('@core/mobile/isNativeMobilePlatform', () => ({
  isNativeMobilePlatform: () => true,
}));

const DAY_MS = 86_400_000;
const SCOPE = '6f1c2a4e-1b2d-4c3e-8f4a-5b6c7d8e9f01';
const BUSTER = 'test';

/** The week `offset` weeks from the one holding `now`, keyed as the pager reads it. */
const weekKey = (now: number, offset: number): QueryKey => {
  const start = new Date(now - 2 * DAY_MS + offset * 7 * DAY_MS);
  const end = new Date(start.getTime() + 7 * DAY_MS);
  return calendarKeys.occurrences('viewer', {
    start: start.toISOString(),
    end: end.toISOString(),
    startDate: start.toISOString().slice(0, 10),
    endDate: end.toISOString().slice(0, 10),
  })._ctx.graphql.queryKey;
};

/** A busy week: a repeating event's fields come with each of its occurrences. */
const busyWeek = (week: number) => ({
  items: Array.from({ length: 1_000 }, (_, index) => ({
    event: { id: `event-${index % 20}`, description: 'x'.repeat(500) },
    occurrence: { occurrenceKey: `${week}:${index}` },
  })),
  syncStatus: 'ready',
});

it('restores only the range holding now when a launch holds ten large saved ranges', async () => {
  localStorage.setItem('macro:login', 'true');
  const now = Date.now();
  // The pager's ten ranges, three weeks back to six ahead, saved by a launch.
  const keys = Array.from({ length: 10 }, (_, index) =>
    weekKey(now, index - 3)
  );
  const saved = createPerQueryIDBStore({
    dbName: accountScopedStoreName('calendar', SCOPE),
  });
  for (const [week, queryKey] of keys.entries()) {
    saved.set({
      queryHash: hashKey(queryKey),
      queryKey,
      data: busyWeek(week),
      dataUpdatedAt: now - 60_000,
      persistedAt: now - 60_000,
      buster: BUSTER,
    });
  }
  await saved.flush();

  const queryClient = new QueryClient();
  const persistence = setupQueryPersistence({
    queryClient,
    scopes: createQueryPersistenceScopes(BUSTER, SCOPE),
  });
  // Every range asks at once, as the pager's pages and preloads did.
  await Promise.all(keys.map((queryKey) => persistence.restoreQuery(queryKey)));

  const restored = keys.filter(
    (queryKey) => queryClient.getQueryData(queryKey) !== undefined
  );
  expect(restored).toEqual([keys[3]]);
  persistence.dispose();
});
