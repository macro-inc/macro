import type { CacheHost } from '@graphql-cache/index';
import { CACHE_READ_DEADLINE_MS } from '@queries/cache-read';
import { mapCalendarOccurrence as restItem } from '@queries/calendar/graphql/map';
import { setActiveCalendarSyncController } from '@queries/calendar/graphql/sync-controller';
import { fakeCalendarCache } from '@queries/calendar/graphql/tests/fake-calendar-cache';
import {
  graphqlEvent,
  graphqlOccurrence,
  graphqlOccurrencePage,
} from '@queries/calendar/graphql/tests/fixtures';
import { invalidateCalendarOccurrences } from '@queries/calendar/occurrences';
import type { CalendarOccurrenceItem } from '@service-storage/generated/schemas/calendarOccurrenceItem';
import type { EventTime } from '@service-storage/generated/schemas/eventTime';
import type {
  CalendarEventTimeFieldsFragment,
  CalendarOccurrenceItemFieldsFragment,
  CalendarRangeInput,
  GraphqlCalendarEventStatus,
  GraphqlCalendarEventTransparency,
  GraphqlCalendarEventType,
  GraphqlCalendarEventVisibility,
  GraphqlCalendarSyncStatus,
} from '@service-storage/graphql/generated/graphql';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { ok, type Result } from 'neverthrow';
import {
  createComponent,
  createEffect,
  createRoot,
  createSignal,
} from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  type CalendarEvent,
  type CalendarSource,
  DEFAULT_GUEST_POLICY,
  NO_VIEWER_CAPABILITIES,
} from '../../calendar/types';
import { useUpcomingCalendarEventsSource } from './upcoming-calendar-events';

type ServerPage = {
  items: CalendarOccurrenceItem[];
  hasMore: boolean;
  syncStatus: 'ready' | 'syncing';
};

const list = vi.hoisted(() =>
  vi.fn<(input: CalendarRangeInput) => Promise<Result<ServerPage, never>>>()
);

const graphqlTime = (time: EventTime): CalendarEventTimeFieldsFragment =>
  time.kind === 'timed'
    ? {
        __typename: 'GraphqlTimedEventTime',
        startsAt: time.startsAt,
        endsAt: time.endsAt,
        timeZone: time.timeZone ?? null,
      }
    : {
        __typename: 'GraphqlAllDayEventTime',
        startDate: time.startDate,
        endDate: time.endDate,
      };

const graphqlEnum = <T extends string>(value: string) =>
  value.toUpperCase() as T;

/** The server's GraphQL spelling of an occurrence the meetings source reads. */
function graphqlNode(
  item: CalendarOccurrenceItem
): CalendarOccurrenceItemFieldsFragment {
  const { event, occurrence } = item;
  return graphqlOccurrence({
    id: `${occurrence.eventId}:${occurrence.occurrenceKey}`,
    eventId: occurrence.eventId,
    occurrenceKey: occurrence.occurrenceKey,
    isCancelled: occurrence.isCancelled,
    time: graphqlTime(occurrence.time),
    event: graphqlEvent({
      id: event.id,
      ownerId: event.ownerId,
      icalUid: event.icalUid,
      calendarId: event.calendarId ?? null,
      sources: (event.sources ?? []).map((copy) => ({
        calendarId: copy.calendarId,
        title: copy.title ?? null,
        description: copy.description ?? null,
        location: copy.location ?? null,
        eventType: graphqlEnum(copy.eventType),
        visibility: graphqlEnum(copy.visibility),
        transparency: graphqlEnum(copy.transparency),
        isReadOnly: copy.isReadOnly,
        reminders: {
          useDefault: copy.reminders.useDefault,
          overrides: copy.reminders.overrides ?? [],
        },
        creatorEmail: null,
        creatorName: null,
        colorId: copy.colorId ?? null,
      })),
      title: event.title ?? null,
      description: event.description ?? null,
      location: event.location ?? null,
      colorId: event.colorId ?? null,
      status: graphqlEnum<GraphqlCalendarEventStatus>(event.status),
      visibility: graphqlEnum<GraphqlCalendarEventVisibility>(event.visibility),
      transparency: graphqlEnum<GraphqlCalendarEventTransparency>(
        event.transparency
      ),
      eventType: graphqlEnum<GraphqlCalendarEventType>(
        event.eventType ?? 'default'
      ),
      time: graphqlTime(event.time),
      recurrenceLines: event.recurrenceLines,
      organizerEmail: null,
      organizerName: null,
      conferenceUrl: event.conferenceUrl ?? null,
      conferenceProvider: null,
      sequence: event.sequence,
      isReadOnly: event.isReadOnly,
      attendees: event.attendees.map((guest) => ({
        email: guest.email,
        displayName: guest.displayName ?? null,
        responseStatus: graphqlEnum(guest.responseStatus),
        isOrganizer: guest.isOrganizer,
        isOptional: guest.isOptional,
        isSelf: guest.isSelf,
        comment: guest.comment ?? null,
      })),
      createdAt: event.createdAt,
      updatedAt: event.updatedAt,
    }),
  });
}

