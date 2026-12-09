import { fireAndForget } from '@core/util/fireAndForget';
import type { CacheHost, CalendarRangeCacheResult } from '@graphql-cache/index';
import { parseCacheRevision } from '@graphql-cache/protocol';
import { emailClient } from '@service-email/client';
import type { CalendarRangeInput } from '@service-storage/graphql/generated/graphql';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import { type Accessor, createRenderEffect, createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { resetQueryAccountSession } from '../../auth/account-scope';
import { useVisibleCalendarsQuery, type VisibleCalendar } from '../calendars';
import {
  CalendarMutationError,
  type QueuedCalendarDeleteAnswer,
} from '../graphql/mutations';
import { markCalendarCacheAnswered } from '../graphql/readiness';
import {
  type CalendarChangesPage,
  CalendarSyncController,
  MAX_DELTA_RETRIES,
  setActiveCalendarSyncController,
} from '../graphql/sync-controller';
import {
  attendee,
  graphqlEvent,
  graphqlOccurrence,
  graphqlOccurrencePage,
} from '../graphql/tests/fixtures';
import { calendarKeys } from '../keys';
import {
  useDeleteCalendarEventMutation,
  useRsvpCalendarEventMutation,
  useUpdateCalendarEventMutation,
} from '../mutations';
import { useCalendarOccurrencesQuery } from '../occurrences';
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
  answeringHost: undefined as object | undefined,
  executeDelete: vi.fn(),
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
  answeringGraphqlCalendarHost: () => mocks.answeringHost,
  markCalendarCacheUnsupported: vi.fn(),
}));
vi.mock('@service-email/client', () => ({
  emailClient: {
    listCalendars: vi.fn(),
    deleteCalendarEvent: vi.fn(),
    updateCalendarEvent: vi.fn(),
    rsvpCalendarEvent: vi.fn(),
  },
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
  executeGraphqlDelete: (...args: unknown[]) => mocks.executeDelete(...args),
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
  mocks.answeringHost = undefined;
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

describe('the calendar list', () => {
  const listed: VisibleCalendar = {
    id: 'calendar-1',
    emailLinkId: 'link-1',
    emailAddress: 'me@example.com',
    name: 'Work',
    provider: 'google',
    isPrimary: true,
    isWritable: true,
    isSubscription: false,
    defaultReminders: [],
    capabilities: {
      autoDecline: true,
      customRecurrence: true,
      emailReminders: true,
      guestPolicy: true,
      removeConference: true,
      resetRsvp: true,
    },
  };

  it('comes from the server when a cache that answered before holds its read', async () => {
    const { notify } = weekHost({ readWeek: async () => week([]) });
    mocks.soupQuery.mockReturnValue({ toPromise: () => new Promise(() => {}) });
    vi.mocked(emailClient.listCalendars).mockResolvedValue(
      ok({ calendars: [listed] })
    );

    const list = renderHook(() => useVisibleCalendarsQuery());
    await vi.advanceTimersByTimeAsync(999);
    expect(list.isPending).toBe(true);
    await vi.advanceTimersByTimeAsync(1);
    expect(list.data).toEqual([listed]);

    // A change rereads the list it shows from the cache alone.
    notify();
    await vi.advanceTimersByTimeAsync(2_000);
    expect({
      cacheReads: mocks.soupQuery.mock.calls.length,
      serverReads: vi.mocked(emailClient.listCalendars).mock.calls.length,
      data: list.data,
    }).toEqual({ cacheReads: 2, serverReads: 1, data: [listed] });
  });

  it('takes the cache’s late answer when it comes before the server’s', async () => {
    weekHost({ readWeek: async () => week([]) });
    const cached = deferred<{
      data: { user: { id: string; calendars: [] } };
    }>();
    mocks.soupQuery.mockReturnValue({ toPromise: () => cached.promise });
    vi.mocked(emailClient.listCalendars).mockReturnValue(new Promise(() => {}));

    const list = renderHook(() => useVisibleCalendarsQuery());
    await vi.advanceTimersByTimeAsync(1_000);
    expect(emailClient.listCalendars).toHaveBeenCalledOnce();
    expect(list.isPending).toBe(true);

    cached.resolve({ data: { user: { id: 'user-1', calendars: [] } } });
    await vi.advanceTimersByTimeAsync(1);
    expect(list.data).toEqual([]);
  });

  it('waits for a cache that answered before when the server’s read fails', async () => {
    weekHost({ readWeek: async () => week([]) });
    const cached = deferred<{
      data: { user: { id: string; calendars: [] } };
    }>();
    mocks.soupQuery.mockReturnValue({ toPromise: () => cached.promise });
    vi.mocked(emailClient.listCalendars).mockResolvedValue(
      err([{ code: 'NETWORK_ERROR', message: 'offline' }])
    );

    const list = renderHook(() => useVisibleCalendarsQuery());
    await vi.advanceTimersByTimeAsync(2_000);
    expect({ pending: list.isPending, failed: list.isError }).toEqual({
      pending: true,
      failed: false,
    });

    cached.resolve({ data: { user: { id: 'user-1', calendars: [] } } });
    await vi.advanceTimersByTimeAsync(1);
    expect(list.data).toEqual([]);
  });
});

describe('a change in the cache while an answer to an invite is out', () => {
  /** An occurrence of `eventId` where the viewer has answered `response`. */
  const answered = (
    response: Parameters<typeof attendee>[1],
    eventId = 'event-1',
    startsAt = '2026-10-06T09:00:00+00:00'
  ): Occurrence =>
    graphqlOccurrence({
      id: `${eventId}:${startsAt}`,
      eventId,
      occurrenceKey: startsAt,
      event: graphqlEvent({
        id: eventId,
        attendees: [attendee('me@example.com', response)],
      }),
    });

  const providers: { resolve: (value: unknown) => void }[] = [];

  afterEach(async () => {
    for (const provider of providers.splice(0)) provider.resolve(ok({}));
    await vi.advanceTimersByTimeAsync(600);
  });

  /**
   * The week on screen, reading what `records` holds, and the answer. While
   * `reads.slow` holds a promise, reads wait for it before they answer.
   */
  async function answeringWeek(records: Occurrence[]) {
    const reads: { slow?: Promise<void> } = {};
    const { host, notify } = weekHost({
      readWeek: async () => {
        await reads.slow;
        return week(records);
      },
      records,
    });
    const controller = behindController(host, async () => NO_CHANGES);
    await controller.runDelta();
    const { query, answer } = renderHook(() => ({
      query: useCalendarOccurrencesQuery(() => ({ userId: 'user-1', range })),
      answer: useRsvpCalendarEventMutation(),
    }));
    await vi.advanceTimersByTimeAsync(10);
    const shown = (occurrenceKey = '2026-10-06T09:00:00+00:00') =>
      query.data?.items
        .find((item) => item.occurrence.occurrenceKey === occurrenceKey)
        ?.event.attendees.find((a) => a.isSelf)?.responseStatus;
    expect(shown()).toBe('needs_action');
    const readAgain = async () => {
      notify();
      await vi.advanceTimersByTimeAsync(600);
    };
    return { answer, shown, readAgain, reads };
  }

  function answerProviderWith() {
    const provider = deferred<unknown>();
    providers.push(provider);
    vi.mocked(emailClient.rsvpCalendarEvent).mockReturnValueOnce(
      provider.promise as ReturnType<typeof emailClient.rsvpCalendarEvent>
    );
    return provider;
  }

  it('keeps the new answer from the press on', async () => {
    const records = [answered('NEEDS_ACTION')];
    const invite = await answeringWeek(records);
    const provider = answerProviderWith();
    invite.answer.mutate({ eventId: 'event-1', response: 'accepted' });
    await vi.advanceTimersByTimeAsync(10);
    expect(invite.shown()).toBe('accepted');

    // A change lands in the cache before the answer does.
    await invite.readAgain();
    expect(invite.shown()).toBe('accepted');

    records[0] = answered('ACCEPTED');
    provider.resolve(ok({}));
    await vi.advanceTimersByTimeAsync(600);
    expect(invite.shown()).toBe('accepted');
  });

  it('shows the old answer again when the answer fails', async () => {
    const invite = await answeringWeek([
      answered('NEEDS_ACTION'),
      answered('NEEDS_ACTION', 'event-2'),
    ]);
    const provider = answerProviderWith();
    // Another answer still out keeps this one's settling from reading again.
    answerProviderWith();
    invite.answer.mutate({ eventId: 'event-1', response: 'accepted' });
    invite.answer.mutate({ eventId: 'event-2', response: 'accepted' });
    await vi.advanceTimersByTimeAsync(10);
    // A read that a change in the cache starts is still out when it fails.
    const slow = deferred<void>();
    invite.reads.slow = slow.promise;
    await invite.readAgain();
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});

    try {
      provider.resolve(
        err([{ code: 'HTTP_ERROR' as const, message: 'provider says no' }])
      );
      await vi.advanceTimersByTimeAsync(10);
      expect(invite.shown()).toBe('needs_action');

      invite.reads.slow = undefined;
      slow.resolve();
      await vi.advanceTimersByTimeAsync(600);
      expect(invite.shown()).toBe('needs_action');
    } finally {
      warn.mockRestore();
    }
  });

  it('keeps a newer answer over an older one still out', async () => {
    const records = [answered('NEEDS_ACTION')];
    const invite = await answeringWeek(records);
    const first = answerProviderWith();
    const second = answerProviderWith();
    invite.answer.mutate({ eventId: 'event-1', response: 'accepted' });
    await vi.advanceTimersByTimeAsync(10);
    invite.answer.mutate({ eventId: 'event-1', response: 'declined' });
    await vi.advanceTimersByTimeAsync(10);
    expect(invite.shown()).toBe('declined');

    // The newer answer is in before the older one is answered.
    records[0] = answered('DECLINED');
    second.resolve(ok({}));
    await vi.advanceTimersByTimeAsync(10);
    await invite.readAgain();
    expect(invite.shown()).toBe('declined');

    first.resolve(ok({}));
    await vi.advanceTimersByTimeAsync(600);
    expect(invite.shown()).toBe('declined');
  });

  it('keeps an older answer still out when a newer one fails', async () => {
    const invite = await answeringWeek([answered('NEEDS_ACTION')]);
    answerProviderWith();
    const second = answerProviderWith();
    invite.answer.mutate({ eventId: 'event-1', response: 'accepted' });
    await vi.advanceTimersByTimeAsync(10);
    invite.answer.mutate({ eventId: 'event-1', response: 'declined' });
    await vi.advanceTimersByTimeAsync(10);
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});

    try {
      second.resolve(
        err([{ code: 'HTTP_ERROR' as const, message: 'provider says no' }])
      );
      await vi.advanceTimersByTimeAsync(10);
      expect(invite.shown()).toBe('accepted');

      // A change lands in the cache before the older answer does.
      await invite.readAgain();
      expect(invite.shown()).toBe('accepted');
    } finally {
      warn.mockRestore();
    }
  });

  it('keeps an older answer still out when every newer one fails', async () => {
    const invite = await answeringWeek([answered('NEEDS_ACTION')]);
    answerProviderWith();
    const second = answerProviderWith();
    const third = answerProviderWith();
    invite.answer.mutate({ eventId: 'event-1', response: 'accepted' });
    await vi.advanceTimersByTimeAsync(10);
    invite.answer.mutate({ eventId: 'event-1', response: 'declined' });
    await vi.advanceTimersByTimeAsync(10);
    invite.answer.mutate({ eventId: 'event-1', response: 'tentative' });
    await vi.advanceTimersByTimeAsync(10);
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});

    try {
      const refused = err([
        { code: 'HTTP_ERROR' as const, message: 'provider says no' },
      ]);
      second.resolve(refused);
      await vi.advanceTimersByTimeAsync(10);
      third.resolve(refused);
      await vi.advanceTimersByTimeAsync(10);

      await invite.readAgain();
      expect(invite.shown()).toBe('accepted');
    } finally {
      warn.mockRestore();
    }
  });

  it('answers an occurrence the week gains while a series answer is out', async () => {
    const records = [answered('NEEDS_ACTION')];
    const invite = await answeringWeek(records);
    answerProviderWith();
    invite.answer.mutate({ eventId: 'event-1', response: 'accepted' });
    await vi.advanceTimersByTimeAsync(10);

    const later = answered(
      'NEEDS_ACTION',
      'event-1',
      '2026-10-07T09:00:00+00:00'
    );
    records.push(later);
    await invite.readAgain();
    expect(invite.shown(later.occurrenceKey)).toBe('accepted');
  });
});

