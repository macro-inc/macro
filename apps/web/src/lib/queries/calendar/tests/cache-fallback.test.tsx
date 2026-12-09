import type {
  CacheHost,
  CalendarCommitArgs,
  CalendarRangeCacheResult,
} from '@graphql-cache/index';
import { OWNER_HANDOFF_BLOCKED_ERROR_CODE } from '@graphql-cache/protocol';
import { Telemetry } from '@macro-inc/observability';
import type { CalendarRangeInput } from '@service-storage/graphql/generated/graphql';
import { until } from '@solid-primitives/promise';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { CombinedError } from '@urql/core';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { currentQueryAccount } from '../../auth/account-scope';
import { authKeys } from '../../auth/keys';
import {
  CACHE_READ_DEADLINE_MS,
  cacheReadSummary,
  DIRECT_READ_DEADLINE_MS,
} from '../../cache-read';
import { mapCalendarOccurrence } from '../graphql/map';
import {
  calendarCacheServed,
  calendarDirectAnswers,
  markCalendarCacheAnswered,
} from '../graphql/readiness';
import {
  type CalendarChangesPage,
  CalendarSyncController,
  DELTA_RETRY_BASE_MS,
  MAX_DELTA_RETRIES,
  setActiveCalendarSyncController,
} from '../graphql/sync-controller';
import { fakeCalendarCache } from '../graphql/tests/fake-calendar-cache';
import {
  graphqlEvent,
  graphqlOccurrence,
  graphqlOccurrencePage,
} from '../graphql/tests/fixtures';
import { calendarKeys } from '../keys';
import {
  holdShownEvent,
  invalidateCalendarOccurrences,
  landShownEvent,
  patchOccurrenceViewports,
  showCreatedOccurrence,
  useCalendarOccurrencesQuery,
} from '../occurrences';

const mocks = vi.hoisted(() => ({
  directPage: vi.fn(),
  graphqlQuery: vi.fn(),
}));

let cacheHost: CacheHost | undefined;
let client: QueryClient;
let dispose: (() => void) | undefined;

vi.mock('../graphql/flag', () => ({
  useGraphqlCalendarHost: () => () => cacheHost,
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
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: () => ({ query: mocks.graphqlQuery }),
}));
vi.mock('../../client', () => ({
  get queryClient() {
    return client;
  },
}));

const week = {
  start: '2026-10-05T00:00:00.000Z',
  end: '2026-10-12T00:00:00.000Z',
  startDate: '2026-10-05',
  endDate: '2026-10-12',
};
const nextWeek = {
  start: '2026-10-12T00:00:00.000Z',
  end: '2026-10-19T00:00:00.000Z',
  startDate: '2026-10-12',
  endDate: '2026-10-19',
};
const restData = {
  items: [
    mapCalendarOccurrence(graphqlOccurrence({ overrideTitle: 'Server' })),
  ],
  syncStatus: 'ready' as const,
};
const restPage = () =>
  graphqlOccurrencePage([graphqlOccurrence({ overrideTitle: 'Server' })]);

function handoffBlocked() {
  return Object.assign(
    new Error('cache reads unavailable after owner handoff timeout'),
    { errorCode: OWNER_HANDOFF_BLOCKED_ERROR_CODE }
  );
}

/** A host that answered a calendar read earlier in this tab. */
function answeredHost(
  calendarRange: () => Promise<CalendarRangeCacheResult>
): CacheHost {
  const host = {
    calendarRange: vi.fn(calendarRange),
    calendarCommit: vi.fn(),
    onCacheChanged: () => () => {},
    readRecordsByKeys: vi.fn(async () => ({ revision: '1', records: [] })),
  } as unknown as CacheHost;
  markCalendarCacheAnswered(host);
  return host;
}