vi.mock('@queries/calendar/graphql/network', async (importOriginal) => ({
  ...(await importOriginal<
    typeof import('@queries/calendar/graphql/network')
  >()),
  fetchUncached: async (
    _document: unknown,
    variables: { input: CalendarRangeInput }
  ) => {
    const page = (await list(variables.input))._unsafeUnwrap();
    return {
      user: {
        id: 'user-1',
        calendarOccurrences: graphqlOccurrencePage(
          page.items.map(graphqlNode),
          {
            syncStatus: graphqlEnum<GraphqlCalendarSyncStatus>(page.syncStatus),
          }
        ),
      },
    };
  },
}));

let cacheHost: CacheHost | undefined;
vi.mock('@queries/calendar/graphql/flag', () => ({
  useGraphqlCalendarHost: () => () => cacheHost,
  markCalendarCacheUnsupported: vi.fn(),
}));

let client: QueryClient;
vi.mock('@queries/client', () => ({
  get queryClient() {
    return client;
  },
}));

const today = new Date(2026, 8, 23, 12);
const source: CalendarSource = {
  id: 'primary',
  name: 'Work',
  color: 'blue',
  emailAddress: 'calendar@macro.com',
};
const sources = new Map([[source.id, source]]);
const disposers: (() => void)[] = [];

function occurrence(
  day: number,
  overrides: Partial<CalendarOccurrenceItem['event']> = {},
  cancelled = false
): CalendarOccurrenceItem {
  const startsAt = new Date(2026, 8, 23 + day, 13).toISOString();
  const endsAt = new Date(2026, 8, 23 + day, 14).toISOString();
  const time = { kind: 'timed' as const, startsAt, endsAt };
  const id = `event-${day}`;
  return {
    event: {
      id,
      ownerId: 'macro|self@example.com',
      icalUid: id,
      calendarId: source.id,
      title: id,
      status: 'confirmed',
      visibility: 'default',
      transparency: 'opaque',
      eventType: 'default',
      conferenceUrl: 'https://meet.google.com/room',
      time,
      recurrenceLines: [],
      sequence: 0,
      isReadOnly: false,
      guestPolicy: DEFAULT_GUEST_POLICY,
      isSnapshot: false,
      viewerCan: NO_VIEWER_CAPABILITIES,
      attendees: [],
      createdAt: today.toISOString(),
      updatedAt: today.toISOString(),
      ...overrides,
    },
    occurrence: {
      eventId: id,
      occurrenceKey: startsAt,
      time,
      isCancelled: cancelled,
    },
  };
}

function respond(items: CalendarOccurrenceItem[]) {
  list.mockResolvedValue(ok({ items, hasMore: false, syncStatus: 'ready' }));
}

function setup(
  metadataReady = true,
  includeEvent?: (event: CalendarEvent) => boolean
) {
  const [now, setNow] = createSignal(today);
  const [userId, setUserId] = createSignal<string | undefined>(
    'macro|self@example.com'
  );
  const [hidden, setHidden] = createSignal<ReadonlySet<string>>(new Set());
  const [sourcesReady, setSourcesReady] = createSignal(metadataReady);
  let result!: ReturnType<typeof useUpcomingCalendarEventsSource>;
  const Harness = () => {
    result = useUpcomingCalendarEventsSource({
      userId,
      now,
      sourceById: () => sources,
      sourcesReady,
      isSourceVisible: (id) => !hidden().has(id),
      includeEvent,
    });
    return null;
  };
  const dispose = createRoot((dispose) => {
    createComponent(QueryClientProvider, {
      client,
      get children() {
        return createComponent(Harness, {});
      },
    });
    return dispose;
  });
  disposers.push(dispose);
  return { result, setNow, setUserId, setHidden, setSourcesReady };
}

