import type { CacheHost, CalendarRangeCacheResult } from '@graphql-cache/index';
import { parseCacheRevision } from '@graphql-cache/protocol';
import type { CalendarRangeInput } from '@service-storage/graphql/generated/graphql';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { err } from 'neverthrow';
import { type Accessor, createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { mapCalendarOccurrence } from '../graphql/map';
import { markCalendarCacheAnswered } from '../graphql/readiness';
import {
  type CalendarSyncController,
  setActiveCalendarSyncController,
} from '../graphql/sync-controller';
import { graphqlOccurrence } from '../graphql/tests/fixtures';
import { calendarKeys } from '../keys';
import { useDeleteCalendarEventMutation } from '../mutations';
import { useCalendarOccurrencesQuery } from '../occurrences';
import {
  caughtUpController,
  deferred,
  initialData,
  makeHost,
  nextRange,
  range,
  updatedData,
} from './handoff.test-helpers';

const mocks = vi.hoisted(() => ({
  directPage: vi.fn(),
  listCalendars: vi.fn(),
  graphqlQuery: vi.fn(),
  deleteCalendarEvent: vi.fn(),
}));

let cacheHost: Accessor<CacheHost | undefined>;
let client: QueryClient;
let dispose: (() => void) | undefined;

vi.mock('@core/context/user', () => ({
  useUserId: () => () => 'user-1',
}));
vi.mock('../graphql/flag', () => ({
  useGraphqlCalendarHost: () => () => cacheHost(),
  answeringGraphqlCalendarHost: () => undefined,
  markCalendarCacheUnsupported: vi.fn(),
}));
vi.mock('../graphql/network', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../graphql/network')>()),
  fetchUncached: async (
    _document: unknown,
    variables: { input: CalendarRangeInput },
    signal?: AbortSignal
  ) => ({
    user: {
      id: 'user-1',
      calendarOccurrences: await mocks.directPage(variables.input, signal),
    },
  }),
  // For the mounted sync hook: a server whose sync status reads ready.
  fetchCached: async () => ({
    user: {
      calendarOccurrences: {
        nodes: [],
        hasNextPage: false,
        endCursor: null,
        syncStatus: 'READY',
        watermark: [],
      },
    },
  }),
}));
vi.mock('@service-email/client', () => ({
  emailClient: {
    listCalendars: mocks.listCalendars,
    deleteCalendarEvent: mocks.deleteCalendarEvent,
  },
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: () => ({ query: mocks.graphqlQuery }),
  subscribeGraphqlSoupReconnected: () => () => {},
}));
// For the mounted sync hook: no backfill and no create settlements.
vi.mock('@core/cross-tab/tab-leader', () => ({
  createTabLeaderSignal: () => () => false,
}));
vi.mock('../graphql/mutations', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../graphql/mutations')>()),
  trackCalendarCreateSettlements: () => () => {},
}));
vi.mock('../../client', () => ({
  get queryClient() {
    return client;
  },
}));

function renderHook<T>(factory: () => T): T {
  let hook!: T;
  const Harness = () => {
    hook = factory();
    return null;
  };
  dispose = render(
    () => (
      <QueryClientProvider client={client}>
        <Harness />
      </QueryClientProvider>
    ),
    document.body
  );
  return hook;
}

beforeEach(() => {
  vi.clearAllMocks();
  client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  client.clear();
  setActiveCalendarSyncController(undefined);
});