function renderWeek() {
  let query!: ReturnType<typeof useCalendarOccurrencesQuery>;
  const Harness = () => {
    query = useCalendarOccurrencesQuery(() => ({
      userId: 'user-1',
      range: week,
    }));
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
  return query;
}

beforeEach(() => {
  vi.clearAllMocks();
  client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  client.clear();
  cacheHost = undefined;
  setActiveCalendarSyncController(undefined);
  vi.useRealTimers();
});

describe('calendar week when the local cache cannot answer', () => {
  it('counts no server answer for a week whose read was cancelled as the server answered', async () => {
    cacheHost = answeredHost(() => Promise.reject(handoffBlocked()));
    mocks.directPage.mockResolvedValue(restPage());
    const before = calendarDirectAnswers();
    let cancel!: (cancelled: Promise<void>) => void;
    const cancelled = new Promise<void>((resolve) => {
      cancel = resolve;
    });
    // Cancels the query as the viewport read settles from the server,
    // before the query hears its answer.
    const record = vi
      .spyOn(cacheReadSummary, 'record')
      .mockImplementation((_surface, outcome) => {
        if (outcome.kind === 'ready') cancel(client.cancelQueries());
      });
    try {
      const query = renderWeek();
      await cancelled;
      expect(query.status).toBe('pending');
      // No answer is on screen, so the cache has nothing to catch up to.
      expect(calendarDirectAnswers()).toBe(before);
    } finally {
      record.mockRestore();
    }
  });

  it('loads the week from the server once an answering cache stops answering', async () => {
    vi.useFakeTimers();
    cacheHost = answeredHost(() => new Promise(() => {}));
    mocks.directPage.mockResolvedValue(restPage());

    const query = renderWeek();
    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS - 1);
    expect(mocks.directPage).not.toHaveBeenCalled();
    expect(query.isPending).toBe(true);

    await vi.advanceTimersByTimeAsync(1);
    await vi.waitFor(() => {
      expect(query.isSuccess).toBe(true);
      expect(query.data).toEqual(restData);
    });
    expect(mocks.directPage).toHaveBeenCalledOnce();
  });

  it('loads the week from the server while the cache refuses reads during an owner handoff', async () => {
    cacheHost = answeredHost(() => Promise.reject(handoffBlocked()));
    mocks.directPage.mockResolvedValue(restPage());

    const query = renderWeek();

    await vi.waitFor(() => {
      expect(query.isSuccess).toBe(true);
      expect(query.data).toEqual(restData);
    });
    // An answered cache the server stood in for has not served a week.
    expect(calendarCacheServed(cacheHost)).toBe(false);
  });

  it('loads the week on Retry once the server answers', async () => {
    cacheHost = answeredHost(() => Promise.reject(handoffBlocked()));
    mocks.directPage.mockRejectedValueOnce(new Error('offline'));

    const query = renderWeek();
    await vi.waitFor(() => expect(query.isError).toBe(true));

    mocks.directPage.mockResolvedValue(restPage());
    await query.refetch();

    await vi.waitFor(() => {
      expect(query.isSuccess).toBe(true);
      expect(query.data).toEqual(restData);
    });
  });

  it('records what kind of failure a failed read was, never what the server said', async () => {
    cacheHost = answeredHost(() => Promise.reject(handoffBlocked()));
    const said = 'Invalid calendar for a private name';
    mocks.directPage.mockRejectedValueOnce(
      new CombinedError({ graphQLErrors: [said] })
    );
    const span = { setAttr: vi.fn(), event: vi.fn(), error: vi.fn() };
    const original = Telemetry.span.bind(Telemetry);
    const spans = vi.spyOn(Telemetry, 'span').mockImplementation(((
      ...args: unknown[]
    ) => {
      const operation = args[2];
      if (
        args[0] === 'calendar.occurrences.read' &&
        typeof operation === 'function'
      )
        return operation(span);
      return (original as (...params: unknown[]) => unknown)(...args);
    }) as never);
    try {
      const query = renderWeek();
      await until(() => query.isError);

      expect(span.setAttr).toHaveBeenCalledWith('error.type', 'graphql');
      expect(span.error).toHaveBeenCalledOnce();
      expect(String(span.error.mock.calls[0]?.[0])).not.toContain(said);
    } finally {
      spans.mockRestore();
    }
  });
});

const existing = graphqlOccurrence();
const created = graphqlOccurrence({
  id: 'event-2:2026-10-07T09:00:00+00:00',
  eventId: 'event-2',
  occurrenceKey: '2026-10-07T09:00:00+00:00',
  time: {
    __typename: 'GraphqlTimedEventTime',
    startsAt: '2026-10-07T09:00:00+00:00',
    endsAt: '2026-10-07T09:30:00+00:00',
    timeZone: null,
  },
  event: graphqlEvent({ id: 'event-2', title: '[dev-verify] created' }),
});
const occurrenceKey = (occurrence: typeof existing) =>
  `GraphqlCalendarOccurrence:${occurrence.id}`;
const eventIds = (
  data: { items: Array<{ event: { id: string } }> } | undefined
) => data?.items.map((item) => item.event.id);

/**
 * A cache that covered the week before `created` existed and answers or
 * refuses reads as `handoff` says, with a delta that can bring it forward.
 */
