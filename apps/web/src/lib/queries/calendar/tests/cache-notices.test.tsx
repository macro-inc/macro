import type { CacheHost, CalendarRangeCacheResult } from '@graphql-cache/index';
import { parseCacheRevision } from '@graphql-cache/protocol';
import type { CalendarRangeInput } from '@service-storage/graphql/generated/graphql';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { type Accessor, createRenderEffect, createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useVisibleCalendarsQuery } from '../calendars';
import { markCalendarCacheAnswered } from '../graphql/readiness';
import {
  type CalendarChangesPage,
  CalendarSyncController,
  MAX_DELTA_RETRIES,
  setActiveCalendarSyncController,
} from '../graphql/sync-controller';
import {
  graphqlOccurrence,
  graphqlOccurrencePage,
} from '../graphql/tests/fixtures';
import { calendarKeys } from '../keys';
import {
  snapshotOccurrenceViewports,
  useCalendarOccurrencesQuery,
} from '../occurrences';
import {
  caughtUpController,
  deferred,
  initialData,
  range,
  updatedData,
  updatedOccurrence,
} from './handoff.test-helpers';

// What a viewport on the calendar cache reads when the cache tells it of a
// change: how often, when, and from where.

const mocks = vi.hoisted(() => ({
  directPage: vi.fn(),
  soupQuery: vi.fn(),
}));

let cacheHost: Accessor<CacheHost | undefined>;
let client: QueryClient;
let dispose: (() => void) | undefined;
let controllers: CalendarSyncController[] = [];