describe('a seeded viewport', () => {
  it('keeps a mounted cache answer when its options recompute', async () => {
    vi.useFakeTimers();
    const ready = makeHost();
    const [poll, setPoll] = createSignal(true);
    cacheHost = () => ready.host;
    const keys = calendarKeys.occurrences('user-1', range);
    client.setQueryData(keys._ctx.graphql.queryKey, initialData);
    try {
      const query = renderHook(() =>
        useCalendarOccurrencesQuery(
          () => ({ userId: 'user-1', range }),
          () => ({ pollWhileSyncing: poll() })
        )
      );
      await vi.advanceTimersByTimeAsync(1);
      // Another reader writes the server's key; this viewport stays on its host.
      client.setQueryData(keys.queryKey, updatedData);
      setPoll(false);
      await vi.advanceTimersByTimeAsync(1);

      expect({
        data: query.data,
        reads: ready.calendarRange.mock.calls.length,
      }).toEqual({ data: initialData, reads: 0 });
    } finally {
      vi.useRealTimers();
    }
  });

  it('reads a mounted cache key at once when its options recompute and seed it with a newer fetched answer', async () => {
    vi.useFakeTimers();
    const ready = makeHost();
    const [poll, setPoll] = createSignal(true);
    cacheHost = () => ready.host;
    setActiveCalendarSyncController(caughtUpController(ready.host));
    const keys = calendarKeys.occurrences('user-1', range);
    client.setQueryData(keys._ctx.graphql.queryKey, initialData);
    try {
      const query = renderHook(() =>
        useCalendarOccurrencesQuery(
          () => ({ userId: 'user-1', range }),
          () => ({ pollWhileSyncing: poll() })
        )
      );
      await vi.advanceTimersByTimeAsync(1);
      // Another reader fetches the server's answer, newer than the cache's.
      await client.fetchQuery({
        queryKey: keys.queryKey,
        queryFn: async () => updatedData,
      });
      setPoll(false);
      await vi.advanceTimersByTimeAsync(1);
      const shown = query.data;
      ready.finish();
      await vi.advanceTimersByTimeAsync(1);

      expect({
        shown,
        reads: ready.calendarRange.mock.calls.length,
        read:
          (client.getQueryState(keys._ctx.graphql.queryKey)?.dataUpdatedAt ??
            0) > 0,
      }).toEqual({ shown: updatedData, reads: 1, read: true });
    } finally {
      vi.useRealTimers();
    }
  });

  it('keeps the answers both transports fetched while a failed write was out, and seeds the newer', async () => {
    vi.useFakeTimers();
    const ready = makeHost();
    cacheHost = () => ready.host;
    setActiveCalendarSyncController({
      ...caughtUpController(ready.host),
      answering: () => false,
      noticeChange: () => {},
    } as unknown as CalendarSyncController);
    const keys = calendarKeys.occurrences('user-1', range);
    const intermediate = {
      ...updatedData,
      items: [
        mapCalendarOccurrence(
          graphqlOccurrence({ overrideTitle: 'Intermediate' })
        ),
      ],
    };
    const refused = deferred<unknown>();
    const sent = deferred<void>();
    mocks.deleteCalendarEvent.mockImplementation(() => {
      sent.resolve();
      return refused.promise;
    });
    const write = renderHook(() => {
      // A mounted calendar counts fetched answers from here on.
      useCalendarOccurrencesQuery(
        () => ({ userId: 'user-1', range: nextRange }),
        () => ({ enabled: false })
      );
      return useDeleteCalendarEventMutation();
    });
    const closeWriter = dispose;
    dispose = undefined;
    try {
      await client.fetchQuery({
        queryKey: keys.queryKey,
        queryFn: async () => initialData,
      });
      const removal = write.mutateAsync({ eventId: 'another-event' });
      await sent.promise;
      // While the write is out, both transports fetch newer answers.
      await client.fetchQuery({
        queryKey: keys._ctx.graphql.queryKey,
        queryFn: async () => intermediate,
      });
      await client.fetchQuery({
        queryKey: keys.queryKey,
        queryFn: async () => updatedData,
      });
      refused.resolve(err([{ code: 'HTTP_ERROR', message: 'refused' }]));
      await expect(removal).rejects.toThrow();
      // The rollback keeps what the server key fetched while it was out.
      expect(client.getQueryData(keys.queryKey)).toEqual(updatedData);

      const query = renderHook(() =>
        useCalendarOccurrencesQuery(() => ({ userId: 'user-1', range }))
      );
      await vi.advanceTimersByTimeAsync(1);
      expect(query.data?.items[0]?.event.title).toBe('Updated');
    } finally {
      closeWriter?.();
      ready.finish();
      vi.useRealTimers();
    }
  });
});

