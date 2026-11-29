import type { CacheHost, CalendarRangeCacheResult } from '@graphql-cache/index';
import { parseCacheRevision } from '@graphql-cache/protocol';
import type { ListCalendarsResponse } from '@service-calendar/generated/schemas/listCalendarsResponse';
import type { CalendarOccurrenceResponse } from '@service-storage/generated/schemas/calendarOccurrenceResponse';
import type { CalendarFieldsFragment } from '@service-storage/graphql/generated/graphql';
import {
  onlineManager,
  QueryClient,
  QueryClientProvider,
} from '@tanstack/solid-query';
import { err, type Ok, ok } from 'neverthrow';
import { type Accessor, batch, createSignal, For } from 'solid-js';
import { render } from 'solid-js/web';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useVisibleCalendarsQuery } from '../calendars';
import { mapCalendarOccurrence, mapVisibleCalendar } from '../graphql/map';
import { markCalendarCacheAnswered } from '../graphql/readiness';
import {
  CalendarSyncController,
  setActiveCalendarSyncController,
} from '../graphql/sync-controller';
import { graphqlOccurrence } from '../graphql/tests/fixtures';
import { useCalendarCache } from '../graphql/use-calendar-cache';
import { calendarKeys } from '../keys';
import { useDeleteCalendarEventMutation } from '../mutations';
import {
  type CalendarOccurrencesQueryInput,
  useCalendarOccurrencesQuery,
} from '../occurrences';