vi.mock('@core/context/user', () => ({
  useUserId: () => () => 'user-1',
}));
vi.mock('../graphql/flag', () => ({
  useGraphqlCalendarHost: () => () => cacheHost(),
  answeringGraphqlCalendarHost: () => undefined,
  markCalendarCacheUnsupported: vi.fn(),
}));
vi.mock('@service-email/client', () => ({
  emailClient: { listCalendars: vi.fn(), deleteCalendarEvent: vi.fn() },
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: () => ({ query: mocks.soupQuery }),
  subscribeGraphqlSoupReconnected: () => () => {},
}));
vi.mock('@core/cross-tab/tab-leader', () => ({
  createTabLeaderSignal: () => () => false,
}));
vi.mock('../graphql/mutations', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../graphql/mutations')>()),
  trackCalendarCreateSettlements: () => () => {},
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

type Occurrence = ReturnType<typeof graphqlOccurrence>;

const WATERMARK = [{ linkId: 'fixture-link', seq: '1' }];

const recordKey = (record: Occurrence) =>
  `GraphqlCalendarOccurrence:${record.id}`;

/** The cache's answer for a covered week holding `records`. */
function week(
  records: Occurrence[],
  { optimistic = false }: { optimistic?: boolean } = {}
): CalendarRangeCacheResult {
  return {
    kind: 'range',
    revision: parseCacheRevision('1'),
    occurrenceKeys: records.map(recordKey),
    gaps: [],
    freshness: 'fresh',
    uncertainEventKeys: [],
    optimistic,
    watermark: WATERMARK,
  };
}

/** A delta page with no changes, which still advances the watermark. */
const NO_CHANGES: CalendarChangesPage = {
  calendars: [],
  events: [],
  deletedEventIds: [],
  deletedCalendarIds: [],
  newWatermark: WATERMARK,
  hasMore: false,
  resetRequired: false,
} as unknown as CalendarChangesPage;

/** The server's direct answer for the week. */
const serverPage = (records: Occurrence[]) => graphqlOccurrencePage(records);

const wait = (ms: number) =>
  new Promise<void>((resolve) => setTimeout(resolve, ms));

/**
 * A cache host for the week. Like the engine's, its every commit tells
 * listeners of a change, even one that changes nothing, and a hydration
 * reaches only the listeners that asked for hydrations.
 */
function weekHost({
  readWeek,
  records = [updatedOccurrence],
  selecting,
}: {
  readWeek: () => Promise<CalendarRangeCacheResult>;
  records?: Occurrence[];
  selecting?: () => Promise<void>;
}) {
  const listeners = new Map<
    Parameters<CacheHost['onCacheChanged']>[0],
    boolean
  >();
  let revision = 1;
  const advance = () => {
    revision += 1;
    return parseCacheRevision(String(revision));
  };
  const notify = () => {
    const next = advance();
    for (const listener of listeners.keys()) listener(next);
    return next;
  };
  /** A background page of documents, as Soup's backfill hydrates. */
  const hydrate = () => {
    const next = advance();
    for (const [listener, hearsHydrations] of listeners) {
      if (hearsHydrations)
        listener(next, { searchChangedBuckets: ['document'] });
    }
  };
  const host = {
    calendarRange: vi.fn(async (args: { startMs: number }) =>
      // The sync state the delta starts from.
      args.startMs === 0 ? week([]) : readWeek()
    ),
    readRecordsByKeys: vi.fn(async ({ keys }: { keys: string[] }) => {
      await selecting?.();
      return {
        revision: parseCacheRevision(String(revision)),
        records: records
          .filter((record) => keys.includes(recordKey(record)))
          .map((record) => ({ recordKey: recordKey(record), record })),
      };
    }),
    calendarCommit: vi.fn(async () => ({
      kind: 'committed',
      revision: notify(),
      changed: [],
    })),
    onCacheChanged: (
      listener: Parameters<CacheHost['onCacheChanged']>[0],
      options?: Parameters<CacheHost['onCacheChanged']>[1]
    ) => {
      listeners.set(listener, options?.includeHydration ?? false);
      return () => {
        listeners.delete(listener);
      };
    },
  } as unknown as CacheHost;
  markCalendarCacheAnswered(host);
  cacheHost = () => host;
  return { host, notify, hydrate };
}

/** A sync controller for `host` that knows of a change the cache lacks. */
function behindController(
  host: CacheHost,
  fetchChanges: () => Promise<CalendarChangesPage>
) {
  const controller = new CalendarSyncController(host, {
    fetchChanges,
    refetchCalendars: async () => undefined,
  });
  controllers.push(controller);
  setActiveCalendarSyncController(controller);
  controller.noticeChange();
  return controller;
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

const useWeek = () =>
  renderHook(() =>
    useCalendarOccurrencesQuery(() => ({ userId: 'user-1', range }))
  );

const weekKey = () =>
  calendarKeys.occurrences('user-1', range)._ctx.graphql.queryKey;

let visibility: ReturnType<typeof vi.spyOn>;

function setVisibility(state: DocumentVisibilityState) {
  visibility.mockReturnValue(state);
  document.dispatchEvent(new Event('visibilitychange'));
}

beforeEach(() => {
  vi.clearAllMocks();
  vi.useFakeTimers({
    toFake: ['setTimeout', 'clearTimeout', 'Date', 'performance'],
  });
  visibility = vi
    .spyOn(document, 'visibilityState', 'get')
    .mockReturnValue('visible');
  client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  client.clear();
  for (const controller of controllers) controller.dispose();
  controllers = [];
  setActiveCalendarSyncController(undefined);
  mocks.directPage.mockReset();
  visibility.mockRestore();
  vi.useRealTimers();
});

describe('a cache change notice', () => {
  it('stops reading when a slow delta commits while the server answers the week', async () => {
    const { host } = weekHost({
      readWeek: async () => {
        await wait(200);
        return week([updatedOccurrence]);
      },
    });
    const fetchChanges = vi.fn(async () => {
      await wait(850);
      return NO_CHANGES;
    });
    behindController(host, fetchChanges);
    mocks.directPage.mockImplementation(async () => {
      await wait(100);
      return serverPage([updatedOccurrence]);
    });

    const query = useWeek();
    await vi.advanceTimersByTimeAsync(2_400);
    expect(query.data).toEqual(updatedData);

    // The delta's commit lands while the server read is out, and the
    // server's answer leaves the cache behind again: reading the week once
    // more would start another delta, whose commit would start the next.
    await vi.advanceTimersByTimeAsync(5_000);
    expect({
      direct: mocks.directPage.mock.calls.length,
      deltas: fetchChanges.mock.calls.length,
    }).toEqual({ direct: 1, deltas: 1 });
  });

  it('stops reading when the delta commits after the server answered the week', async () => {
    const { host } = weekHost({
      readWeek: async () => {
        await wait(200);
        return week([updatedOccurrence]);
      },
    });
    const fetchChanges = vi.fn(async () => {
      await wait(1_500);
      return NO_CHANGES;
    });
    behindController(host, fetchChanges);
    mocks.directPage.mockImplementation(async () => {
      await wait(100);
      return serverPage([updatedOccurrence]);
    });

    const query = useWeek();
    await vi.advanceTimersByTimeAsync(2_400);
    expect(query.data).toEqual(updatedData);

    // The delta read the server before the direct answer, so its commit, with
    // no read out, finds the cache still behind the week on screen.
    await vi.advanceTimersByTimeAsync(8_000);
    expect({
      direct: mocks.directPage.mock.calls.length,
      deltas: fetchChanges.mock.calls.length,
    }).toEqual({ direct: 1, deltas: 1 });
  });

  it.each(['while it runs', 'after it ends'] as const)(
    'stops reading when the cache answers the week after the server did, and its delta commit tells of it %s',
    async (order) => {
      let rangeReads = 0;
      const { host, notify } = weekHost({
        readWeek: async () => {
          rangeReads += 1;
          await wait(1_300);
          return week([updatedOccurrence]);
        },
      });
      if (order === 'after it ends') {
        vi.mocked(host.calendarCommit).mockImplementation(async () => {
          setTimeout(notify, 1);
          return {
            kind: 'committed',
            revision: parseCacheRevision('2'),
            changed: [],
          };
        });
      }
      const fetchChanges = vi.fn(async () => NO_CHANGES);
      behindController(host, fetchChanges);
      mocks.directPage.mockImplementation(async () => {
        await wait(50);
        return serverPage([updatedOccurrence]);
      });

      // The server answers past the read deadline. The cache's late range then
      // catches the cache up to that answer.
      const query = useWeek();
      await vi.advanceTimersByTimeAsync(1_550);
      expect({
        data: query.data,
        direct: mocks.directPage.mock.calls.length,
        deltas: fetchChanges.mock.calls.length,
      }).toEqual({ data: updatedData, direct: 1, deltas: 1 });

      // The commit's notice reads the week again, and waits for the cache
      // however slowly it answers: a server answer would leave the cache behind
      // it again, and the next late range would run the next delta. A notice
      // during the delta reads the range again once the delta ends, since the
      // first may have read before its commit.
      await vi.advanceTimersByTimeAsync(7_000);
      expect({
        direct: mocks.directPage.mock.calls.length,
        deltas: fetchChanges.mock.calls.length,
        rangeReads,
      }).toEqual({
        direct: 1,
        deltas: 1,
        rangeReads: order === 'while it runs' ? 4 : 3,
      });
      const settled = { rangeReads, direct: 1, deltas: 1 };
      await vi.advanceTimersByTimeAsync(10_000);
      expect({
        rangeReads,
        direct: mocks.directPage.mock.calls.length,
        deltas: fetchChanges.mock.calls.length,
      }).toEqual(settled);
    }
  );

  it('reads the server once for a change when the cache gives the week no answer', async () => {
    const { host, notify } = weekHost({
      readWeek: async () => week([graphqlOccurrence()]),
      records: [graphqlOccurrence()],
    });
    setActiveCalendarSyncController(caughtUpController(host));
    mocks.directPage.mockResolvedValue(serverPage([updatedOccurrence]));

    const query = useWeek();
    await vi.advanceTimersByTimeAsync(10);
    expect(query.data).toEqual(initialData);

    // An owner handoff holds every cache read.
    vi.mocked(host.calendarRange).mockImplementation(
      () => new Promise(() => {})
    );
    notify();
    await vi.advanceTimersByTimeAsync(9_000);
    expect(mocks.directPage).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1_100);
    expect({
      data: query.data,
      direct: mocks.directPage.mock.calls.length,
    }).toEqual({ data: updatedData, direct: 1 });
  });

  it('keeps waiting for the cache when the query retries a read for a change', async () => {
    let reads = 0;
    const { host, notify } = weekHost({
      readWeek: async () => {
        reads += 1;
        if (reads === 2) throw new Error('temporary cache error');
        if (reads === 3) await wait(1_300);
        return week([graphqlOccurrence()]);
      },
      records: [graphqlOccurrence()],
    });
    setActiveCalendarSyncController(caughtUpController(host));
    client.setDefaultOptions({
      queries: { retry: (failures) => failures < 1, retryDelay: 1 },
    });
    mocks.directPage.mockRejectedValueOnce(
      new TypeError('first server read refused')
    );
    mocks.directPage.mockResolvedValue(serverPage([updatedOccurrence]));

    const query = useWeek();
    await vi.advanceTimersByTimeAsync(10);
    expect(query.data).toEqual(initialData);

    // The read for the change fails on both paths, so the query retries it,
    // and the retry waits for the cache as the first attempt did.
    notify();
    await vi.advanceTimersByTimeAsync(1_100);
    expect({
      reads,
      server: mocks.directPage.mock.calls.length,
    }).toEqual({ reads: 3, server: 1 });
    await vi.advanceTimersByTimeAsync(500);
    expect(query.data).toEqual(initialData);
  });

  it('stops reading when a read for a change fails on both paths and the query retries it', async () => {
    let failNextRange = false;
    let failNextServer = false;
    const { host, notify } = weekHost({
      readWeek: async () => {
        if (failNextRange) {
          failNextRange = false;
          failNextServer = true;
          throw new Error('temporary cache refusal');
        }
        await wait(1_300);
        return week([updatedOccurrence]);
      },
    });
    vi.mocked(host.calendarCommit).mockImplementation(async () => {
      failNextRange = true;
      return { kind: 'committed', revision: notify(), changed: [] };
    });
    const fetchChanges = vi.fn(async () => NO_CHANGES);
    behindController(host, fetchChanges);
    mocks.directPage.mockImplementation(async () => {
      if (failNextServer) {
        failNextServer = false;
        throw new TypeError('retryable server refusal');
      }
      await wait(50);
      return serverPage([updatedOccurrence]);
    });
    // The app's query client retries once, after TanStack's default delay.
    client.setDefaultOptions({
      queries: { retry: (failures) => failures < 1 },
    });

    const query = useWeek();
    await vi.advanceTimersByTimeAsync(1_550);
    expect({
      data: query.data,
      server: mocks.directPage.mock.calls.length,
      deltas: fetchChanges.mock.calls.length,
    }).toEqual({ data: updatedData, server: 2, deltas: 1 });

    await vi.advanceTimersByTimeAsync(10_000);
    expect({
      server: mocks.directPage.mock.calls.length,
      deltas: fetchChanges.mock.calls.length,
    }).toEqual({ server: 2, deltas: 1 });
  });

  it('reads a week the server answered from the cache once a delta catches the cache up', async () => {
    const { host } = weekHost({
      readWeek: async () => week([updatedOccurrence]),
    });
    const fetchChanges = vi.fn(async () => NO_CHANGES);
    const controller = behindController(host, fetchChanges);
    // A delta that fails leaves the first read to the server.
    fetchChanges.mockRejectedValueOnce(new Error('delta refused'));
    mocks.directPage.mockResolvedValue(serverPage([graphqlOccurrence()]));
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});

    try {
      const query = useWeek();
      await vi.advanceTimersByTimeAsync(600);
      expect(query.data).toEqual(initialData);
      expect(controller.caughtUp()).toBe(false);

      // A delta that read the server after that answer commits: whichever of
      // its notice and its end the page sees first, the cache now holds what
      // the week shows.
      await controller.runDelta();
      await vi.advanceTimersByTimeAsync(600);
      expect({
        caughtUp: controller.caughtUp(),
        direct: mocks.directPage.mock.calls.length,
        data: query.data,
      }).toEqual({ caughtUp: true, direct: 1, data: updatedData });
    } finally {
      warn.mockRestore();
    }
  });

  it('shows a rollback that lands while the week selects its events, after the delta used its retries', async () => {
    const kept = graphqlOccurrence({ id: 'event-1:kept' });
    // The server lists it as another occurrence of the event.
    const restored = graphqlOccurrence({
      id: 'event-1:restored',
      occurrenceKey: '2026-10-07T09:00:00+00:00',
    });
    let rolledBack = false;
    const selecting = deferred<void>();
    const { host, notify } = weekHost({
      // Another tab's delete of `restored` is pending until it rolls back.
      readWeek: async () =>
        rolledBack
          ? week([kept, restored])
          : week([kept], { optimistic: true }),
      records: [kept, restored],
      selecting: () => selecting.promise,
    });
    const controller = behindController(host, async () => {
      throw new Error('delta refused');
    });
    for (let run = 0; run <= MAX_DELTA_RETRIES; run += 1) {
      await expect(controller.runDelta()).rejects.toThrow('delta refused');
    }
    // The server never deleted the event.
    mocks.directPage.mockResolvedValue(serverPage([kept, restored]));

    try {
      const query = useWeek();
      await vi.advanceTimersByTimeAsync(1);
      expect(host.readRecordsByKeys).toHaveBeenCalledWith(
        expect.objectContaining({ keys: [recordKey(kept)] })
      );

      rolledBack = true;
      notify();
      selecting.resolve();
      await vi.advanceTimersByTimeAsync(600);
      expect(query.data?.items).toHaveLength(2);
    } finally {
      selecting.resolve();
    }
  });

  it('reads again on a change a cache answer that a failed write put back', async () => {
    const cached = graphqlOccurrence();
    const pending = graphqlOccurrence({
      overrideTitle: 'Pending edit from another tab',
    });
    let changed = false;
    const { host, notify } = weekHost({
      readWeek: async () =>
        week(changed ? [pending] : [cached], { optimistic: changed }),
      records: [cached],
    });
    vi.mocked(host.readRecordsByKeys).mockImplementation(async () => ({
      revision: parseCacheRevision(changed ? '2' : '1'),
      records: [
        { recordKey: recordKey(cached), record: changed ? pending : cached },
      ],
    }));
    const fetchChanges = vi.fn(async () => NO_CHANGES);
    const controller = behindController(host, fetchChanges);
    await controller.runDelta();
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});

    try {
      const query = useWeek();
      await vi.advanceTimersByTimeAsync(10);
      expect(query.data).toEqual(initialData);
      const rollback = snapshotOccurrenceViewports(client);

      // A write's refresh finds the cache behind, and the server answers.
      controller.noticeChange();
      fetchChanges.mockRejectedValueOnce(new Error('delta refused'));
      mocks.directPage.mockResolvedValue(serverPage([updatedOccurrence]));
      await client.invalidateQueries({ queryKey: weekKey() });
      await vi.advanceTimersByTimeAsync(1);
      expect(query.data).toEqual(updatedData);

      // The write fails, and its rollback puts back the cache's answer,
      // which a change in the cache reads again.
      rollback();
      await vi.advanceTimersByTimeAsync(1);
      expect(query.data).toEqual(initialData);
      changed = true;
      notify();
      await vi.advanceTimersByTimeAsync(600);
      expect({
        title: query.data?.items[0]?.event.title,
        direct: mocks.directPage.mock.calls.length,
      }).toEqual({ title: 'Pending edit from another tab', direct: 1 });
    } finally {
      warn.mockRestore();
    }
  });

  it('waits for the read of a week nothing shows, then marks the week to read when shown', async () => {
    const held = deferred<CalendarRangeCacheResult>();
    const { host, notify } = weekHost({ readWeek: () => held.promise });
    setActiveCalendarSyncController(caughtUpController(host));
    const [enabled, setEnabled] = createSignal(true);
    const invalidate = vi.spyOn(client, 'invalidateQueries');
    renderHook(() =>
      useCalendarOccurrencesQuery(
        () => ({ userId: 'user-1', range }),
        () => ({ enabled: enabled() })
      )
    );

    try {
      await vi.advanceTimersByTimeAsync(1);
      setEnabled(false);
      await vi.advanceTimersByTimeAsync(1);
      expect(client.getQueryState(weekKey())?.fetchStatus).toBe('fetching');

      // No invalidation reads a week nothing shows, so none joins its read.
      notify();
      await vi.advanceTimersByTimeAsync(600);
      expect(invalidate).not.toHaveBeenCalled();
      held.resolve(week([updatedOccurrence]));
      await vi.advanceTimersByTimeAsync(300);
      expect({
        invalidations: invalidate.mock.calls.length,
        reads: vi.mocked(host.calendarRange).mock.calls.length,
      }).toEqual({ invalidations: 1, reads: 1 });

      // That read may have read the week before the change.
      setEnabled(true);
      await vi.advanceTimersByTimeAsync(10);
      expect(host.calendarRange).toHaveBeenCalledTimes(2);
    } finally {
      held.resolve(week([]));
      invalidate.mockRestore();
    }
  });

  it.each([
    'in the same turn',
    'a microtask later',
    'once the refresh settled',
  ] as const)(
    'races the server when a week nothing showed is shown %s after a change',
    async (order) => {
      const { host, notify } = weekHost({
        readWeek: async () => {
          await wait(1_300);
          return week([graphqlOccurrence()]);
        },
      });
      setActiveCalendarSyncController(caughtUpController(host));
      mocks.directPage.mockResolvedValue(serverPage([updatedOccurrence]));
      const [enabled, setEnabled] = createSignal(false);
      const query = renderHook(() =>
        useCalendarOccurrencesQuery(
          () => ({ userId: 'user-1', range }),
          () => ({ enabled: enabled() })
        )
      );
      await vi.advanceTimersByTimeAsync(1);
      expect(host.calendarRange).not.toHaveBeenCalled();

      // The change reads nothing nothing shows, so the read that showing the
      // week starts is a first read, on the one-second race.
      notify();
      if (order === 'a microtask later') await Promise.resolve();
      if (order === 'once the refresh settled') {
        await vi.advanceTimersByTimeAsync(1);
      }
      setEnabled(true);
      await vi.advanceTimersByTimeAsync(1_100);
      expect({
        reads: vi.mocked(host.calendarRange).mock.calls.length,
        server: mocks.directPage.mock.calls.length,
        data: query.data,
      }).toEqual({ reads: 1, server: 1, data: updatedData });
      await vi.advanceTimersByTimeAsync(500);
    }
  );

  it('reads the week once more for every change that lands during one read', async () => {
    const first = deferred<CalendarRangeCacheResult>();
    let reads = 0;
    const { host, notify } = weekHost({
      readWeek: async () => {
        reads += 1;
        return reads === 1 ? first.promise : week([updatedOccurrence]);
      },
    });
    setActiveCalendarSyncController(caughtUpController(host));

    const query = useWeek();
    await vi.advanceTimersByTimeAsync(1);
    expect(reads).toBe(1);
    notify();
    notify();
    first.resolve(week([]));
    await vi.advanceTimersByTimeAsync(600);
    expect({ reads, items: query.data?.items.length }).toEqual({
      reads: 2,
      items: 1,
    });
  });

  it('reads the week again only once a hidden tab is shown', async () => {
    const first = deferred<CalendarRangeCacheResult>();
    let reads = 0;
    const { host, notify } = weekHost({
      readWeek: async () => {
        reads += 1;
        return reads === 1 ? first.promise : week([updatedOccurrence]);
      },
    });
    setActiveCalendarSyncController(caughtUpController(host));

    const query = useWeek();
    await vi.advanceTimersByTimeAsync(1);
    notify();
    setVisibility('hidden');
    first.resolve(week([]));
    await vi.advanceTimersByTimeAsync(600);
    expect(reads).toBe(1);

    setVisibility('visible');
    await vi.advanceTimersByTimeAsync(400);
    expect({ reads, data: query.data }).toEqual({
      reads: 2,
      data: updatedData,
    });
  });
});