function staleCoveredCache() {
  const state = {
    handoff: true,
    keys: [occurrenceKey(existing)],
    deltaFails: true,
  };
  const records = new Map(
    [existing, created].map((occurrence) => [
      occurrenceKey(occurrence),
      occurrence,
    ])
  );
  const range = async (args: { endMs: number }) => {
    if (state.handoff) throw handoffBlocked();
    return {
      kind: 'range' as const,
      revision: '1' as never,
      occurrenceKeys: args.endMs === 0 ? [] : [...state.keys],
      gaps: [],
      freshness: 'fresh' as const,
      uncertainEventKeys: [],
      optimistic: false,
      watermark: [{ linkId: 'link-1', seq: '437' }],
    };
  };
  const changeListeners = new Set<(revision: string) => void>();
  const host = {
    calendarRange: vi.fn(range),
    calendarCommit: vi.fn(async (commit: CalendarCommitArgs) => {
      for (const event of commit.replacedEvents ?? []) {
        state.keys = [...new Set([...state.keys, ...event.occurrenceKeys])];
      }
      return {
        kind: 'committed' as const,
        revision: '2' as never,
        changed: [],
      };
    }),
    onCacheChanged: (listener: (revision: string) => void) => {
      changeListeners.add(listener);
      return () => changeListeners.delete(listener);
    },
    readRecordsByKeys: vi.fn(async ({ keys }: { keys: string[] }) => ({
      revision: '2' as never,
      records: keys.flatMap((recordKey) => {
        const record = records.get(recordKey);
        return record ? [{ recordKey, record }] : [];
      }),
    })),
  } as unknown as CacheHost;
  markCalendarCacheAnswered(host);
  const fetchChanges = vi.fn(async (): Promise<CalendarChangesPage> => {
    if (state.deltaFails) throw handoffBlocked();
    return {
      events: [{ event: created.event, occurrences: [created] }],
      deletedEventIds: [],
      calendars: [],
      deletedCalendarIds: [],
      newWatermark: [{ linkId: 'link-1', seq: '439' }],
      hasMore: false,
      resetRequired: false,
    };
  });
  const controller = new CalendarSyncController(host, {
    fetchChanges,
    refetchCalendars: async () => undefined,
  });
  setActiveCalendarSyncController(controller);
  const cacheChanged = () => {
    for (const listener of changeListeners) listener('3');
  };
  return { host, state, fetchChanges, controller, cacheChanged };
}

describe('calendar week without a cache host', () => {
  it('fails and counts the timeout once its server read answers nothing in thirty visible seconds', async () => {
    vi.useFakeTimers();
    const record = vi.spyOn(cacheReadSummary, 'record');
    let serverSignal: AbortSignal | undefined;
    mocks.directPage.mockImplementation(
      (_input: CalendarRangeInput, signal: AbortSignal) => {
        serverSignal = signal;
        return new Promise((_resolve, reject) => {
          signal.addEventListener('abort', () => reject(signal.reason), {
            once: true,
          });
        });
      }
    );

    const query = renderWeek();
    await vi.advanceTimersByTimeAsync(DIRECT_READ_DEADLINE_MS - 1);
    expect(query.isPending).toBe(true);
    await vi.advanceTimersByTimeAsync(1);

    expect(query.isError).toBe(true);
    expect(mocks.directPage).toHaveBeenCalledOnce();
    expect(serverSignal?.aborted).toBe(true);
    expect(record.mock.calls).toEqual([
      ['calendar', { kind: 'direct', event: 'timed-out' }],
    ]);
    record.mockRestore();
  });

  it('counts a failed server read', async () => {
    const record = vi.spyOn(cacheReadSummary, 'record');
    mocks.directPage.mockRejectedValue(new TypeError('Failed to fetch'));

    const query = renderWeek();
    await until(() => query.isError);
    expect(record.mock.calls).toEqual([
      ['calendar', { kind: 'direct', event: 'failed' }],
    ]);
    record.mockRestore();
  });

  it('counts nothing for a read its query cancelled as the server answered', async () => {
    const record = vi.spyOn(cacheReadSummary, 'record');
    try {
      let respond!: (page: ReturnType<typeof restPage>) => void;
      const asked = new Promise<void>((askedServer) => {
        mocks.directPage.mockImplementation(
          () =>
            new Promise((resolve) => {
              respond = resolve;
              askedServer();
            })
        );
      });
      renderWeek();
      await asked;

      respond(restPage());
      await client.cancelQueries();
      // Nothing announces an answer passed over, so the test lets the read
      // finish what the answer started before it looks.
      await new Promise((resolve) => setTimeout(resolve, 0));

      expect(record).not.toHaveBeenCalled();
    } finally {
      record.mockRestore();
    }
  });
});