describe('a change in the cache while a delete is out', () => {
  /** The week on screen, reading what `records` holds, and the delete. */
  async function deletingWeek(records: Occurrence[]) {
    const { host, notify } = weekHost({
      readWeek: async () => week(records),
      records,
    });
    const controller = behindController(host, async () => NO_CHANGES);
    await controller.runDelta();
    const { query, remove } = renderHook(() => ({
      query: useCalendarOccurrencesQuery(() => ({ userId: 'user-1', range })),
      remove: useDeleteCalendarEventMutation(),
    }));
    await vi.advanceTimersByTimeAsync(10);
    expect(query.data?.items).toHaveLength(1);
    const readAgain = async () => {
      notify();
      await vi.advanceTimersByTimeAsync(600);
    };
    return { query, remove, readAgain };
  }

  /** Deletes the week's one occurrence of the series. */
  async function deleteOccurrence(
    event: Occurrence,
    { query, remove }: Awaited<ReturnType<typeof deletingWeek>>
  ) {
    remove.mutate({
      eventId: event.eventId,
      scope: 'this_event',
      recurrenceId: event.occurrenceKey,
      occurrenceKey: query.data?.items[0]?.occurrence.occurrenceKey,
    });
    await vi.advanceTimersByTimeAsync(10);
    expect(query.data?.items).toHaveLength(0);
  }

  const providers: { resolve: (value: unknown) => void }[] = [];

  afterEach(async () => {
    for (const provider of providers.splice(0)) provider.resolve(ok({}));
    await vi.advanceTimersByTimeAsync(600);
  });

  function answerProviderWith() {
    const provider = deferred<unknown>();
    providers.push(provider);
    vi.mocked(emailClient.deleteCalendarEvent).mockReturnValue(
      provider.promise as ReturnType<typeof emailClient.deleteCalendarEvent>
    );
    return provider;
  }

  it('keeps the event off the week from the delete on', async () => {
    const event = graphqlOccurrence();
    const records = [event];
    const provider = answerProviderWith();
    const shown = await deletingWeek(records);
    await deleteOccurrence(event, shown);
    const patched = shown.query.data;

    // A change lands in the cache before the delete does.
    await shown.readAgain();
    expect(shown.query.data).toBe(patched);

    records.length = 0;
    provider.resolve(ok({}));
    await vi.advanceTimersByTimeAsync(600);
    expect(shown.query.data?.items).toHaveLength(0);

    // Answered, the delete no longer decides what the week shows.
    records.push(event);
    await shown.readAgain();
    expect(shown.query.data?.items).toHaveLength(1);
  });

  it('brings the event back when the delete fails', async () => {
    const event = graphqlOccurrence();
    const provider = answerProviderWith();
    const shown = await deletingWeek([event]);
    await deleteOccurrence(event, shown);
    await shown.readAgain();
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});

    try {
      provider.resolve(
        err([{ code: 'HTTP_ERROR' as const, message: 'provider says no' }])
      );
      await vi.advanceTimersByTimeAsync(600);
      expect(shown.query.data?.items.map((item) => item.event.id)).toEqual([
        'event-1',
      ]);
    } finally {
      warn.mockRestore();
    }
  });

  it('keeps the event under its other calendar while one copy is deleted', async () => {
    const event = graphqlOccurrence();
    const records = [event];
    const provider = answerProviderWith();
    const shown = await deletingWeek(records);
    const calendars = () =>
      shown.query.data?.items.map((item) =>
        item.event.sources?.map((copy) => copy.calendarId)
      );

    shown.remove.mutate({
      eventId: event.eventId,
      calendarId: 'calendar-1',
      scope: 'all',
    });
    await vi.advanceTimersByTimeAsync(10);
    expect(calendars()).toEqual([['calendar-2']]);

    // The cache takes the delete before the server answers it.
    records[0] = graphqlOccurrence({
      event: {
        ...event.event,
        calendarId: 'calendar-2',
        sources: event.event.sources.slice(1),
      },
    });
    await shown.readAgain();
    expect(calendars()).toEqual([['calendar-2']]);

    provider.resolve(ok({}));
    await vi.advanceTimersByTimeAsync(600);
    expect(calendars()).toEqual([['calendar-2']]);
  });

  /**
   * A delete the queue holds, on a week whose reads answer without it, as the
   * server does when it wins the race with a slow cache read.
   */
  async function queuedDelete() {
    const event = graphqlOccurrence();
    const answer = deferred<QueuedCalendarDeleteAnswer>();
    mocks.answeringHost = {};
    mocks.executeDelete.mockResolvedValue({
      kind: 'queued',
      mutationUuid: 'mutation-1',
      answer: answer.promise,
    });
    const shown = await deletingWeek([event]);
    await deleteOccurrence(event, shown);
    await vi.advanceTimersByTimeAsync(600);
    await shown.readAgain();
    expect(shown.query.data?.items).toHaveLength(0);
    return { ...shown, answer };
  }

  it('keeps a queued delete off the week until the server answers it', async () => {
    const { query, answer, readAgain } = await queuedDelete();

    answer.resolve({ kind: 'committed' });
    await vi.advanceTimersByTimeAsync(10);
    await readAgain();
    expect(query.data?.items).toHaveLength(1);
  });

  it('brings the event back when the server refuses a queued delete', async () => {
    const { query, answer } = await queuedDelete();

    answer.resolve({
      kind: 'refused',
      error: new CalendarMutationError('read only', 'read_only', false),
    });
    await vi.advanceTimersByTimeAsync(600);
    expect(query.data?.items.map((item) => item.event.id)).toEqual(['event-1']);
  });

  it('keeps an edit on the copy it was made to', async () => {
    const event = graphqlOccurrence();
    const records = [event];
    const { host, notify } = weekHost({
      readWeek: async () => week(records),
      records,
    });
    const controller = behindController(host, async () => NO_CHANGES);
    await controller.runDelta();
    const provider = deferred<unknown>();
    vi.mocked(emailClient.updateCalendarEvent).mockReturnValue(
      provider.promise as ReturnType<typeof emailClient.updateCalendarEvent>
    );
    const { query, update } = renderHook(() => ({
      query: useCalendarOccurrencesQuery(() => ({ userId: 'user-1', range })),
      update: useUpdateCalendarEventMutation(),
    }));
    await vi.advanceTimersByTimeAsync(10);
    const titles = () =>
      query.data?.items.map((item) =>
        item.event.sources?.map((copy) => copy.title)
      );

    update.mutate({ eventId: event.eventId, patch: { title: 'Renamed' } });
    await vi.advanceTimersByTimeAsync(10);
    expect(titles()).toEqual([['Renamed', 'Team standup']]);

    // The edited copy leaves the calendar while the edit is out.
    records[0] = graphqlOccurrence({
      event: {
        ...event.event,
        calendarId: 'calendar-2',
        title: 'Team standup',
        sources: event.event.sources.slice(1),
      },
    });
    notify();
    await vi.advanceTimersByTimeAsync(600);
    expect(titles()).toEqual([['Team standup']]);
    expect(query.data?.items[0]?.event.title).toBe('Team standup');

    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    try {
      provider.resolve(
        err([{ code: 'HTTP_ERROR' as const, message: 'provider says no' }])
      );
      await vi.advanceTimersByTimeAsync(600);
    } finally {
      warn.mockRestore();
    }
  });

  /**
   * The week holding `records`, an edit, a delete and an answer; every list of
   * event ids the week has shown, every answer it has shown on event-2, and
   * every title and list of calendar copies it has shown on event-1; and
   * `hold`, which holds the week's reads until the function it returns.
   */
  async function changingWeek(records: Occurrence[]) {
    const gates: { reads?: Promise<void> } = {};
    const { host, notify } = weekHost({
      readWeek: async () => {
        await gates.reads;
        return week(records);
      },
      records,
    });
    mocks.directPage.mockImplementation(async () => {
      await gates.reads;
      return serverPage(records);
    });
    const controller = behindController(host, async () => NO_CHANGES);
    await controller.runDelta();
    const shown: string[][] = [];
    const answers: (string | undefined)[] = [];
    const titles: (string | undefined)[] = [];
    const copies: (string[] | undefined)[] = [];
    const changes = renderHook(() => {
      const query = useCalendarOccurrencesQuery(() => ({
        userId: 'user-1',
        range,
      }));
      createRenderEffect(() => {
        const items = query.data?.items;
        if (!items) return;
        shown.push(items.map((item) => item.event.id));
        answers.push(
          items
            .find((item) => item.event.id === 'event-2')
            ?.event.attendees.find((a) => a.isSelf)?.responseStatus
        );
        const first = items.find((item) => item.event.id === 'event-1');
        titles.push(first?.event.title);
        copies.push(first?.event.sources?.map((copy) => copy.calendarId));
      });
      return {
        update: useUpdateCalendarEventMutation(),
        remove: useDeleteCalendarEventMutation(),
        answer: useRsvpCalendarEventMutation(),
      };
    });
    await vi.advanceTimersByTimeAsync(10);
    expect(shown.at(-1)).toEqual(records.map((record) => record.eventId));
    const readAgain = async () => {
      notify();
      await vi.advanceTimersByTimeAsync(600);
    };
    const hold = (gate: keyof typeof gates) => {
      const held = deferred<void>();
      gates[gate] = held.promise;
      return async () => {
        gates[gate] = undefined;
        held.resolve();
        await vi.advanceTimersByTimeAsync(600);
      };
    };
    return { ...changes, shown, answers, titles, copies, readAgain, hold };
  }

  const secondEvent = () => {
    const first = graphqlOccurrence();
    return graphqlOccurrence({
      id: 'event-2:2026-10-06T09:00:00+00:00',
      eventId: 'event-2',
      event: { ...first.event, id: 'event-2' },
    });
  };

  function editProviderWith() {
    const provider = deferred<unknown>();
    providers.push(provider);
    vi.mocked(emailClient.updateCalendarEvent).mockReturnValueOnce(
      provider.promise as ReturnType<typeof emailClient.updateCalendarEvent>
    );
    return provider;
  }

  async function failEdit(
    provider: { resolve: (value: unknown) => void },
    wait = 600
  ) {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    try {
      provider.resolve(
        err([{ code: 'HTTP_ERROR' as const, message: 'provider says no' }])
      );
      await vi.advanceTimersByTimeAsync(wait);
    } finally {
      warn.mockRestore();
    }
  }

  it('keeps a later delete when an earlier edit fails', async () => {
    const records = [graphqlOccurrence(), secondEvent()];
    const edit = editProviderWith();
    const deletion = answerProviderWith();
    const week = await changingWeek(records);
    week.update.mutate({ eventId: 'event-1', patch: { title: 'Renamed' } });
    await vi.advanceTimersByTimeAsync(10);
    week.remove.mutate({
      eventId: 'event-2',
      scope: 'this_event',
      recurrenceId: records[1]?.occurrenceKey,
      occurrenceKey: records[1]?.occurrenceKey,
    });
    await vi.advanceTimersByTimeAsync(10);
    const deleted = week.shown.length;
    expect(week.shown.at(-1)).toEqual(['event-1']);

    await failEdit(edit);
    expect(week.shown.slice(deleted)).not.toContainEqual(
      expect.arrayContaining(['event-2'])
    );
    expect(week.shown.at(-1)).toEqual(['event-1']);

    records.splice(1, 1);
    deletion.resolve(ok({}));
    await vi.advanceTimersByTimeAsync(600);
    expect(week.shown.slice(deleted)).not.toContainEqual(
      expect.arrayContaining(['event-2'])
    );
  });

  it('keeps a later answer to an invite when an earlier edit fails', async () => {
    const records = [graphqlOccurrence(), secondEvent()];
    const edit = editProviderWith();
    const answer = deferred<unknown>();
    providers.push(answer);
    vi.mocked(emailClient.rsvpCalendarEvent).mockReturnValueOnce(
      answer.promise as ReturnType<typeof emailClient.rsvpCalendarEvent>
    );
    const week = await changingWeek(records);
    week.update.mutate({ eventId: 'event-1', patch: { title: 'Renamed' } });
    await vi.advanceTimersByTimeAsync(10);
    week.answer.mutate({ eventId: 'event-2', response: 'accepted' });
    await vi.advanceTimersByTimeAsync(10);
    const answered = week.answers.length;
    expect(week.answers.at(-1)).toBe('accepted');

    await failEdit(edit);
    expect(week.answers.slice(answered)).not.toContain('needs_action');
    expect(week.answers.at(-1)).toBe('accepted');
  });

  /** Deletes the week's one occurrence of `event`. */
  const deleteOccurrenceOf = (
    week: Awaited<ReturnType<typeof changingWeek>>,
    event: Occurrence
  ) =>
    week.remove.mutate({
      eventId: event.eventId,
      scope: 'this_event',
      recurrenceId: event.occurrenceKey,
      occurrenceKey: event.occurrenceKey,
    });

  it('keeps an earlier change undone when a later one fails', async () => {
    const records = [graphqlOccurrence(), secondEvent()];
    const edit = editProviderWith();
    const deletion = answerProviderWith();
    const week = await changingWeek(records);
    const title = week.titles.at(-1);
    week.update.mutate({ eventId: 'event-1', patch: { title: 'Renamed' } });
    await vi.advanceTimersByTimeAsync(10);
    deleteOccurrenceOf(week, secondEvent());
    await vi.advanceTimersByTimeAsync(10);
    expect(week.titles.at(-1)).toBe('Renamed');

    await failEdit(edit);
    const undone = week.titles.length;
    expect(week.titles.at(-1)).toBe(title);

    // The delete fails before the week reads again.
    const readsBack = week.hold('reads');
    await failEdit(deletion, 10);
    expect(week.shown.at(-1)).toEqual(['event-1', 'event-2']);
    expect(week.titles.at(-1)).toBe(title);
    await readsBack();
    expect(week.titles.slice(undone)).not.toContain('Renamed');
    expect(week.shown.at(-1)).toEqual(['event-1', 'event-2']);
  });

  it('keeps a second edit undone when both edits of an event fail', async () => {
    const first = editProviderWith();
    const second = editProviderWith();
    const week = await changingWeek([graphqlOccurrence()]);
    const title = week.titles.at(-1);
    week.update.mutate({ eventId: 'event-1', patch: { title: 'Renamed' } });
    await vi.advanceTimersByTimeAsync(10);
    week.update.mutate({
      eventId: 'event-1',
      patch: { title: 'Renamed again' },
    });
    await vi.advanceTimersByTimeAsync(10);

    await failEdit(first);
    expect(week.titles.at(-1)).toBe('Renamed again');
    const readsBack = week.hold('reads');
    await failEdit(second, 10);
    expect(week.titles.at(-1)).toBe(title);
    await readsBack();
    expect(week.titles.at(-1)).toBe(title);
  });

  it('keeps a copy a later change removed when an earlier edit fails after it is done', async () => {
    const original = graphqlOccurrence();
    const records = [original];
    const edit = editProviderWith();
    const removal = answerProviderWith();
    const week = await changingWeek(records);
    const title = week.titles.at(-1);
    week.update.mutate({ eventId: 'event-1', patch: { title: 'Renamed' } });
    await vi.advanceTimersByTimeAsync(10);
    week.remove.mutate({ eventId: 'event-1', calendarId: 'calendar-2' });
    await vi.advanceTimersByTimeAsync(10);
    expect(week.copies.at(-1)).toEqual(['calendar-1']);

    records[0] = graphqlOccurrence({
      event: { ...original.event, sources: original.event.sources.slice(0, 1) },
    });
    removal.resolve(ok({}));
    await vi.advanceTimersByTimeAsync(600);
    const readsBack = week.hold('reads');
    await failEdit(edit, 10);
    expect(week.copies.at(-1)).toEqual(['calendar-1']);
    expect(week.titles.at(-1)).toBe(title);
    await readsBack();
    expect(week.copies.at(-1)).toEqual(['calendar-1']);
  });

  it('keeps a done change between two failed edits of an event', async () => {
    const original = graphqlOccurrence();
    const records = [original];
    const first = editProviderWith();
    const removal = answerProviderWith();
    const last = editProviderWith();
    const week = await changingWeek(records);
    const title = week.titles.at(-1);
    week.update.mutate({ eventId: 'event-1', patch: { title: 'Renamed' } });
    await vi.advanceTimersByTimeAsync(10);
    week.remove.mutate({ eventId: 'event-1', calendarId: 'calendar-2' });
    await vi.advanceTimersByTimeAsync(10);
    week.update.mutate({
      eventId: 'event-1',
      patch: { title: 'Renamed again' },
    });
    await vi.advanceTimersByTimeAsync(10);

    records[0] = graphqlOccurrence({
      event: { ...original.event, sources: original.event.sources.slice(0, 1) },
    });
    removal.resolve(ok({}));
    await vi.advanceTimersByTimeAsync(600);
    await failEdit(first);
    expect(week.copies.at(-1)).toEqual(['calendar-1']);
    expect(week.titles.at(-1)).toBe('Renamed again');

    const readsBack = week.hold('reads');
    await failEdit(last, 10);
    expect(week.copies.at(-1)).toEqual(['calendar-1']);
    expect(week.titles.at(-1)).toBe(title);
    await readsBack();
  });

  it('keeps a refused copy removal undone when a later edit fails', async () => {
    const records = [graphqlOccurrence()];
    const edit = editProviderWith();
    const answer = deferred<QueuedCalendarDeleteAnswer>();
    mocks.answeringHost = {};
    mocks.executeDelete.mockResolvedValue({
      kind: 'queued',
      mutationUuid: 'mutation-1',
      answer: answer.promise,
    });
    const week = await changingWeek(records);
    week.remove.mutate({ eventId: 'event-1', calendarId: 'calendar-2' });
    await vi.advanceTimersByTimeAsync(10);
    mocks.answeringHost = undefined;
    week.update.mutate({ eventId: 'event-1', patch: { title: 'Renamed' } });
    await vi.advanceTimersByTimeAsync(10);
    expect(week.copies.at(-1)).toEqual(['calendar-1']);

    answer.resolve({
      kind: 'refused',
      error: new CalendarMutationError('read only', 'read_only', false),
    });
    await vi.advanceTimersByTimeAsync(10);
    await week.readAgain();
    expect(week.copies.at(-1)).toEqual(['calendar-1', 'calendar-2']);

    const readsBack = week.hold('reads');
    await failEdit(edit, 10);
    expect(week.copies.at(-1)).toEqual(['calendar-1', 'calendar-2']);
    await readsBack();
    expect(week.copies.at(-1)).toEqual(['calendar-1', 'calendar-2']);
  });

  it('keeps an event that arrives while an edit is out when the edit fails', async () => {
    const records = [graphqlOccurrence()];
    const edit = editProviderWith();
    const week = await changingWeek(records);
    const title = week.titles.at(-1);
    week.update.mutate({ eventId: 'event-1', patch: { title: 'Renamed' } });
    await vi.advanceTimersByTimeAsync(10);

    // Another device adds an event, and the cache tells the week.
    records.push(secondEvent());
    await week.readAgain();
    expect(week.shown.at(-1)).toEqual(['event-1', 'event-2']);

    const readsBack = week.hold('reads');
    await failEdit(edit, 10);
    expect(week.shown.at(-1)).toEqual(['event-1', 'event-2']);
    expect(week.titles.at(-1)).toBe(title);
    await readsBack();
    expect(week.shown.at(-1)).toEqual(['event-1', 'event-2']);
  });

  it('shows a moved event once when an edit of it fails', async () => {
    const original = graphqlOccurrence();
    const records = [original];
    const edit = editProviderWith();
    const week = await changingWeek(records);
    const title = week.titles.at(-1);
    week.update.mutate({ eventId: 'event-1', patch: { title: 'Renamed' } });
    await vi.advanceTimersByTimeAsync(10);

    // Another device moves the event, which comes back under its new start.
    records[0] = graphqlOccurrence({
      id: 'event-1:2026-10-06T11:00:00+00:00',
      occurrenceKey: '2026-10-06T11:00:00+00:00',
      time: {
        __typename: 'GraphqlTimedEventTime',
        startsAt: '2026-10-06T11:00:00+00:00',
        endsAt: '2026-10-06T11:30:00+00:00',
        timeZone: null,
      },
    });
    await week.readAgain();
    const moved = week.shown.length;
    expect(week.titles.at(-1)).toBe('Renamed');

    // The edit fails before the week reads again.
    const readsBack = week.hold('reads');
    await failEdit(edit, 10);
    expect(week.shown.at(-1)).toEqual(['event-1']);
    await readsBack();
    expect(week.shown.slice(moved)).not.toContainEqual(['event-1', 'event-1']);
    expect(week.titles.at(-1)).toBe(title);
  });

  it('keeps a later delete that is done when an earlier edit fails', async () => {
    const records = [graphqlOccurrence(), secondEvent()];
    const edit = editProviderWith();
    const deletion = answerProviderWith();
    const week = await changingWeek(records);
    week.update.mutate({ eventId: 'event-1', patch: { title: 'Renamed' } });
    await vi.advanceTimersByTimeAsync(10);
    week.remove.mutate({
      eventId: 'event-2',
      scope: 'this_event',
      recurrenceId: records[1]?.occurrenceKey,
      occurrenceKey: records[1]?.occurrenceKey,
    });
    await vi.advanceTimersByTimeAsync(10);
    const deleted = week.shown.length;
    expect(week.shown.at(-1)).toEqual(['event-1']);

    records.splice(1, 1);
    deletion.resolve(ok({}));
    await vi.advanceTimersByTimeAsync(600);
    await failEdit(edit);
    expect(week.shown.slice(deleted)).not.toContainEqual(
      expect.arrayContaining(['event-2'])
    );
    expect(week.shown.at(-1)).toEqual(['event-1']);
  });

  // Last: a new sign-in stays in effect for the rest of the file.
  it('stops holding a queued delete once someone signs in again', async () => {
    const { query, readAgain } = await queuedDelete();

    fireAndForget(resetQueryAccountSession(), 'test');
    await readAgain();
    expect(query.data?.items).toHaveLength(1);
  });
});