// Each calendar commit reads every shown week again, every few seconds while a
// fresh cache backfills, and most of those reads find the week as it was.
describe('a read that finds the week unchanged', () => {
  it('wakes no reader, and a changed week still reaches them', async () => {
    let reads = 0;
    const { host, notify } = weekHost({
      readWeek: async () => {
        reads += 1;
        return week(reads < 3 ? [updatedOccurrence] : []);
      },
    });
    setActiveCalendarSyncController(caughtUpController(host));

    let wakes = 0;
    const query = renderHook(() => {
      const shown = useCalendarOccurrencesQuery(() => ({
        userId: 'user-1',
        range,
      }));
      createRenderEffect(() => {
        shown.data;
        wakes += 1;
      });
      return shown;
    });
    await vi.advanceTimersByTimeAsync(600);
    const held = query.data;
    const wakesBefore = wakes;

    notify();
    await vi.advanceTimersByTimeAsync(600);
    expect({ reads, same: query.data === held, wakes }).toEqual({
      reads: 2,
      same: true,
      wakes: wakesBefore,
    });

    notify();
    await vi.advanceTimersByTimeAsync(600);
    expect({ reads, items: query.data?.items.length, wakes }).toEqual({
      reads: 3,
      items: 0,
      wakes: wakesBefore + 1,
    });
  });

  it('keeps a week the server answers unchanged, and shows its new sync status', async () => {
    cacheHost = () => undefined;
    let page = serverPage([updatedOccurrence]);
    mocks.directPage.mockImplementation(async () => page);

    const query = useWeek();
    await vi.advanceTimersByTimeAsync(600);
    const held = query.data;

    const refetched = query.refetch();
    await vi.advanceTimersByTimeAsync(600);
    await refetched;
    expect({
      reads: mocks.directPage.mock.calls.length,
      same: query.data === held,
    }).toEqual({ reads: 2, same: true });

    page = graphqlOccurrencePage([updatedOccurrence], {
      syncStatus: 'SYNCING',
    });
    const refetchedAgain = query.refetch();
    await vi.advanceTimersByTimeAsync(600);
    await refetchedAgain;
    expect({
      reads: mocks.directPage.mock.calls.length,
      syncStatus: query.data?.syncStatus,
    }).toEqual({ reads: 3, syncStatus: 'syncing' });
  });
});