describe('calendar week after the server showed what the cache missed', () => {
  it('keeps a new event the server showed when the cache answers with its older week', async () => {
    vi.useFakeTimers();
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    const cache = staleCoveredCache();
    cacheHost = cache.host;
    mocks.directPage.mockResolvedValue(
      graphqlOccurrencePage([existing, created])
    );

    // The owner handoff refuses reads, so the server shows the new event, and the
    // delta that would have brought the cache forward fails.
    const query = renderWeek();
    await vi.waitFor(() =>
      expect(eventIds(query.data)).toEqual(['event-1', 'event-2'])
    );
    await expect(cache.controller.runDelta()).rejects.toThrow();

    // The cache answers again, still holding the week from before the event.
    cache.state.handoff = false;
    await query.refetch();
    expect(eventIds(query.data)).toEqual(['event-1', 'event-2']);
    expect(mocks.directPage).toHaveBeenCalledTimes(2);

    // The retry brings the cache forward; it answers from then on.
    cache.state.deltaFails = false;
    await vi.advanceTimersByTimeAsync(DELTA_RETRY_BASE_MS);
    await query.refetch();
    expect(eventIds(query.data)).toEqual(['event-1', 'event-2']);
    expect(mocks.directPage).toHaveBeenCalledTimes(2);
    expect(cache.state.keys).toContain(occurrenceKey(created));
    cache.controller.dispose();
    warn.mockRestore();
  });

  it('rereads nothing from the server on cache changes while a failed delta backs off', async () => {
    vi.useFakeTimers();
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    const cache = staleCoveredCache();
    cacheHost = cache.host;
    mocks.directPage.mockResolvedValue(
      graphqlOccurrencePage([existing, created])
    );
    const query = renderWeek();
    await vi.waitFor(() =>
      expect(eventIds(query.data)).toEqual(['event-1', 'event-2'])
    );
    await expect(cache.controller.runDelta()).rejects.toThrow();
    cache.state.handoff = false;

    for (let change = 0; change < 5; change += 1) {
      cache.cacheChanged();
      await vi.advanceTimersByTimeAsync(300);
    }
    expect(mocks.directPage).toHaveBeenCalledOnce();
    expect(eventIds(query.data)).toEqual(['event-1', 'event-2']);

    // Once the retry brings the cache forward, cache changes read it again.
    cache.state.deltaFails = false;
    await vi.advanceTimersByTimeAsync(DELTA_RETRY_BASE_MS);
    cache.cacheChanged();
    await vi.advanceTimersByTimeAsync(300);
    await vi.waitFor(() =>
      expect(cache.host.readRecordsByKeys).toHaveBeenCalled()
    );
    expect(eventIds(query.data)).toEqual(['event-1', 'event-2']);
    expect(mocks.directPage).toHaveBeenCalledOnce();
    cache.controller.dispose();
    warn.mockRestore();
  });

  it('shows a change made elsewhere on the next poke and pages through the server once retries stop', async () => {
    vi.useFakeTimers();
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    const cache = staleCoveredCache();
    cacheHost = cache.host;
    const elsewhere = graphqlOccurrence({
      id: 'event-3:2026-10-08T09:00:00+00:00',
      eventId: 'event-3',
      occurrenceKey: '2026-10-08T09:00:00+00:00',
      event: graphqlEvent({ id: 'event-3', title: 'Made in another tab' }),
    });
    let onServer = [existing, created];
    let pagedForward!: () => void;
    const pagedNextWeek = new Promise<void>((resolve) => {
      pagedForward = resolve;
    });
    mocks.directPage.mockImplementation(
      async ({ start }: { start: string }) => {
        if (start === nextWeek.start) pagedForward();
        return graphqlOccurrencePage(onServer);
      }
    );
    const [range, setRange] = createSignal(week);
    let query!: ReturnType<typeof useCalendarOccurrencesQuery>;
    const Harness = () => {
      query = useCalendarOccurrencesQuery(() => ({
        userId: 'user-1',
        range: range(),
      }));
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
    await vi.waitFor(() =>
      expect(eventIds(query.data)).toEqual(['event-1', 'event-2'])
    );
    await expect(cache.controller.runDelta()).rejects.toThrow();
    cache.state.handoff = false;

    // The delta keeps failing through every retry, and then stops. The
    // first attempt failed at the refused cache read, before any fetch.
    await vi.advanceTimersByTimeAsync(
      DELTA_RETRY_BASE_MS * (2 ** MAX_DELTA_RETRIES - 1) + 1_000
    );
    expect(cache.fetchChanges).toHaveBeenCalledTimes(MAX_DELTA_RETRIES);
    for (let change = 0; change < 3; change += 1) {
      cache.cacheChanged();
      await vi.advanceTimersByTimeAsync(300);
    }
    expect(mocks.directPage).toHaveBeenCalledOnce();

    // An event created elsewhere reaches this tab as the server's poke.
    onServer = [existing, created, elsewhere];
    await invalidateCalendarOccurrences();
    await vi.waitFor(() =>
      expect(eventIds(query.data)).toEqual(['event-1', 'event-2', 'event-3'])
    );
    expect(mocks.directPage).toHaveBeenCalledTimes(2);
    // The poke tried the delta once more and scheduled no retry.
    expect(cache.fetchChanges).toHaveBeenCalledTimes(MAX_DELTA_RETRIES + 1);
    await vi.advanceTimersByTimeAsync(60_000);
    expect(cache.fetchChanges).toHaveBeenCalledTimes(MAX_DELTA_RETRIES + 1);

    // Paging reads the new week from the server once; cache changes add nothing.
    setRange(nextWeek);
    await pagedNextWeek;
    expect(mocks.directPage).toHaveBeenCalledTimes(3);
    expect(mocks.directPage.mock.lastCall?.[0]).toMatchObject({
      start: nextWeek.start,
      end: nextWeek.end,
    });
    for (let change = 0; change < 3; change += 1) {
      cache.cacheChanged();
      await vi.advanceTimersByTimeAsync(300);
    }
    expect(mocks.directPage).toHaveBeenCalledTimes(3);
    cache.controller.dispose();
    warn.mockRestore();
  });

  it('reads a synced cache without a server read or another delta', async () => {
    const cache = staleCoveredCache();
    cache.state.handoff = false;
    cache.state.deltaFails = false;
    cacheHost = cache.host;
    await cache.controller.runDelta();
    expect(cache.fetchChanges).toHaveBeenCalledOnce();

    const query = renderWeek();
    await vi.waitFor(() =>
      expect(eventIds(query.data)).toEqual(['event-1', 'event-2'])
    );
    await query.refetch();
    expect(cache.fetchChanges).toHaveBeenCalledOnce();
    expect(mocks.directPage).not.toHaveBeenCalled();
    expect(calendarCacheServed(cache.host)).toBe(true);
    cache.controller.dispose();
  });
});

const booking = graphqlOccurrence({
  id: 'booking-1:2026-10-08T14:00:00+00:00',
  eventId: 'booking-1',
  occurrenceKey: '2026-10-08T14:00:00+00:00',
  time: {
    __typename: 'GraphqlTimedEventTime',
    startsAt: '2026-10-08T14:00:00+00:00',
    endsAt: '2026-10-08T14:30:00+00:00',
    timeZone: null,
  },
  event: graphqlEvent({ id: 'booking-1', title: 'Booking' }),
});

/** A tab whose cache holds the week as current, with direct reads answered by the server. */
async function currentCacheWithBooking() {
  const cache = fakeCalendarCache([existing, booking]);
  cacheHost = cache.host;
  setActiveCalendarSyncController(cache.controller);
  const server = { occurrences: [existing, booking] };
  mocks.directPage.mockImplementation(async () =>
    graphqlOccurrencePage(server.occurrences)
  );
  await cache.controller.runDelta();
  /** The guest cancels: the server deletes the booking and pokes this tab. */
  const cancelBooking = () => {
    server.occurrences = [existing];
    cache.deleteOnServer('booking-1');
    return invalidateCalendarOccurrences();
  };
  return { cache, cancelBooking };
}

describe('calendar week after an event is deleted elsewhere', () => {
  it('drops it from the cache when the poke brings the cache forward', async () => {
    const { cache, cancelBooking } = await currentCacheWithBooking();
    const query = renderWeek();
    await vi.waitFor(() =>
      expect(eventIds(query.data)).toEqual(['event-1', 'booking-1'])
    );

    await cancelBooking();

    await vi.waitFor(() => expect(eventIds(query.data)).toEqual(['event-1']));
    expect(cache.holds('booking-1')).toBe(false);
    expect(mocks.directPage).not.toHaveBeenCalled();
    cache.controller.dispose();
  });

  it('drops it to the server when the delta for its poke fails', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    const { cache, cancelBooking } = await currentCacheWithBooking();
    const query = renderWeek();
    await vi.waitFor(() =>
      expect(eventIds(query.data)).toEqual(['event-1', 'booking-1'])
    );

    cache.delta.mode = 'fail';
    await cancelBooking();

    await vi.waitFor(() => expect(eventIds(query.data)).toEqual(['event-1']));
    expect(cache.holds('booking-1')).toBe(true);
    cache.controller.dispose();
    warn.mockRestore();
  });

  it('keeps a week a pending write shaped on the cache while the delta fails', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    const { cache, cancelBooking } = await currentCacheWithBooking();
    const query = renderWeek();
    await vi.waitFor(() =>
      expect(eventIds(query.data)).toEqual(['event-1', 'booking-1'])
    );

    // The server cannot show the edit still pending in this week; its settle
    // refreshes the week once the write lands.
    cache.state.pendingWrite = true;
    cache.delta.mode = 'fail';
    await cancelBooking();
    await query.refetch();

    expect(mocks.directPage).not.toHaveBeenCalled();
    expect(eventIds(query.data)).toEqual(['event-1', 'booking-1']);

    cache.state.pendingWrite = false;
    await invalidateCalendarOccurrences();
    await vi.waitFor(() => expect(eventIds(query.data)).toEqual(['event-1']));
    cache.controller.dispose();
    warn.mockRestore();
  });

  it('drops it to the server while the delta for its poke is held, then reads the cache again', async () => {
    vi.useFakeTimers();
    const { cache, cancelBooking } = await currentCacheWithBooking();
    const query = renderWeek();
    await vi.waitFor(() =>
      expect(eventIds(query.data)).toEqual(['event-1', 'booking-1'])
    );

    // A cache waiting on another tab's handoff can hold the delta for minutes.
    cache.delta.mode = 'hold';
    const poke = cancelBooking();
    await vi.advanceTimersByTimeAsync(2 * CACHE_READ_DEADLINE_MS);

    await vi.waitFor(() => expect(eventIds(query.data)).toEqual(['event-1']));
    const restReads = mocks.directPage.mock.calls.length;
    expect(restReads).toBeGreaterThan(0);

    cache.release();
    await poke;
    await vi.advanceTimersByTimeAsync(1_000);
    expect(cache.holds('booking-1')).toBe(false);
    await query.refetch();
    expect(eventIds(query.data)).toEqual(['event-1']);
    expect(mocks.directPage).toHaveBeenCalledTimes(restReads);
    cache.controller.dispose();
  });
});