function when(predicate: () => boolean) {
  return new Promise<void>((resolve) => {
    disposers.push(
      createRoot((dispose) => {
        createEffect(() => {
          if (!predicate()) return;
          dispose();
          resolve();
        });
        return dispose;
      })
    );
  });
}

beforeEach(() => {
  client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  list.mockReset();
  respond([]);
});

afterEach(() => {
  for (const dispose of disposers.splice(0)) dispose();
  client.clear();
  cacheHost = undefined;
  setActiveCalendarSyncController(undefined);
  vi.useRealTimers();
});

describe('upcoming calendar events source', () => {
  it('waits to display agenda colors without delaying occurrence fetches', async () => {
    respond([1, 2, 3, 4, 5].map((day) => occurrence(day)));
    const { result, setSourcesReady } = setup(false);
    await vi.waitFor(() =>
      expect(client.getQueryCache().getAll()[0]?.state.status).toBe('success')
    );
    expect(result.events()).toEqual([]);
    expect(result.loading()).toBe(true);
    expect(list).toHaveBeenCalledTimes(1);

    setSourcesReady(true);
    expect(result.events()).toHaveLength(5);
    expect(result.events().every((event) => event.color === source.color)).toBe(
      true
    );
    expect(result.loading()).toBe(false);
    expect(list).toHaveBeenCalledTimes(1);
  });

  it('skips working locations and keeps looking for upcoming events', async () => {
    const locations = [0, 1, 2, 3, 4].map((day) =>
      occurrence(day, { title: 'Office', eventType: 'working_location' })
    );
    const allDay = {
      kind: 'allDay' as const,
      startDate: '2026-09-23',
      endDate: '2026-09-24',
    };
    locations[0].event.time = allDay;
    locations[0].occurrence.time = allDay;
    list
      .mockResolvedValueOnce(
        ok({ items: locations, hasMore: false, syncStatus: 'ready' })
      )
      .mockResolvedValueOnce(
        ok({
          items: [16, 17, 18, 19, 20].map((day) => occurrence(day)),
          hasMore: false,
          syncStatus: 'ready',
        })
      );
    const { result } = setup();
    await vi.waitFor(() => expect(result.events()).toHaveLength(5));
    expect(result.events().map((event) => event.title)).toEqual(
      [16, 17, 18, 19, 20].map((day) => `event-${day}`)
    );
    expect(list).toHaveBeenCalledTimes(2);
  });

  it('continues to later windows until the requested subset has five events', async () => {
    list
      .mockResolvedValueOnce(
        ok({
          items: [1, 2, 3, 4, 5].map((day) => occurrence(day)),
          hasMore: false,
          syncStatus: 'ready',
        })
      )
      .mockResolvedValueOnce(
        ok({
          items: [16, 17, 18, 19, 20].map((day) =>
            occurrence(day, { title: 'Needs response' })
          ),
          hasMore: false,
          syncStatus: 'ready',
        })
      );
    const { result } = setup(true, (event) => event.title === 'Needs response');
    await vi.waitFor(() => expect(result.events()).toHaveLength(5));
    expect(
      result.events().every((event) => event.title === 'Needs response')
    ).toBe(true);
    expect(list).toHaveBeenCalledTimes(2);
    expect(
      result.findEvent(
        JSON.stringify(['event-1', occurrence(1).occurrence.occurrenceKey])
      )?.title
    ).toBe('event-1');
  });

  it('stops after the first window when five events are available', async () => {
    respond([
      ...[5, 3, 4, 1].map((day) => occurrence(day)),
      occurrence(2, { colorId: '6' }),
    ]);
    const { result } = setup();
    await vi.waitFor(() => expect(result.events()).toHaveLength(5));
    expect(result.events().map((call) => call.title)).toEqual(
      [1, 2, 3, 4, 5].map((day) => `event-${day}`)
    );
    expect(result.events()[0].color).toBe(source.color);
    expect(result.events()[1].color).toBe('#f4511e');
    expect(result.events()[0].url).toBe(
      'https://meet.google.com/room?authuser=calendar%40macro.com'
    );
    expect(list).toHaveBeenCalledTimes(1);
    expect(result.loading()).toBe(false);
    expect(result.findEvent(result.events()[0].id)).toEqual(
      expect.objectContaining({
        title: 'event-1',
        attendees: [],
        isReadOnly: false,
        conferenceUrl: 'https://meet.google.com/room',
      })
    );
  });

  it('uses the visible copy type without filtering ordinary events named Office', async () => {
    const location = occurrence(0, {
      sources: [
        {
          calendarId: source.id,
          title: 'Office',
          isReadOnly: false,
          eventType: 'working_location',
          reminders: { useDefault: true, overrides: [] },
          transparency: 'transparent',
          visibility: 'default',
        },
      ],
    });
    respond([
      location,
      ...[1, 2, 3, 4, 5].map((day) => occurrence(day, { title: 'Office' })),
    ]);
    const { result } = setup();
    await vi.waitFor(() => expect(result.events()).toHaveLength(5));
    expect(result.events().map((event) => event.eventId)).toEqual(
      [1, 2, 3, 4, 5].map((day) => `event-${day}`)
    );
    expect(
      result.findEvent(
        JSON.stringify(['event-0', location.occurrence.occurrenceKey])
      )
    ).toBeUndefined();
  });

  it('widens to later windows after filtering cancelled, declined and hidden events', async () => {
    const hidden = occurrence(1, {
      sources: [
        {
          calendarId: 'hidden',
          title: 'Hidden',
          isReadOnly: false,
          eventType: 'default',
          reminders: { useDefault: true, overrides: [] },
          transparency: 'opaque',
          visibility: 'default',
        },
      ],
    });
    list
      .mockResolvedValueOnce(
        ok({
          items: [
            hidden,
            occurrence(2, {}, true),
            occurrence(3, {
              attendees: [
                {
                  email: 'self@example.com',
                  isSelf: true,
                  isOrganizer: false,
                  isOptional: false,
                  responseStatus: 'declined',
                },
              ],
            }),
            occurrence(4, { eventType: 'out_of_office' }),
            occurrence(5, { conferenceUrl: 'javascript:alert(1)' }),
            occurrence(6, { conferenceUrl: null }),
          ],
          hasMore: false,
          syncStatus: 'ready',
        })
      )
      .mockResolvedValueOnce(
        ok({
          items: [16, 17, 18, 19, 20].map((day) => occurrence(day)),
          hasMore: false,
          syncStatus: 'ready',
        })
      );
    const { result, setHidden } = setup();
    setHidden(new Set(['hidden']));
    await vi.waitFor(() => expect(result.events()).toHaveLength(8));
    expect(
      result
        .events()
        .map((event) => event.title)
        .slice(0, 3)
    ).toEqual(['event-4', 'event-5', 'event-6']);
    expect(result.events()[1].url).toBeUndefined();
    expect(result.events()[2].url).toBeUndefined();
    expect(
      result
        .events()
        .slice(0, 4)
        .map((event) => event.isMeeting)
    ).toEqual([false, false, false, true]);
    expect(list).toHaveBeenCalledTimes(2);
    expect(list.mock.calls[1][0].start).toBe(list.mock.calls[0][0].end);
  });

  it('stops sparse-calendar lookups at the supported 729-day horizon', async () => {
    const { result } = setup();
    await vi.waitFor(() => expect(result.loading()).toBe(false));
    expect(list).toHaveBeenCalledTimes(6);
    const end = new Date(today);
    end.setHours(0, 0, 0, 0);
    end.setDate(end.getDate() + 729);
    expect(list.mock.calls[5][0].end).toBe(end.toISOString());
    expect(result.events()).toEqual([]);
  });

  it('keeps recurring occurrences and recognizes embedded Macro links', async () => {
    const macroUrl = 'https://macro.com/app/meet/valid-token-1234567890';
    respond(
      [1, 2, 3, 4, 5].map((day) =>
        occurrence(day, {
          id: 'series',
          conferenceUrl: null,
          description: `<p>Join <a href="${macroUrl}?join=true">the call</a></p>`,
        })
      )
    );
    const { result } = setup();
    await vi.waitFor(() => expect(result.events()).toHaveLength(5));
    expect(new Set(result.events().map((call) => call.id)).size).toBe(5);
    expect(result.events().every((call) => call.url === macroUrl)).toBe(true);
  });

  it('widens when a displayed call ends and refreshes through shared calendar invalidation', async () => {
    list
      .mockResolvedValueOnce(
        ok({
          items: [0, 1, 2, 3, 4].map((day) => occurrence(day)),
          hasMore: false,
          syncStatus: 'ready',
        })
      )
      .mockResolvedValueOnce(
        ok({ items: [occurrence(16)], hasMore: false, syncStatus: 'ready' })
      );
    const { result, setNow } = setup();
    await vi.waitFor(() => expect(result.events()).toHaveLength(5));
    setNow(new Date(2026, 8, 23, 14));
    await vi.waitFor(() =>
      expect(result.events().at(-1)?.title).toBe('event-16')
    );
    expect(result.events().some((call) => call.title === 'event-0')).toBe(
      false
    );
    respond([1, 2, 3, 4, 5].map((day) => occurrence(day)));
    await invalidateCalendarOccurrences();
    await vi.waitFor(() =>
      expect(result.events().at(-1)?.title).toBe('event-5')
    );
  });

  it('retains cached events and lookup identity after a failed background refresh', async () => {
    respond([1, 2, 3, 4, 5].map((day) => occurrence(day)));
    const { result } = setup();
    await when(() => result.events().length === 5);
    const ids = result.events().map((event) => event.id);

    list.mockRejectedValue(new Error('Refresh unavailable'));
    await invalidateCalendarOccurrences();
    await when(() => Boolean(result.error()));
    expect(result.events().map((event) => event.id)).toEqual(ids);
    expect(result.findEvent(ids[0])?.eventId).toBe('event-1');
    expect(result.loading()).toBe(false);
  });

  it('retains later-window invitations when an earlier refresh fails without leaking across accounts', async () => {
    list
      .mockResolvedValueOnce(
        ok({ items: [], hasMore: false, syncStatus: 'ready' })
      )
      .mockResolvedValueOnce(
        ok({
          items: [16, 17, 18, 19, 20].map((day) => occurrence(day)),
          hasMore: false,
          syncStatus: 'ready',
        })
      );
    const { result, setUserId } = setup();
    await when(() => result.events().length === 5);
    const ids = result.events().map((event) => event.id);
    const firstWindow = client.getQueryCache().getAll()[0];

    list.mockRejectedValue(new Error('Refresh unavailable'));
    await client.refetchQueries({
      queryKey: firstWindow.queryKey,
      exact: true,
    });
    await when(() => Boolean(result.error()));
    expect(result.events().map((event) => event.id)).toEqual(ids);
    expect(result.findEvent(ids[0])?.eventId).toBe('event-16');
    expect(list).toHaveBeenCalledTimes(3);

    setUserId('macro|other@example.com');
    expect(result.events()).toEqual([]);
    expect(result.findEvent(ids[0])).toBeUndefined();
    await when(() => Boolean(result.error()));
    expect(result.events()).toEqual([]);
  });

  it("does not show another account's placeholder data after switching users", async () => {
    respond([1, 2, 3, 4, 5].map((day) => occurrence(day)));
    const { result, setUserId } = setup();
    await vi.waitFor(() => expect(result.events()).toHaveLength(5));
    list.mockImplementation(() => new Promise(() => {}));
    setUserId('macro|other@example.com');
    expect(result.events()).toEqual([]);
    expect(result.loading()).toBe(true);
  });
});