describe('a failed write', () => {
  it("shows its rollback when the rollback's cache notice joins a read of the week that was out", async () => {
    vi.useFakeTimers();
    const visible = vi
      .spyOn(document, 'visibilityState', 'get')
      .mockReturnValue('visible');
    const ready = makeHost();
    const first = deferred<CalendarRangeCacheResult>();
    ready.calendarRange.mockReturnValueOnce(first.promise);
    let notify!: Parameters<CacheHost['onCacheChanged']>[0];
    const host = {
      ...ready.host,
      onCacheChanged: (listener: typeof notify) => {
        notify = listener;
        return () => {};
      },
    } as CacheHost;
    markCalendarCacheAnswered(host);
    cacheHost = () => host;
    let caughtUp = false;
    setActiveCalendarSyncController({
      ...caughtUpController(host),
      caughtUp: () => caughtUp,
    } as unknown as CalendarSyncController);
    const invalidate = vi.spyOn(client, 'invalidateQueries');
    try {
      const query = renderHook(() =>
        useCalendarOccurrencesQuery(() => ({ userId: 'user-1', range }))
      );
      await vi.advanceTimersByTimeAsync(1);
      expect(ready.calendarRange).toHaveBeenCalledOnce();

      // The write fails while the read is out: its rollback puts the event
      // back in the cache, which tells the viewport, and the notice joins the
      // read already out instead of starting another.
      ready.finish();
      caughtUp = true;
      notify(parseCacheRevision('2'));
      expect({
        invalidated: invalidate.mock.calls.length,
        reads: ready.calendarRange.mock.calls.length,
      }).toEqual({ invalidated: 1, reads: 1 });

      // The read that was out answers with the week as the write shaped it.
      first.resolve({
        kind: 'range',
        revision: parseCacheRevision('1'),
        occurrenceKeys: [],
        gaps: [],
        freshness: 'fresh',
        uncertainEventKeys: [],
        optimistic: true,
        watermark: null,
      });
      await vi.advanceTimersByTimeAsync(1);
      expect(query.data).toEqual(updatedData);
    } finally {
      visible.mockRestore();
      invalidate.mockRestore();
      vi.useRealTimers();
    }
  });

  it('reads the week again when its rollback lands while the read selects its events', async () => {
    vi.useFakeTimers();
    const visible = vi
      .spyOn(document, 'visibilityState', 'get')
      .mockReturnValue('visible');
    const kept = graphqlOccurrence({ id: 'event-1:kept' });
    const restored = graphqlOccurrence({ id: 'event-2:restored' });
    const recordKey = (record: typeof kept) =>
      `GraphqlCalendarOccurrence:${record.id}`;
    const answer = (records: (typeof kept)[]): CalendarRangeCacheResult => ({
      kind: 'range',
      revision: parseCacheRevision(String(records.length)),
      occurrenceKeys: records.map(recordKey),
      gaps: [],
      freshness: 'fresh',
      uncertainEventKeys: [],
      optimistic: false,
      watermark: null,
    });
    let rolledBack = false;
    const selecting = deferred<void>();
    let notify!: Parameters<CacheHost['onCacheChanged']>[0];
    const calendarRange = vi.fn(async () =>
      answer(rolledBack ? [kept, restored] : [kept])
    );
    const readRecordsByKeys = vi.fn(async ({ keys }: { keys: string[] }) => {
      await selecting.promise;
      return {
        revision: parseCacheRevision('2'),
        records: [kept, restored]
          .filter((record) => keys.includes(recordKey(record)))
          .map((record) => ({ recordKey: recordKey(record), record })),
      };
    });
    const host = {
      calendarRange,
      readRecordsByKeys,
      onCacheChanged: (listener: typeof notify) => {
        notify = listener;
        return () => {};
      },
    } as unknown as CacheHost;
    markCalendarCacheAnswered(host);
    cacheHost = () => host;
    setActiveCalendarSyncController(caughtUpController(host));
    try {
      const query = renderHook(() =>
        useCalendarOccurrencesQuery(() => ({ userId: 'user-1', range }))
      );
      await vi.advanceTimersByTimeAsync(1);
      expect(readRecordsByKeys).toHaveBeenCalledOnce();

      // The read has the week's keys and is selecting their events when a
      // failed delete rolls back and puts its event in the cache again. The
      // rollback's notice joins the read still out, and the week refreshes
      // once more after it, as refreshes are spaced.
      rolledBack = true;
      notify(parseCacheRevision('2'));
      selecting.resolve();
      await vi.advanceTimersByTimeAsync(250);
      expect({
        reads: calendarRange.mock.calls.length,
        items: query.data?.items.length,
      }).toEqual({ reads: 2, items: 2 });
    } finally {
      selecting.resolve();
      visible.mockRestore();
      vi.useRealTimers();
    }
  });

  it.each(['removed', 'created again'] as const)(
    'leaves a viewport %s while it was out as it is',
    async (change) => {
      vi.useFakeTimers();
      cacheHost = () => undefined;
      const { queryKey } = calendarKeys.occurrences('user-1', range);
      const refused = deferred<unknown>();
      const sent = deferred<void>();
      mocks.deleteCalendarEvent.mockImplementationOnce(() => {
        sent.resolve();
        return refused.promise;
      });
      const write = renderHook(() => useDeleteCalendarEventMutation());
      try {
        await client.fetchQuery({ queryKey, queryFn: async () => initialData });
        const removal = write.mutateAsync({ eventId: 'another-event' });
        await sent.promise;
        // The viewport goes while the write is out, and maybe opens again:
        // what it reads then has no part of the write in it.
        client.removeQueries({ queryKey, exact: true });
        if (change === 'created again') {
          await client.fetchQuery({
            queryKey,
            queryFn: async () => updatedData,
          });
        }
        refused.resolve(err([{ code: 'HTTP_ERROR', message: 'refused' }]));
        await expect(removal).rejects.toThrow();

        expect({
          open:
            client.getQueryCache().find({ queryKey, exact: true }) !==
            undefined,
          data: client.getQueryData(queryKey),
        }).toEqual(
          change === 'removed'
            ? { open: false, data: undefined }
            : { open: true, data: updatedData }
        );
      } finally {
        vi.useRealTimers();
      }
    }
  );
});
