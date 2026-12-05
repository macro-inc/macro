import type { CacheHost } from '@graphql-cache/index';
import type { CalendarRangeInput } from '@service-storage/graphql/generated/graphql';
import {
  onlineManager,
  QueryClient,
  QueryClientProvider,
} from '@tanstack/solid-query';
import { type Accessor, batch, createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { markCalendarCacheAnswered } from '../graphql/readiness';
import {
  CalendarSyncController,
  setActiveCalendarSyncController,
} from '../graphql/sync-controller';
import {
  graphqlOccurrence,
  graphqlOccurrencePage,
} from '../graphql/tests/fixtures';
import { useCalendarCache } from '../graphql/use-calendar-cache';
import { calendarKeys } from '../keys';
import { useCalendarOccurrencesQuery } from '../occurrences';
import {
  caughtUpController,
  initialData,
  makeHost,
  nextRange,
  range,
  updatedData,
  updatedOccurrence,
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
vi.mock('@service-connection/websocket', () => ({ ws: {} }));
vi.mock('@macro-inc/collaboration/websocket', () => ({
  createReconnectEffect: () => {},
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
    mocks.directPage.mockRejectedValue(new Error('offline'));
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
    mocks.directPage.mockResolvedValue(
      graphqlOccurrencePage([updatedOccurrence])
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
      mocks.directPage.mockResolvedValue(
        graphqlOccurrencePage([updatedOccurrence])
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
    mocks.directPage.mockResolvedValue(
      graphqlOccurrencePage([graphqlOccurrence()])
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
      mocks.directPage.mockRejectedValueOnce(new Error('offline'));
      setHost(failed.host);
      await vi.advanceTimersByTimeAsync(1);
      expect(query.isError).toBe(true);

      setHost(undefined);
      mocks.directPage.mockResolvedValue(
        graphqlOccurrencePage([updatedOccurrence])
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
      willBeCaughtUp: () => true,
    } as unknown as CalendarSyncController);
    const keys = calendarKeys.occurrences('user-1', range);
    client.setQueryData(keys._ctx.graphql.queryKey, initialData);
    mocks.directPage.mockResolvedValue(
      graphqlOccurrencePage([updatedOccurrence])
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
        requests: mocks.directPage.mock.calls.length,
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
    mocks.directPage.mockResolvedValue(
      graphqlOccurrencePage([updatedOccurrence])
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
    mocks.directPage.mockResolvedValue(
      graphqlOccurrencePage([updatedOccurrence])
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
      mocks.directPage.mockResolvedValue(
        graphqlOccurrencePage([updatedOccurrence])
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