function cachedOccurrence(day: number, title: string) {
  const startsAt = new Date(2026, 8, 23 + day, 13).toISOString();
  const endsAt = new Date(2026, 8, 23 + day, 14).toISOString();
  const id = `cached-${day}`;
  const time = {
    __typename: 'GraphqlTimedEventTime' as const,
    startsAt,
    endsAt,
    timeZone: null,
  };
  return graphqlOccurrence({
    id: `${id}:${startsAt}`,
    eventId: id,
    occurrenceKey: startsAt,
    time,
    event: graphqlEvent({
      id,
      title,
      calendarId: source.id,
      sources: [],
      eventType: 'DEFAULT',
      recurrenceLines: [],
      attendees: [],
      time,
    }),
  });
}

/**
 * The agenda read from a current calendar cache, with REST as the server, and
 * the guest's cancellation: the server deletes the booking and pokes the tab.
 */
async function cachedAgendaWithBooking() {
  const meeting = cachedOccurrence(1, 'Standup');
  const booking = cachedOccurrence(2, 'Booking');
  const cache = fakeCalendarCache([meeting, booking]);
  cacheHost = cache.host;
  setActiveCalendarSyncController(cache.controller);
  let onServer = [meeting, booking];
  list.mockImplementation(async ({ start, end }) =>
    ok({
      items: onServer
        .filter(
          (occurrence) =>
            occurrence.time.__typename === 'GraphqlTimedEventTime' &&
            occurrence.time.startsAt < end &&
            occurrence.time.endsAt > start
        )
        .map(restItem),
      hasMore: false,
      syncStatus: 'ready',
    })
  );
  await cache.controller.runDelta();
  const { result } = setup();
  const titles = () => result.events().map((event) => event.title);
  await vi.waitFor(() => expect(titles()).toEqual(['Standup', 'Booking']));
  expect(list).not.toHaveBeenCalled();
  const cancelBooking = () => {
    onServer = [meeting];
    cache.deleteOnServer(booking.eventId);
    return invalidateCalendarOccurrences();
  };
  return { cache, titles, cancelBooking };
}