const mocks = vi.hoisted(() => ({
  listOccurrences: vi.fn(),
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
vi.mock('@service-storage/client', () => ({
  storageServiceClient: { listCalendarOccurrences: mocks.listOccurrences },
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
// For the mounted sync hook: no backfill, no create settlements, and a
// server whose sync status reads ready.
vi.mock('@core/cross-tab/tab-leader', () => ({
  createTabLeaderSignal: () => () => false,
}));
vi.mock('../graphql/mutations', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../graphql/mutations')>()),
  trackCalendarCreateSettlements: () => () => {},
}));
vi.mock('../graphql/network', () => ({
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
vi.mock('../../client', () => ({
  get queryClient() {
    return client;
  },
}));

const range = {
  start: '2026-10-05T00:00:00.000Z',
  end: '2026-10-12T00:00:00.000Z',
  startDate: '2026-10-05',
  endDate: '2026-10-12',
};
const nextRange = {
  start: '2026-10-12T00:00:00.000Z',
  end: '2026-10-19T00:00:00.000Z',
  startDate: '2026-10-12',
  endDate: '2026-10-19',
};
const initialData = {
  items: [mapCalendarOccurrence(graphqlOccurrence())],
  syncStatus: 'ready' as const,
};
const updatedOccurrence = graphqlOccurrence({ overrideTitle: 'Updated' });
const updatedData = {
  items: [mapCalendarOccurrence(updatedOccurrence)],
  syncStatus: 'ready' as const,
};
const calendar: CalendarFieldsFragment = {
  __typename: 'GraphqlCalendar',
  provider: 'GOOGLE',
  capabilities: {
    autoDecline: true,
    conferenceProvider: 'GOOGLE_MEET',
    customRecurrence: true,
    emailReminders: true,
    removeConference: true,
    resetRsvp: true,
    guestPolicy: true,
  },
  id: 'calendar-1',
  linkId: 'link-1',
  emailAddress: 'me@example.com',
  name: 'Work',
  color: '#ff0000',
  isPrimary: true,
  isWritable: true,
  isSubscription: false,
  syncError: null,
  defaultReminders: [],
};

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((res) => {
    resolve = res;
  });
  return { promise, resolve };
}

function makeHost() {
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

/** A sync controller for `host` that finds its cache caught up. */
function caughtUpController(host: CacheHost): CalendarSyncController {
  return {
    syncs: (other: object) => other === host,
    caughtUp: () => true,
    catchUp: async () => 'current',
    canCatchUp: () => true,
  } as unknown as CalendarSyncController;
}

describe('calendar preload observer retirement', () => {
  it.each([false, true])(
    'cancels only requests without a remaining reader (shared=%s)',
    async (shared) => {
      cacheHost = () => undefined;
      const pending = deferred<Ok<CalendarOccurrenceResponse, never>>();
      const signals: AbortSignal[] = [];
      mocks.listOccurrences.mockImplementation(
        (args: { signal: AbortSignal }) => {
          signals.push(args.signal);
          return pending.promise;
        }
      );
      const [readers, setReaders] = createSignal([0, 1]);
      function Reader(props: { id: number }) {
        useCalendarOccurrencesQuery(
          () => ({
            userId: 'user-1',
            range: shared || props.id === 0 ? range : nextRange,
          }),
          () => ({ pollWhileSyncing: false, refetchOnWindowFocus: false })
        );
        return null;
      }
      dispose = render(
        () => (
          <QueryClientProvider client={client}>
            <For each={readers()}>{(id) => <Reader id={id} />}</For>
          </QueryClientProvider>
        ),
        document.body
      );
      await vi.waitFor(() => expect(signals).toHaveLength(shared ? 1 : 2));
      setReaders([1]);
      await vi.waitFor(() => expect(signals[0].aborted).toBe(!shared));
      expect(signals.at(-1)?.aborted).toBe(false);
      setReaders([]);
      await vi.waitFor(() =>
        expect(signals.every((signal) => signal.aborted)).toBe(true)
      );
    }
  );
});

describe('calendar query transport handoff', () => {
  it.each(['REST', 'GraphQL'] as const)(
    'retains the same viewport while switching from %s and fetches its replacement',
    async (from) => {
      const cached = makeHost();
      const [host, setHost] = createSignal<CacheHost | undefined>(
        from === 'GraphQL' ? cached.host : undefined
      );
      cacheHost = host;
      const keys = calendarKeys.occurrences('user-1', range);
      client.setQueryData(
        from === 'GraphQL' ? keys._ctx.graphql.queryKey : keys.queryKey,
        initialData
      );
      const rest = deferred<Ok<CalendarOccurrenceResponse, never>>();
      mocks.listOccurrences.mockReturnValue(rest.promise);
      const query = renderHook(() =>
        useCalendarOccurrencesQuery(() => ({ userId: 'user-1', range }))
      );
      await vi.waitFor(() => expect(query.data).toEqual(initialData));

      setHost(from === 'REST' ? cached.host : undefined);

      await vi.waitFor(() => {
        expect(
          from === 'REST' ? cached.calendarRange : mocks.listOccurrences
        ).toHaveBeenCalledOnce();
        expect(query.isSuccess).toBe(true);
        expect(query.data).toEqual(initialData);
      });
      if (from === 'REST') cached.finish();
      else
        rest.resolve(ok({ ...updatedData, hasMore: false, nextCursor: null }));
      await vi.waitFor(() => expect(query.data).toEqual(updatedData));
    }
  );

  it.each(['date', 'user'] as const)(
    'withholds the previous viewport when the %s changes during a transport switch',
    async (change) => {
      const cached = makeHost();
      const [host, setHost] = createSignal<CacheHost>();
      cacheHost = host;
      const [input, setInput] = createSignal<CalendarOccurrencesQueryInput>({
        userId: 'user-1',
        range,
      });
      client.setQueryData(
        calendarKeys.occurrences('user-1', range).queryKey,
        initialData
      );
      const query = renderHook(() => useCalendarOccurrencesQuery(input));
      await vi.waitFor(() => expect(query.data).toEqual(initialData));

      batch(() => {
        setHost(cached.host);
        setInput({
          userId: change === 'user' ? 'user-2' : 'user-1',
          range: change === 'date' ? nextRange : range,
        });
      });

      await vi.waitFor(() => {
        expect(cached.calendarRange).toHaveBeenCalledOnce();
        expect(query.isPending).toBe(true);
        expect(query.data).toBeUndefined();
      });
    }
  );

  it.each(['REST', 'GraphQL'] as const)(
    'applies optimistic edits while the replacement for %s is still loading',
    async (from) => {
      const cached = makeHost();
      const [host, setHost] = createSignal<CacheHost | undefined>(
        from === 'GraphQL' ? cached.host : undefined
      );
      cacheHost = host;
      // The cache answers as it is: catching up is not what this is about.
      setActiveCalendarSyncController(caughtUpController(cached.host));
      const keys = calendarKeys.occurrences('user-1', range);
      client.setQueryData(
        from === 'GraphQL' ? keys._ctx.graphql.queryKey : keys.queryKey,
        initialData
      );
      const rest = deferred<Ok<CalendarOccurrenceResponse, never>>();
      mocks.listOccurrences.mockReturnValue(rest.promise);
      const query = renderHook(() =>
        useCalendarOccurrencesQuery(() => ({ userId: 'user-1', range }))
      );
      await vi.waitFor(() => expect(query.data).toEqual(initialData));

      setHost(from === 'REST' ? cached.host : undefined);
      await vi.waitFor(() => {
        expect(
          from === 'REST' ? cached.calendarRange : mocks.listOccurrences
        ).toHaveBeenCalledOnce();
        expect(query.data).toEqual(initialData);
      });

      // Calendar mutations cancel reads before patching all occurrence caches.
      // A retained observer-only placeholder would keep showing its old value.
      const filter = { queryKey: calendarKeys.occurrences._def };
      await client.cancelQueries(filter);
      const previous = client.getQueriesData<typeof initialData>(filter);
      client.setQueriesData<typeof initialData>(filter, (data) =>
        data ? updatedData : data
      );

      await vi.waitFor(() => expect(query.data).toEqual(updatedData));

      for (const [queryKey, data] of previous) {
        client.setQueryData(queryKey, data);
      }
      await vi.waitFor(() => expect(query.data).toEqual(initialData));

      // Settlement invalidation must refetch despite the normal Infinity
      // freshness policy restored by the optimistic write and rollback.
      const refresh = client.invalidateQueries(filter);
      await vi.waitFor(() =>
        expect(
          from === 'REST' ? cached.calendarRange : mocks.listOccurrences
        ).toHaveBeenCalledTimes(2)
      );
      if (from === 'REST') cached.finish();
      else
        rest.resolve(ok({ ...updatedData, hasMore: false, nextCursor: null }));
      await refresh;
      await vi.waitFor(() => expect(query.data).toEqual(updatedData));
    }
  );

  it.each(['REST', 'GraphQL'] as const)(
    'retains an exact viewport cached by %s when its new reader mounts',
    async (from) => {
      const cached = makeHost();
      cacheHost = () => (from === 'REST' ? cached.host : undefined);
      const keys = calendarKeys.occurrences('user-1', range);
      client.setQueryData(
        from === 'GraphQL' ? keys._ctx.graphql.queryKey : keys.queryKey,
        initialData
      );
      const rest = deferred<Ok<CalendarOccurrenceResponse, never>>();
      mocks.listOccurrences.mockReturnValue(rest.promise);

      const query = renderHook(() =>
        useCalendarOccurrencesQuery(() => ({ userId: 'user-1', range }))
      );

      await vi.waitFor(() => {
        expect(
          from === 'REST' ? cached.calendarRange : mocks.listOccurrences
        ).toHaveBeenCalledOnce();
        expect(query.isSuccess).toBe(true);
        expect(query.data).toEqual(initialData);
      });
    }
  );

  it.each(['REST', 'GraphQL'] as const)(
    'keeps calendar names and colors while switching from %s',
    async (from) => {
      const cached = makeHost();
      const [host, setHost] = createSignal<CacheHost | undefined>(
        from === 'GraphQL' ? cached.host : undefined
      );
      cacheHost = host;
      const keys = calendarKeys.visibleCalendars('user-1');
      const calendars = [mapVisibleCalendar(calendar)];
      client.setQueryData(
        from === 'GraphQL' ? keys._ctx.graphql.queryKey : keys.queryKey,
        calendars
      );
      const replacement = { ...calendar, name: 'Renamed', color: '#00ff00' };
      const graphql = deferred<{
        data: { user: { calendars: CalendarFieldsFragment[] } };
      }>();
      mocks.graphqlQuery.mockReturnValue({ toPromise: () => graphql.promise });
      const rest = deferred<Ok<ListCalendarsResponse, never>>();
      mocks.listCalendars.mockReturnValue(rest.promise);
      const query = renderHook(useVisibleCalendarsQuery);
      await vi.waitFor(() => expect(query.data).toEqual(calendars));

      setHost(from === 'REST' ? cached.host : undefined);

      await vi.waitFor(() => {
        expect(
          from === 'REST' ? mocks.graphqlQuery : mocks.listCalendars
        ).toHaveBeenCalledOnce();
        expect(query.isSuccess).toBe(true);
        expect(query.data).toEqual(calendars);
      });
      if (from === 'REST') {
        graphql.resolve({ data: { user: { calendars: [replacement] } } });
      } else {
        rest.resolve(ok({ calendars: [mapVisibleCalendar(replacement)] }));
      }
      await vi.waitFor(() =>
        expect(query.data).toEqual([mapVisibleCalendar(replacement)])
      );
    }
  );
});

describe('a viewport waiting on a starting cache', () => {
  /** A host still starting: its first range read answers when told to. */
  const startingHost = (title: string) => {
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
            record: { ...updatedOccurrence, overrideTitle: title },
          },
        ],
      }),
    } as unknown as CacheHost;
    return {
      host,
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
  };

  it.each(['disabled', 'replaced'] as const)(
    'reads again when its host is %s, and never shows the old host’s late answer',
    async (mode) => {
      vi.useFakeTimers();
      const retired = startingHost('Retired cache data');
      const fresh = makeHost();
      const [host, setHost] = createSignal<CacheHost | undefined>(retired.host);
      cacheHost = host;
      // Offline as the cache starts: the server read fails, and the viewport
      // waits for the starting cache's own read.
      mocks.listOccurrences.mockRejectedValueOnce(new Error('offline'));
      mocks.listOccurrences.mockResolvedValue(
        ok({ ...updatedData, hasMore: false, nextCursor: null })
      );
      try {
        const query = renderHook(() =>
          useCalendarOccurrencesQuery(() => ({ userId: 'user-1', range }))
        );
        await vi.advanceTimersByTimeAsync(1_000);
        expect(mocks.listOccurrences).toHaveBeenCalledOnce();
        expect(query.isPending).toBe(true);

        setHost(mode === 'disabled' ? undefined : fresh.host);
        await vi.advanceTimersByTimeAsync(1);
        if (mode === 'replaced') {
          expect(fresh.calendarRange).toHaveBeenCalledOnce();
          fresh.finish();
          await vi.advanceTimersByTimeAsync(1);
        }
        expect(query.data).toEqual(updatedData);

        retired.finish();
        await vi.advanceTimersByTimeAsync(100);
        expect(query.data).toEqual(updatedData);
      } finally {
        vi.useRealTimers();
      }
    }
  );
});

describe('a replaced cache host', () => {
  it('reads on the replacement when the old read waits to retry offline', async () => {
    vi.useFakeTimers();
    client.setDefaultOptions({ queries: { retry: 1, retryDelay: 1 } });
    const wasOnline = onlineManager.isOnline();
    // A host still starting, whose first read never answers.
    const starting = { ...makeHost().host };
    const fresh = makeHost();
    const [host, setHost] = createSignal<CacheHost | undefined>(starting);
    cacheHost = host;
    mocks.listOccurrences.mockRejectedValue(new Error('offline'));
    onlineManager.setOnline(false);
    try {
      const query = renderHook(() =>
        useCalendarOccurrencesQuery(() => ({ userId: 'user-1', range }))
      );
      // The server read fails, the starting cache does not answer in time,
      // and the retry waits for the network.
      await vi.advanceTimersByTimeAsync(11_010);
      expect(query.fetchStatus).toBe('paused');

      setHost(fresh.host);
      fresh.finish();
      await vi.advanceTimersByTimeAsync(50);
      expect(fresh.calendarRange).toHaveBeenCalledOnce();
      expect(query.data).toEqual(updatedData);
    } finally {
      onlineManager.setOnline(wasOnline);
      vi.useRealTimers();
    }
  });

  it.each([false, true])(
    'reads a new account once on a host replaced with it (batched: %s)',
    async (batched) => {
      vi.useFakeTimers();
      const initial = makeHost();
      const fresh = makeHost();
      const [host, setHost] = createSignal<CacheHost | undefined>(initial.host);
      const [account, setAccount] = createSignal('old-account');
      cacheHost = host;
      try {
        const query = renderHook(() =>
          useCalendarOccurrencesQuery(() => ({
            userId: account(),
            range: account() === 'old-account' ? range : nextRange,
          }))
        );
        await vi.advanceTimersByTimeAsync(1);
        expect(initial.calendarRange).toHaveBeenCalledOnce();

        const change = () => {
          setHost(fresh.host);
          setAccount('new-account');
        };
        if (batched) batch(change);
        else change();
        fresh.finish();
        await vi.advanceTimersByTimeAsync(50);
        const previousKey = calendarKeys.occurrences('old-account', range)._ctx
          .graphql.queryKey;
        expect({
          calls: fresh.calendarRange.mock.calls.length,
          old: client.getQueryData(previousKey),
          active: query.data,
        }).toEqual({ calls: 1, old: undefined, active: updatedData });
      } finally {
        vi.useRealTimers();
      }
    }
  );

  it('keeps the read a refresh starts on the replacement while the old read is cancelled', async () => {
    vi.useFakeTimers();
    const initial = makeHost();
    const fresh = makeHost();
    const [host, setHost] = createSignal<CacheHost | undefined>(initial.host);
    cacheHost = host;
    const key = calendarKeys.occurrences('user-1', range)._ctx.graphql.queryKey;
    client.setQueryData(key, initialData, { updatedAt: 0 });
    try {
      const query = renderHook(() =>
        useCalendarOccurrencesQuery(() => ({ userId: 'user-1', range }))
      );
      await vi.advanceTimersByTimeAsync(1);
      expect(initial.calendarRange).toHaveBeenCalledOnce();

      // A change in the cache refreshes the week as the host is replaced.
      setHost(fresh.host);
      const refresh = client.invalidateQueries(
        { queryKey: key },
        { cancelRefetch: false }
      );
      await vi.advanceTimersByTimeAsync(1);
      fresh.finish();
      await refresh;
      await vi.advanceTimersByTimeAsync(1);

      expect({
        calls: fresh.calendarRange.mock.calls.length,
        data: query.data,
      }).toEqual({ calls: 1, data: updatedData });
    } finally {
      vi.useRealTimers();
    }
  });

  it('reads again on a host the viewport returns to while its cancelled read there unwinds', async () => {
    vi.useFakeTimers();
    const initial = makeHost();
    const middle = makeHost();
    const [host, setHost] = createSignal<CacheHost | undefined>(initial.host);
    cacheHost = host;
    const key = calendarKeys.occurrences('user-1', range)._ctx.graphql.queryKey;
    try {
      const query = renderHook(() =>
        useCalendarOccurrencesQuery(() => ({ userId: 'user-1', range }))
      );
      await vi.advanceTimersByTimeAsync(1);
      expect(initial.calendarRange).toHaveBeenCalledOnce();

      // The host is replaced, a refresh reads on the replacement, and the
      // first host comes back before its cancelled read has answered.
      setHost(middle.host);
      const refresh = client.invalidateQueries(
        { queryKey: key },
        { cancelRefetch: false }
      );
      expect(middle.calendarRange).toHaveBeenCalledOnce();
      setHost(initial.host);
      initial.finish();
      await vi.advanceTimersByTimeAsync(50);

      expect({
        initial: initial.calendarRange.mock.calls.length,
        middle: middle.calendarRange.mock.calls.length,
        data: query.data,
      }).toEqual({ initial: 2, middle: 1, data: updatedData });
      middle.finish();
      await refresh;
    } finally {
      middle.finish();
      vi.useRealTimers();
    }
  });

  it('reads on the replacement while another query client reads the same week there', async () => {
    vi.useFakeTimers();
    const initial = makeHost();
    const fresh = makeHost();
    const [host, setHost] = createSignal<CacheHost | undefined>(initial.host);
    const otherClient = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });
    const key = calendarKeys.occurrences('user-1', range)._ctx.graphql.queryKey;
    const flag = await import('../graphql/flag');
    // This viewport reads on the host being replaced; the other client's
    // already reads on the replacement.
    const hosts = vi
      .spyOn(flag, 'useGraphqlCalendarHost')
      .mockReturnValueOnce(host)
      .mockReturnValueOnce(() => fresh.host);
    const query = renderHook(() =>
      useCalendarOccurrencesQuery(() => ({ userId: 'user-1', range }))
    );
    function OtherViewport() {
      useCalendarOccurrencesQuery(() => ({ userId: 'user-1', range }));
      return null;
    }
    const disposeOther = render(
      () => (
        <QueryClientProvider client={otherClient}>
          <OtherViewport />
        </QueryClientProvider>
      ),
      document.body
    );
    try {
      await vi.advanceTimersByTimeAsync(1);
      expect({
        initial: initial.calendarRange.mock.calls.length,
        fresh: fresh.calendarRange.mock.calls.length,
      }).toEqual({ initial: 1, fresh: 1 });

      setHost(fresh.host);
      await vi.advanceTimersByTimeAsync(1);
      fresh.finish();
      await vi.advanceTimersByTimeAsync(1);

      expect({
        calls: fresh.calendarRange.mock.calls.length,
        data: query.data,
        other: otherClient.getQueryData(key),
      }).toEqual({ calls: 2, data: updatedData, other: updatedData });
    } finally {
      disposeOther();
      otherClient.clear();
      hosts.mockRestore();
      vi.useRealTimers();
    }
  });

  it('keeps the newer events read without a host when a replacement arrives', async () => {
    vi.useFakeTimers();
    const initial = makeHost();
    const fresh = makeHost();
    const [host, setHost] = createSignal<CacheHost | undefined>(initial.host);
    cacheHost = host;
    const keys = calendarKeys.occurrences('user-1', range);
    client.setQueryData(keys._ctx.graphql.queryKey, initialData);
    mocks.listOccurrences.mockResolvedValue(
      ok({ ...updatedData, hasMore: false, nextCursor: null })
    );
    try {
      const query = renderHook(() =>
        useCalendarOccurrencesQuery(() => ({ userId: 'user-1', range }))
      );
      await vi.advanceTimersByTimeAsync(1);
      expect(query.data).toEqual(initialData);

      // The host goes away and the viewport reads the newer events without
      // it; the replacement's own cache entry still holds the older ones.
      setHost(undefined);
      await vi.advanceTimersByTimeAsync(50);
      expect(query.data).toEqual(updatedData);
      setHost(fresh.host);
      const shown = query.data;
      fresh.finish();
      await vi.advanceTimersByTimeAsync(50);

      expect({
        shown,
        reads: fresh.calendarRange.mock.calls.length,
        data: query.data,
      }).toEqual({ shown: updatedData, reads: 1, data: updatedData });
    } finally {
      vi.useRealTimers();
    }
  });

  it.each([
    'an answer in the same millisecond',
    'an edit that changes nothing on both keys',
    'a rollback of the cache key',
  ] as const)(
    'keeps the newer events read without a host when it returns after %s',
    async (mode) => {
      vi.useFakeTimers();
      const initial = makeHost();
      const fresh = makeHost();
      const [host, setHost] = createSignal<CacheHost | undefined>(initial.host);
      cacheHost = host;
      const keys = calendarKeys.occurrences('user-1', range);
      client.setQueryData(keys._ctx.graphql.queryKey, initialData);
      const before = client.getQueriesData<typeof initialData>({
        queryKey: calendarKeys.occurrences._def,
      });
      mocks.listOccurrences.mockResolvedValue(
        ok({ ...updatedData, hasMore: false, nextCursor: null })
      );
      try {
        const query = renderHook(() =>
          useCalendarOccurrencesQuery(() => ({ userId: 'user-1', range }))
        );
        await vi.advanceTimersByTimeAsync(
          mode === 'an answer in the same millisecond' ? 0 : 1
        );
        setHost(undefined);
        await vi.advanceTimersByTimeAsync(0);
        expect(query.data).toEqual(updatedData);
        if (mode !== 'an answer in the same millisecond') {
          await vi.advanceTimersByTimeAsync(2);
          if (mode === 'a rollback of the cache key') {
            for (const [key, data] of before) client.setQueryData(key, data);
          } else {
            client.setQueriesData(
              { queryKey: calendarKeys.occurrences._def },
              (data) => data
            );
          }
        }

        setHost(fresh.host);
        const shown = query.data;
        fresh.finish();
        await vi.advanceTimersByTimeAsync(20);
        expect({
          shown,
          reads: fresh.calendarRange.mock.calls.length,
          data: query.data,
        }).toEqual({ shown: updatedData, reads: 1, data: updatedData });
      } finally {
        vi.useRealTimers();
      }
    }
  );

  it('keeps the newer events read without a host after a read failed on a host before', async () => {
    vi.useFakeTimers();
    const failed = makeHost();
    const fresh = makeHost();
    const [host, setHost] = createSignal<CacheHost | undefined>(undefined);
    cacheHost = host;
    mocks.listOccurrences.mockResolvedValue(
      ok({ ...initialData, hasMore: false, nextCursor: null })
    );
    try {
      const query = renderHook(() =>
        useCalendarOccurrencesQuery(() => ({ userId: 'user-1', range }))
      );
      await vi.advanceTimersByTimeAsync(1);
      expect(query.data).toEqual(initialData);

      // The host's read fails: its key keeps the events it was seeded with.
      failed.calendarRange.mockRejectedValueOnce(
        new Error('cache unavailable')
      );
      mocks.listOccurrences.mockRejectedValueOnce(new Error('offline'));
      setHost(failed.host);
      await vi.advanceTimersByTimeAsync(1);
      expect(query.isError).toBe(true);

      setHost(undefined);
      mocks.listOccurrences.mockResolvedValue(
        ok({ ...updatedData, hasMore: false, nextCursor: null })
      );
      await query.refetch();
      await vi.advanceTimersByTimeAsync(1);
      expect(query.data).toEqual(updatedData);

      setHost(fresh.host);
      await vi.advanceTimersByTimeAsync(1);
      expect(fresh.calendarRange).toHaveBeenCalledOnce();
      expect(query.data).toEqual(updatedData);
    } finally {
      vi.useRealTimers();
    }
  });

  it('reads the server no second time when a host goes before its read answers', async () => {
    vi.useFakeTimers();
    const first = makeHost();
    const second = makeHost();
    const [host, setHost] = createSignal<CacheHost | undefined>(first.host);
    cacheHost = host;
    setActiveCalendarSyncController({
      syncs: () => true,
      caughtUp: () => true,
      catchUp: async () => 'current',
      canCatchUp: () => true,
    } as unknown as CalendarSyncController);
    const keys = calendarKeys.occurrences('user-1', range);
    client.setQueryData(keys._ctx.graphql.queryKey, initialData);
    mocks.listOccurrences.mockResolvedValue(
      ok({ ...updatedData, hasMore: false, nextCursor: null })
    );
    try {
      const query = renderHook(() =>
        useCalendarOccurrencesQuery(() => ({ userId: 'user-1', range }))
      );
      await vi.advanceTimersByTimeAsync(1);
      setHost(undefined);
      await vi.advanceTimersByTimeAsync(1);
      expect(query.data).toEqual(updatedData);

      // A host returns and goes again before its read answers: the server's
      // key still holds the newest answer, which the host's key only copied.
      setHost(second.host);
      await vi.advanceTimersByTimeAsync(1);
      expect(second.calendarRange).toHaveBeenCalledOnce();
      setHost(undefined);
      await vi.advanceTimersByTimeAsync(1);

      expect({
        requests: mocks.listOccurrences.mock.calls.length,
        title: query.data?.items[0]?.event.title,
      }).toEqual({ requests: 1, title: 'Updated' });
    } finally {
      vi.useRealTimers();
    }
  });

  it('shows the newer server answer when a host returns after the viewport closed', async () => {
    vi.useFakeTimers();
    const initial = makeHost();
    const replacement = makeHost();
    const [host, setHost] = createSignal<CacheHost | undefined>(initial.host);
    cacheHost = host;
    const keys = calendarKeys.occurrences('user-1', range);
    client.setQueryData(keys._ctx.graphql.queryKey, initialData);
    mocks.listOccurrences.mockResolvedValue(
      ok({ ...updatedData, hasMore: false, nextCursor: null })
    );
    const mount = () =>
      renderHook(() =>
        useCalendarOccurrencesQuery(() => ({ userId: 'user-1', range }))
      );
    try {
      const closed = mount();
      await vi.advanceTimersByTimeAsync(1);
      setHost(undefined);
      await vi.advanceTimersByTimeAsync(1);
      expect(closed.data).toEqual(updatedData);
      dispose?.();
      dispose = undefined;

      setActiveCalendarSyncController(caughtUpController(replacement.host));
      setHost(replacement.host);
      const query = mount();
      await vi.advanceTimersByTimeAsync(1);
      const shown = query.data;
      replacement.finish();
      await vi.advanceTimersByTimeAsync(10);

      expect({
        reads: replacement.calendarRange.mock.calls.length,
        shown: shown?.items[0]?.event.title,
        title: query.data?.items[0]?.event.title,
      }).toEqual({ reads: 1, shown: 'Updated', title: 'Updated' });
    } finally {
      vi.useRealTimers();
    }
  });

  it('shows the newer server answer for the week it moves to as a host arrives', async () => {
    vi.useFakeTimers();
    const arriving = makeHost();
    const [host, setHost] = createSignal<CacheHost | undefined>();
    const [selected, setSelected] = createSignal(range);
    cacheHost = host;
    // An older cache answer for the next week, from before this page read.
    const next = calendarKeys.occurrences('user-1', nextRange);
    client.setQueryData(next._ctx.graphql.queryKey, initialData);
    mocks.listOccurrences.mockResolvedValue(
      ok({ ...updatedData, hasMore: false, nextCursor: null })
    );
    try {
      const query = renderHook(() =>
        useCalendarOccurrencesQuery(() => ({
          userId: 'user-1',
          range: selected(),
        }))
      );
      await vi.advanceTimersByTimeAsync(1);
      // The server answers the next week, and the viewport goes back.
      setSelected(nextRange);
      await vi.advanceTimersByTimeAsync(1);
      expect(query.data).toEqual(updatedData);
      setSelected(range);
      await vi.advanceTimersByTimeAsync(1);

      setActiveCalendarSyncController(caughtUpController(arriving.host));
      batch(() => {
        setSelected(nextRange);
        setHost(arriving.host);
      });
      await vi.advanceTimersByTimeAsync(1);
      const shown = query.data;
      arriving.finish();
      await vi.advanceTimersByTimeAsync(10);

      expect({
        reads: arriving.calendarRange.mock.calls.length,
        shown: shown?.items[0]?.event.title,
        title: query.data?.items[0]?.event.title,
      }).toEqual({ reads: 1, shown: 'Updated', title: 'Updated' });
    } finally {
      vi.useRealTimers();
    }
  });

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

  it("seeds no failed write's restored answer over a newer one the other transport fetched", async () => {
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
      // The rollback puts the server key's older answer back.
      expect(client.getQueryData(keys.queryKey)).toEqual(initialData);

      const query = renderHook(() =>
        useCalendarOccurrencesQuery(() => ({ userId: 'user-1', range }))
      );
      await vi.advanceTimersByTimeAsync(1);
      expect(query.data?.items[0]?.event.title).toBe('Intermediate');
    } finally {
      closeWriter?.();
      ready.finish();
      vi.useRealTimers();
    }
  });

  it.each([
    ['still starting', false],
    ['already answering', true],
  ] as const)(
    'brings a returning host %s forward before it answers, though its read starts before its sync controller',
    async (_, answering) => {
      vi.useFakeTimers();
      const returning = makeHost();
      let record = graphqlOccurrence();
      const fresh = {
        ...returning.host,
        onCacheGenerationChanged: () => () => {},
        readRecordsByKeys: async () => ({
          revision: '1',
          records: [
            {
              recordKey: `GraphqlCalendarOccurrence:${record.id}`,
              record,
            },
          ],
        }),
      } as unknown as CacheHost;
      if (answering) markCalendarCacheAnswered(fresh);
      const [host, setHost] = createSignal<CacheHost | undefined>(undefined);
      cacheHost = host;
      mocks.listOccurrences.mockResolvedValue(
        ok({ ...updatedData, hasMore: false, nextCursor: null })
      );
      // The delta brings the newer event into the cache.
      const catchUp = vi
        .spyOn(CalendarSyncController.prototype, 'catchUp')
        .mockImplementation(async () => {
          record = updatedOccurrence;
          return 'held';
        });
      try {
        const query = renderHook(() => {
          useCalendarCache(() => true);
          return useCalendarOccurrencesQuery(() => ({
            userId: 'user-1',
            range,
          }));
        });
        await vi.advanceTimersByTimeAsync(1);
        expect(query.data).toEqual(updatedData);

        setHost(fresh);
        returning.finish();
        await vi.advanceTimersByTimeAsync(20);
        expect({
          catchUps: catchUp.mock.calls.length,
          title: query.data?.items[0]?.event.title,
        }).toEqual({
          catchUps: 1,
          title: updatedData.items[0]?.event.title,
        });
      } finally {
        catchUp.mockRestore();
        vi.useRealTimers();
      }
    }
  );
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
