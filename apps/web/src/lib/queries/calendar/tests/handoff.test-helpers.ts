import type { CacheHost, CalendarRangeCacheResult } from '@graphql-cache/index';
import { parseCacheRevision } from '@graphql-cache/protocol';
import { vi } from 'vitest';
import { mapCalendarOccurrence } from '../graphql/map';
import { markCalendarCacheAnswered } from '../graphql/readiness';
import type { CalendarSyncController } from '../graphql/sync-controller';
import { graphqlOccurrence } from '../graphql/tests/fixtures';

// Weeks, answers and hosts the calendar handoff tests share. Each test file
// keeps its own module mocks, query client and render harness.

export const range = {
  start: '2026-10-05T00:00:00.000Z',
  end: '2026-10-12T00:00:00.000Z',
  startDate: '2026-10-05',
  endDate: '2026-10-12',
};
export const nextRange = {
  start: '2026-10-12T00:00:00.000Z',
  end: '2026-10-19T00:00:00.000Z',
  startDate: '2026-10-12',
  endDate: '2026-10-19',
};
export const initialData = {
  items: [mapCalendarOccurrence(graphqlOccurrence())],
  syncStatus: 'ready' as const,
};
export const updatedOccurrence = graphqlOccurrence({
  overrideTitle: 'Updated',
});
export const updatedData = {
  items: [mapCalendarOccurrence(updatedOccurrence)],
  syncStatus: 'ready' as const,
};
export function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((res) => {
    resolve = res;
  });
  return { promise, resolve };
}

export function makeHost() {
  const read = deferred<CalendarRangeCacheResult>();
  const calendarRange = vi.fn(() => read.promise);
  const host = {
    calendarRange,
    onCacheChanged: () => () => {},
    readRecordsByKeys: async () => ({
      revision: '1',
      records: [
        {
          recordKey: `GraphqlCalendarOccurrence:${updatedOccurrence.id}`,
          record: updatedOccurrence,
        },
      ],
    }),
  } as unknown as CacheHost;
  markCalendarCacheAnswered(host);
  return {
    host,
    calendarRange,
    finish: () =>
      read.resolve({
        kind: 'range',
        revision: parseCacheRevision('1'),
        occurrenceKeys: [`GraphqlCalendarOccurrence:${updatedOccurrence.id}`],
        gaps: [],
        freshness: 'fresh',
        uncertainEventKeys: [],
        optimistic: false,
        watermark: null,
      }),
  };
}

/** A sync controller for `host` that finds its cache caught up. */
export function caughtUpController(host: CacheHost): CalendarSyncController {
  return {
    syncs: (other: object) => other === host,
    caughtUp: () => true,
    catchUp: async () => 'current',
    willBeCaughtUp: () => true,
  } as unknown as CalendarSyncController;
}