describe('upcoming calendar events from the calendar cache', () => {
  it('drops a booking the guest cancelled once the poke brings the cache forward', async () => {
    const { cache, titles, cancelBooking } = await cachedAgendaWithBooking();

    await cancelBooking();

    await vi.waitFor(() => expect(titles()).toEqual(['Standup']));
    expect(list).not.toHaveBeenCalled();
    cache.controller.dispose();
  });

  it('drops a booking the guest cancelled when the delta for the poke fails', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    const { cache, titles, cancelBooking } = await cachedAgendaWithBooking();

    cache.delta.mode = 'fail';
    await cancelBooking();

    await vi.waitFor(() => expect(titles()).toEqual(['Standup']));
    cache.controller.dispose();
    warn.mockRestore();
  });

  it('drops a booking the guest cancelled while the delta for the poke is held', async () => {
    const { cache, titles, cancelBooking } = await cachedAgendaWithBooking();
    vi.useFakeTimers();

    cache.delta.mode = 'hold';
    const poke = cancelBooking();
    await vi.advanceTimersByTimeAsync(2 * CACHE_READ_DEADLINE_MS);

    await vi.waitFor(() => expect(titles()).toEqual(['Standup']));
    cache.release();
    await poke;
    cache.controller.dispose();
  });

  it('bounds cache reads to the active window at N and 2N and ignores hydration writes', async () => {
    for (const total of [200, 400]) {
      for (const dispose of disposers.splice(0)) dispose();
      client.clear();
      const occurrences = Array.from({ length: total }, (_, index) => {
        const day = index < 20 ? (index % 10) + 1 : 20 + index;
        const item = cachedOccurrence(day, `Call-${index}`);
        return {
          ...item,
          id: `occ-${index}:${item.occurrenceKey}`,
          eventId: `cached-${index}`,
          overrideColorId: index === 0 ? '6' : null,
          event: { ...item.event, id: `cached-${index}` },
        };
      });
      const cache = fakeCalendarCache(occurrences);
      const hydrationListeners = new Set<
        Parameters<CacheHost['onCacheChanged']>[0]
      >();
      const subscribe = cache.host.onCacheChanged;
      cache.host.onCacheChanged = (listener, options) => {
        if (options?.includeHydration ?? true) {
          hydrationListeners.add(listener);
        }
        const unsubscribe = subscribe(listener, options);
        return () => {
          hydrationListeners.delete(listener);
          unsubscribe();
        };
      };
      cacheHost = cache.host;
      setActiveCalendarSyncController(cache.controller);
      await cache.controller.runDelta();

      const { result } = setup();
      await vi.waitFor(() => expect(result.events()).toHaveLength(20));
      expect(result.events()[0]?.color).toBe('#f4511e');

      const readSpy = vi.mocked(cache.host.readRecordsByKeys);
      expect(readSpy).toHaveBeenCalledTimes(1);
      expect(readSpy.mock.calls[0]?.[0].keys).toHaveLength(20);
      const { revision } = await readSpy.mock.results[0]!.value;

      readSpy.mockClear();
      for (const listener of hydrationListeners) listener(revision);
      await Promise.resolve();
      expect(readSpy).not.toHaveBeenCalled();

      cache.deleteOnServer('cached-0');
      await invalidateCalendarOccurrences();
      await vi.waitFor(() => expect(readSpy).toHaveBeenCalledTimes(1));
      expect(readSpy.mock.calls[0]?.[0].keys).toHaveLength(19);
      cache.controller.dispose();
    }
  });
});