// Soup's backfill hydrates a page of documents every few seconds on a fresh
// cache; calendar records never arrive that way.
describe('a hydration', () => {
  it('leaves the week alone, and a commit after it still reads it', async () => {
    let reads = 0;
    const { host, notify, hydrate } = weekHost({
      readWeek: async () => {
        reads += 1;
        return week([updatedOccurrence]);
      },
    });
    setActiveCalendarSyncController(caughtUpController(host));

    const query = useWeek();
    await vi.advanceTimersByTimeAsync(600);
    expect({ reads, data: query.data }).toEqual({
      reads: 1,
      data: updatedData,
    });

    hydrate();
    await vi.advanceTimersByTimeAsync(600);
    expect(reads).toBe(1);

    notify();
    await vi.advanceTimersByTimeAsync(600);
    expect(reads).toBe(2);
  });

  it('leaves the calendar list alone, and a write after it still reads it', async () => {
    const { notify, hydrate } = weekHost({ readWeek: async () => week([]) });
    mocks.soupQuery.mockReturnValue({
      toPromise: async () => ({
        data: { user: { id: 'user-1', calendars: [] } },
      }),
    });

    const list = renderHook(() => useVisibleCalendarsQuery());
    await vi.advanceTimersByTimeAsync(600);
    expect({
      reads: mocks.soupQuery.mock.calls.length,
      data: list.data,
    }).toEqual({ reads: 1, data: [] });

    hydrate();
    await vi.advanceTimersByTimeAsync(600);
    expect(mocks.soupQuery).toHaveBeenCalledTimes(1);

    notify();
    await vi.advanceTimersByTimeAsync(600);
    expect(mocks.soupQuery).toHaveBeenCalledTimes(2);
  });
});