describe('calendar week while a new event’s create is out', () => {
  const holds: Array<ReturnType<typeof holdShownEvent>> = [];
  /**
   * Holds the new event as its create would, with what it sent; each test's
   * holds end after it.
   */
  const holdNewEvent = (
    query: ReturnType<typeof useCalendarOccurrencesQuery>,
    live = () => true
  ) => {
    const local = query.data?.items.find((item) => item.event.id === 'event-2');
    if (!local) throw new Error('the week does not show the new event');
    const hold = holdShownEvent(client, {
      ids: () => ['event-2'],
      live,
      sent: {
        title: local.event.title,
        calendarId: local.event.calendarId,
        time: local.event.time,
      },
    });
    holds.push(hold);
    return hold;
  };
  afterEach(() => {
    for (const hold of holds.splice(0)) hold.release();
  });
  /** Signs `userId` in and returns the account a create would capture. */
  const signIn = (userId = 'user-1') => {
    client.setQueryData(authKeys.userInfo.queryKey, {
      id: userId,
      authenticated: true,
    });
    return currentQueryAccount();
  };

  /** Answers the next read from the server: the cache refuses it. */
  async function readFromServer(
    cache: ReturnType<typeof fakeCalendarCache>,
    query: ReturnType<typeof useCalendarOccurrencesQuery>,
    occurrences: (typeof existing)[]
  ) {
    vi.mocked(cache.host.calendarRange).mockRejectedValue(handoffBlocked());
    mocks.directPage.mockResolvedValue(graphqlOccurrencePage(occurrences));
    await query.refetch();
  }

  /** A week the cache shows with the new event's local copy. */
  async function weekWithNewEvent() {
    const cache = fakeCalendarCache([existing, created]);
    cacheHost = cache.host;
    setActiveCalendarSyncController(cache.controller);
    await cache.controller.runDelta();
    const query = renderWeek();
    await vi.waitFor(() =>
      expect(eventIds(query.data)).toEqual(['event-1', 'event-2'])
    );
    return { cache, query };
  }

  const landed = graphqlOccurrence({
    ...created,
    id: 'event-3:2026-10-07T09:00:00+00:00',
    eventId: 'event-3',
    // The server writes the same time with another offset spelling.
    time: {
      __typename: 'GraphqlTimedEventTime',
      startsAt: '2026-10-07T09:00:00Z',
      endsAt: '2026-10-07T09:30:00Z',
      timeZone: null,
    },
    event: graphqlEvent({ id: 'event-3', title: '[dev-verify] created' }),
  });

  it('shows a new event as soon as the queue holds its create, before the cache has it', async () => {
    const cache = fakeCalendarCache([existing]);
    cacheHost = cache.host;
    setActiveCalendarSyncController(cache.controller);
    await cache.controller.runDelta();
    const query = renderWeek();
    await vi.waitFor(() => expect(eventIds(query.data)).toEqual(['event-1']));
    const account = signIn();

    expect(
      showCreatedOccurrence(client, mapCalendarOccurrence(created), account)
    ).toBe(1);
    await vi.waitFor(() =>
      expect(eventIds(query.data)).toEqual(['event-1', 'event-2'])
    );
    const shown = holdNewEvent(query);

    // A reread the cache answers before its optimistic write lands.
    const reads = vi.mocked(cache.host.calendarRange).mock.calls.length;
    await query.refetch();
    expect(cache.host.calendarRange).toHaveBeenCalledTimes(reads + 1);
    expect(eventIds(query.data)).toEqual(['event-1', 'event-2']);

    // The server refused the create.
    shown.drop();
    await vi.waitFor(() => expect(eventIds(query.data)).toEqual(['event-1']));
    cache.controller.dispose();
  });

  it('shows a new event only on the signed-in account’s weeks whose dates hold it, once', () => {
    const empty = { items: [], syncStatus: 'ready' as const };
    const weekKey = calendarKeys.occurrences('user-1', week).queryKey;
    const nextWeekKey = calendarKeys.occurrences('user-1', nextWeek).queryKey;
    const otherAccountKey = calendarKeys.occurrences('user-2', week).queryKey;
    for (const key of [weekKey, nextWeekKey, otherAccountKey])
      client.setQueryData(key, empty);
    const account = signIn();
    const timed = (startsAt: string, endsAt: string) =>
      mapCalendarOccurrence(
        graphqlOccurrence({
          id: `event-${startsAt}:${startsAt}`,
          eventId: `event-${startsAt}`,
          occurrenceKey: startsAt,
          time: {
            __typename: 'GraphqlTimedEventTime',
            startsAt,
            endsAt,
            timeZone: null,
          },
          event: graphqlEvent({ id: `event-${startsAt}` }),
        })
      );
    const allDay = (startDate: string, endDate: string) =>
      mapCalendarOccurrence(
        graphqlOccurrence({
          id: `event-${startDate}:${startDate}`,
          eventId: `event-${startDate}`,
          occurrenceKey: startDate,
          time: { __typename: 'GraphqlAllDayEventTime', startDate, endDate },
          event: graphqlEvent({ id: `event-${startDate}` }),
        })
      );
    const shownOn = (key: typeof weekKey) =>
      eventIds(client.getQueryData<{ items: [] }>(key));

    expect(
      showCreatedOccurrence(client, mapCalendarOccurrence(created), account)
    ).toBe(1);
    expect(
      showCreatedOccurrence(client, mapCalendarOccurrence(created), account)
    ).toBe(0);
    // All-day end dates are exclusive, so this one ends with the week.
    expect(
      showCreatedOccurrence(client, allDay('2026-10-11', '2026-10-12'), account)
    ).toBe(1);
    expect(
      showCreatedOccurrence(client, allDay('2026-10-12', '2026-10-13'), account)
    ).toBe(1);
    expect(
      showCreatedOccurrence(
        client,
        timed('2026-10-11T23:30:00Z', '2026-10-12T00:00:00Z'),
        account
      )
    ).toBe(1);
    expect(
      showCreatedOccurrence(
        client,
        timed('2026-10-12T00:00:00Z', '2026-10-12T00:30:00Z'),
        account
      )
    ).toBe(1);

    expect(shownOn(weekKey)).toEqual([
      'event-2',
      'event-2026-10-11',
      'event-2026-10-11T23:30:00Z',
    ]);
    expect(shownOn(nextWeekKey)).toEqual([
      'event-2026-10-12',
      'event-2026-10-12T00:00:00Z',
    ]);
    expect(shownOn(otherAccountKey)).toEqual([]);
  });

  it('shows nothing once another account signs in after a create started', () => {
    const empty = { items: [], syncStatus: 'ready' as const };
    const firstKey = calendarKeys.occurrences('user-1', week).queryKey;
    const secondKey = calendarKeys.occurrences('user-2', week).queryKey;
    client.setQueryData(firstKey, empty);
    client.setQueryData(secondKey, empty);
    const started = signIn('user-1');
    expect(started?.userId).toBe('user-1');

    // Another account signs in before the queue holds the create.
    signIn('user-2');
    expect(
      showCreatedOccurrence(client, mapCalendarOccurrence(created), started)
    ).toBe(0);
    expect(eventIds(client.getQueryData(firstKey))).toEqual([]);
    expect(eventIds(client.getQueryData(secondKey))).toEqual([]);
  });

  it('keeps the new event on the week when the server answers before the create lands', async () => {
    const { cache, query } = await weekWithNewEvent();
    const shown = holdNewEvent(query);

    await readFromServer(cache, query, [existing]);
    expect(mocks.directPage).toHaveBeenCalledOnce();
    expect(eventIds(query.data)).toEqual(['event-1', 'event-2']);

    // The server refused the create.
    shown.drop();
    await vi.waitFor(() => expect(eventIds(query.data)).toEqual(['event-1']));
    expect(mocks.directPage).toHaveBeenCalledOnce();
    await readFromServer(cache, query, [existing]);
    expect(eventIds(query.data)).toEqual(['event-1']);
    cache.controller.dispose();
  });

  it('shows the event once when the server’s copy arrives before its id is known', async () => {
    const { cache, query } = await weekWithNewEvent();
    const shown = holdNewEvent(query);

    await readFromServer(cache, query, [existing, landed]);
    expect(eventIds(query.data)).toEqual(['event-1', 'event-3']);

    // A read that began before the commit lands after it.
    await readFromServer(cache, query, [existing]);
    expect(eventIds(query.data)).toEqual(['event-1', 'event-3']);
    shown.release();
    cache.controller.dispose();
  });

  const series = (eventId: string, title: string, day: string) =>
    graphqlOccurrence({
      id: `${eventId}:2026-10-${day}T09:00:00+00:00`,
      eventId,
      occurrenceKey: `2026-10-${day}T09:00:00+00:00`,
      time: {
        __typename: 'GraphqlTimedEventTime',
        startsAt: `2026-10-${day}T09:00:00Z`,
        endsAt: `2026-10-${day}T09:30:00Z`,
        timeZone: null,
      },
      event: graphqlEvent({ id: eventId, title }),
    });
  const occurrencesOf = (
    query: ReturnType<typeof useCalendarOccurrencesQuery>
  ) =>
    query.data?.items.map(
      (item) => `${item.event.id} ${item.occurrence.occurrenceKey}`
    );

  it('keeps every occurrence of a new series the server answered before its id is known', async () => {
    const { cache, query } = await weekWithNewEvent();
    const shown = holdNewEvent(query);
    const landedSeries = ['07', '08'].map((day) =>
      series('event-3', '[dev-verify] created', day)
    );

    await readFromServer(cache, query, [existing, ...landedSeries]);
    await readFromServer(cache, query, [existing]);
    expect(occurrencesOf(query)).toEqual([
      `event-1 ${existing.occurrenceKey}`,
      'event-3 2026-10-07T09:00:00+00:00',
      'event-3 2026-10-08T09:00:00+00:00',
    ]);
    shown.release();
    cache.controller.dispose();
  });

  it('does not take an unrelated event in the new event’s slot for it', async () => {
    const { cache, query } = await weekWithNewEvent();
    holdNewEvent(query);
    const other = ['07', '08'].map((day) =>
      series('event-r', '[dev-verify] series', day)
    );
    const elsewhere = graphqlOccurrence({
      ...series('event-c', '[dev-verify] created', '07'),
      event: graphqlEvent({
        id: 'event-c',
        title: '[dev-verify] created',
        calendarId: 'calendar-2',
      }),
    });

    await readFromServer(cache, query, [existing, ...other, elsewhere]);
    expect(occurrencesOf(query)).toEqual([
      `event-1 ${existing.occurrenceKey}`,
      'event-r 2026-10-07T09:00:00+00:00',
      'event-r 2026-10-08T09:00:00+00:00',
      'event-c 2026-10-07T09:00:00+00:00',
      `event-2 ${created.occurrenceKey}`,
    ]);

    await readFromServer(cache, query, [existing]);
    expect(occurrencesOf(query)).toEqual([
      `event-1 ${existing.occurrenceKey}`,
      `event-2 ${created.occurrenceKey}`,
    ]);
    cache.controller.dispose();
  });

  it('shows a new event renamed while its create is out once when the server’s copy arrives', async () => {
    const { cache, query } = await weekWithNewEvent();
    holdNewEvent(query);
    // The rename waits in the queue behind the create, so the server's copy
    // keeps the title the create sent.
    const rename = patchOccurrenceViewports(client, (items) =>
      items.map((item) =>
        item.event.id === 'event-2'
          ? { ...item, event: { ...item.event, title: '[dev-verify] renamed' } }
          : item
      )
    );
    holds.push(rename);

    await readFromServer(cache, query, [existing, landed]);
    expect(eventIds(query.data)).toEqual(['event-1', 'event-3']);
    cache.controller.dispose();
  });

  it('keeps an event deleted right after its REST create lands off the week the server reads back', async () => {
    mocks.directPage.mockResolvedValue(graphqlOccurrencePage([existing]));
    const query = renderWeek();
    await vi.waitFor(() => expect(eventIds(query.data)).toEqual(['event-1']));
    const account = signIn();
    expect(
      showCreatedOccurrence(client, mapCalendarOccurrence(created), account)
    ).toBe(1);
    await vi.waitFor(() =>
      expect(eventIds(query.data)).toEqual(['event-1', 'event-2'])
    );
    const local = mapCalendarOccurrence(created).event;
    const shown = holdShownEvent(client, {
      ids: () => ['event-2', 'event-3'],
      live: () => true,
      sent: {
        title: local.title,
        calendarId: local.calendarId,
        time: local.time,
      },
    });

    // The provider answers: the create settles under its id.
    landShownEvent(client, 'event-2', 'event-3');
    shown.release();
    await vi.waitFor(() =>
      expect(eventIds(query.data)).toEqual(['event-1', 'event-3'])
    );

    // Deleted from its chip before the week is read again.
    const deleted = patchOccurrenceViewports(client, (items) =>
      items.filter((item) => item.event.id !== 'event-3')
    );
    await vi.waitFor(() => expect(eventIds(query.data)).toEqual(['event-1']));

    // The create's reread answers with the provider's copy.
    mocks.directPage.mockResolvedValue(
      graphqlOccurrencePage([existing, landed])
    );
    await query.refetch();
    expect(eventIds(query.data)).toEqual(['event-1']);
    deleted.release();
  });

  it('keeps nothing once the create is refused where it was not heard', async () => {
    const { cache, query } = await weekWithNewEvent();
    let live = true;
    const shown = holdNewEvent(query, () => live);

    // Another cache host took over and the server refused the create there.
    live = false;
    await readFromServer(cache, query, [existing]);
    expect(eventIds(query.data)).toEqual(['event-1']);
    shown.release();
    cache.controller.dispose();
  });
});
