import { UNKNOWN_CACHE_GENERATION } from '@graphql-cache/generation-mirror';
import type { CacheGenerationChange } from '@graphql-cache/host/types';
import { CacheUnavailableError } from '@graphql-cache/host/worker-host';
import {
  type CacheHost,
  type CalendarRangeCacheArgs,
  validateRecordSelectionKeys,
} from '@graphql-cache/index';
import type { MutationSettlement } from '@graphql-cache/protocol';
import { NOOP_SPAN, type Span } from '@macro-inc/observability';
import type {
  CalendarEventFieldsFragment,
  CalendarMutationPayloadFieldsFragment,
  CalendarOccurrenceItemFieldsFragment,
} from '@service-storage/graphql/generated/graphql';
import { type Client, CombinedError } from '@urql/core';
import { GraphQLError } from 'graphql';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  CalendarMutationError,
  committedEvent,
  createdCalendarEventId,
  createdCalendarOccurrence,
  executeGraphqlCreate,
  executeGraphqlDelete,
  executeGraphqlInviteGuests,
  executeGraphqlRsvp,
  executeGraphqlSetCalendarColor,
  executeGraphqlUpdate,
  isCalendarEventCreating,
  isCalendarOccurrenceMoving,
  onCalendarEventCreated,
  onCalendarOccurrenceMoved,
  trackCalendarCreateSettlements,
} from '../mutations';
import { attendee, graphqlEvent, graphqlOccurrence } from './fixtures';

vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: vi.fn(),
  getGraphqlSoupCacheHost: vi.fn(),
}));

const DISPOSITION = 'normalizedCacheMutationDisposition';
const OPTIMISTIC = 'normalizedCacheOptimistic';
const ENQUEUED = 'normalizedCacheOptimisticEnqueued';

/** `gave-up`: the queue stopped retrying a write that answered no data and no error. */
type Disposition = 'committed' | 'queued' | 'failed' | 'gave-up';

interface OptimisticContext {
  uuid: string;
  optimisticResponse: Record<string, Record<string, unknown>>;
  identityBindings?: unknown[];
  uncertainCalendarEventKeys?: string[];
  clientMetadata?: Record<string, unknown>;
}

function fakeHost(
  event: CalendarEventFieldsFragment | undefined,
  occurrences: CalendarOccurrenceItemFieldsFragment[]
) {
  const records = new Map<string, unknown>([
    ...(event ? [[`GraphqlCalendarEvent:${event?.id}`, event] as const] : []),
    ...occurrences.map(
      (occurrence) =>
        [`GraphqlCalendarOccurrence:${occurrence.id}`, occurrence] as const
    ),
  ]);
  const settlementListeners = new Set<
    (settlement: MutationSettlement) => void
  >();
  const generationListeners = new Set<
    (change: CacheGenerationChange) => void
  >();
  return {
    calendarRange: vi.fn(async (args: CalendarRangeCacheArgs) => ({
      kind: 'range' as const,
      revision: '1' as never,
      occurrenceKeys: occurrences
        .filter(
          (occurrence) =>
            `GraphqlCalendarEvent:${occurrence.eventId}` === args.eventKey
        )
        .map((occurrence) => `GraphqlCalendarOccurrence:${occurrence.id}`),
      gaps: [],
      freshness: 'fresh' as const,
      uncertainEventKeys: [],
      optimistic: false,
      watermark: null,
    })),
    calendarCommit: vi.fn(async () => ({
      kind: 'committed' as const,
      revision: '2' as never,
      changed: [],
    })),
    // Bounded like the worker and native hosts.
    readRecordsByKeys: vi.fn(async ({ keys }: { keys: string[] }) => ({
      revision: '1' as never,
      records: validateRecordSelectionKeys(keys).flatMap((recordKey) => {
        const record = records.get(recordKey);
        return record ? [{ recordKey, record }] : [];
      }),
    })),
    onMutationSettled: (listener: (settlement: MutationSettlement) => void) => {
      settlementListeners.add(listener);
      return () => settlementListeners.delete(listener);
    },
    onCacheGenerationChanged: (
      listener: (change: CacheGenerationChange) => void
    ) => {
      generationListeners.add(listener);
      return () => generationListeners.delete(listener);
    },
    /** Pushes a settlement as the cache does, to every listener. */
    settle(settlement: MutationSettlement) {
      for (const listener of [...settlementListeners]) listener(settlement);
    },
    resetQueue() {
      for (const listener of [...generationListeners])
        listener({ storage: 'reset', queue: 'reset' });
    },
    listeners: () => settlementListeners.size + generationListeners.size,
  };
}

function fakeClient(
  disposition: Disposition,
  payload?: Partial<CalendarMutationPayloadFieldsFragment>,
  beforeResult?: () => void,
  generation?: string
) {
  const calls: Array<{
    variables: { input: Record<string, unknown> };
    optimistic: OptimisticContext;
  }> = [];
  const client = {
    mutation: (
      _document: unknown,
      variables: { input: Record<string, unknown> },
      context: Record<string, OptimisticContext>
    ) => {
      calls.push({ variables, optimistic: context[OPTIMISTIC]! });
      const enqueued = (context as Record<string, unknown>)[ENQUEUED];
      if (typeof enqueued === 'function') enqueued();
      beforeResult?.();
      const field = Object.keys(
        context[OPTIMISTIC]!.optimisticResponse
      )[0] as string;
      return {
        toPromise: async () => ({
          operation: {
            context: {
              ...context,
              ...(generation ? { cacheSessionGeneration: generation } : {}),
            },
          },
          data:
            disposition === 'failed' || disposition === 'gave-up'
              ? undefined
              : {
                  [field]: {
                    __typename: 'GraphqlCalendarMutationPayload',
                    event: null,
                    occurrences: [],
                    deletedEventId: null,
                    ...payload,
                  },
                },
          error:
            disposition === 'failed'
              ? new CombinedError({
                  graphQLErrors: [
                    new GraphQLError('this calendar is read-only', {
                      extensions: { code: 'read_only', retryable: false },
                    }),
                  ],
                })
              : undefined,
          extensions: {
            [DISPOSITION]:
              disposition === 'queued'
                ? { kind: 'queued', transactionId: 'tx-1' }
                : disposition === 'failed' || disposition === 'gave-up'
                  ? { kind: 'permanently-failed' }
                  : { kind: 'committed' },
          },
        }),
      };
    },
    query: () => ({
      toPromise: async () => ({
        data: {
          user: {
            id: 'user-1',
            calendars: [
              {
                __typename: 'GraphqlCalendar',
                id: 'calendar-1',
                linkId: 'link-1',
                emailAddress: 'me@example.com',
                name: 'Primary',
                color: null,
                isPrimary: true,
                isWritable: true,
                isSubscription: false,
                syncError: null,
                defaultReminders: [],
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
              },
            ],
          },
        },
      }),
    }),
  };
  return { calls, client: client as unknown as Client };
}

const response = (call: { optimistic: OptimisticContext }) =>
  Object.values(call.optimistic.optimisticResponse)[0] as {
    event?: Partial<CalendarEventFieldsFragment>;
    occurrences: Array<Partial<CalendarOccurrenceItemFieldsFragment>>;
  };

const instance = (day: number, overrides = {}) =>
  graphqlOccurrence({
    id: `event-1:2026-10-0${day}T09:00:00+00:00`,
    occurrenceKey: `2026-10-0${day}T09:00:00+00:00`,
    ...overrides,
  });

describe('executeGraphqlRsvp', () => {
  it('answers the series and every instance carrying its own attendee list', async () => {
    const declined = instance(6, {
      overrideAttendees: [attendee('me@example.com', 'DECLINED')],
    });
    const host = fakeHost(graphqlEvent(), [instance(5), declined]);
    const { calls, client } = fakeClient('committed');

    await executeGraphqlRsvp(
      host,
      { eventId: 'event-1', response: 'accepted' },
      client
    );

    const [call] = calls;
    expect(call?.variables.input).toEqual({
      eventId: 'event-1',
      response: 'ACCEPTED',
    });
    const optimistic = response(call!);
    expect(optimistic.event?.attendees?.[0]?.responseStatus).toBe('ACCEPTED');
    expect(optimistic.occurrences).toEqual([
      {
        __typename: 'GraphqlCalendarOccurrence',
        id: declined.id,
        overrideAttendees: [attendee('me@example.com', 'ACCEPTED')],
      },
    ]);
  });

  it('records an instance answer on that instance alone and coalesces repeats', async () => {
    const host = fakeHost(graphqlEvent(), [instance(5), instance(6)]);
    const { calls, client } = fakeClient('queued');
    const args = {
      eventId: 'event-1',
      response: 'declined' as const,
      scope: 'this_event' as const,
      recurrenceId: 'r6',
      occurrenceKey: '2026-10-06T09:00:00+00:00',
    };

    const outcome = await executeGraphqlRsvp(host, args, client);
    await executeGraphqlRsvp(host, { ...args, response: 'accepted' }, client);

    expect(outcome).toEqual({ kind: 'queued' });
    const optimistic = response(calls[0]!);
    expect(optimistic.event).toBeUndefined();
    expect(optimistic.occurrences).toEqual([
      expect.objectContaining({
        id: 'event-1:2026-10-06T09:00:00+00:00',
        overrideAttendees: [attendee('me@example.com', 'DECLINED')],
      }),
    ]);
    expect(calls[0]?.variables.input).toMatchObject({
      scope: 'THIS_EVENT',
      recurrenceId: 'r6',
    });
    expect(calls[1]?.optimistic.uuid).toBe(calls[0]?.optimistic.uuid);
    expect(host.calendarCommit).not.toHaveBeenCalled();
  });
});

describe('executeGraphqlSetCalendarColor', () => {
  const change = { calendarId: 'calendar-1', color: '#5c8aee' };

  it('reports a save the queue still holds as queued', async () => {
    await expect(
      executeGraphqlSetCalendarColor(change, fakeClient('queued').client)
    ).resolves.toEqual({ kind: 'queued' });
  });

  it('fails a save the queue gave up on, even without an error', async () => {
    await expect(
      executeGraphqlSetCalendarColor(change, fakeClient('gave-up').client)
    ).rejects.toThrow();
  });
});

describe('executeGraphqlInviteGuests', () => {
  it('adds guests to the series and every instance carrying its own attendee list', async () => {
    const declined = instance(6, {
      overrideAttendees: [attendee('me@example.com', 'DECLINED')],
    });
    const host = fakeHost(graphqlEvent(), [instance(5), declined]);
    const { calls, client } = fakeClient('committed');

    await executeGraphqlInviteGuests(
      host,
      {
        eventId: 'event-1',
        guests: [
          { email: 'dana@example.com', optional: true },
          { email: 'ME@example.com' },
        ],
      },
      client
    );

    const [call] = calls;
    expect(call?.variables.input).toEqual({
      eventId: 'event-1',
      guests: [
        { email: 'dana@example.com', optional: true },
        { email: 'ME@example.com', optional: false },
      ],
      scope: 'ALL',
    });
    const optimistic = response(call!);
    const dana = {
      ...attendee('dana@example.com', 'NEEDS_ACTION'),
      isOptional: true,
    };
    expect(optimistic.event?.attendees).toEqual([
      attendee('me@example.com', 'NEEDS_ACTION'),
      dana,
    ]);
    expect(optimistic.occurrences).toEqual([
      {
        __typename: 'GraphqlCalendarOccurrence',
        id: declined.id,
        overrideAttendees: [attendee('me@example.com', 'DECLINED'), dana],
      },
    ]);
  });

  it('adds guests to one instance alone', async () => {
    const host = fakeHost(graphqlEvent(), [instance(5), instance(6)]);
    const { calls, client } = fakeClient('committed');

    await executeGraphqlInviteGuests(
      host,
      {
        eventId: 'event-1',
        guests: [{ email: 'dana@example.com' }],
        scope: 'this_event',
        recurrenceId: 'r6',
        occurrenceKey: '2026-10-06T09:00:00+00:00',
      },
      client
    );

    const optimistic = response(calls[0]!);
    expect(optimistic.event).toBeUndefined();
    expect(optimistic.occurrences).toEqual([
      expect.objectContaining({
        id: 'event-1:2026-10-06T09:00:00+00:00',
        overrideAttendees: [
          attendee('me@example.com', 'NEEDS_ACTION'),
          attendee('dana@example.com', 'NEEDS_ACTION'),
        ],
      }),
    ]);
    expect(calls[0]?.variables.input).toMatchObject({
      scope: 'THIS_EVENT',
      recurrenceId: 'r6',
    });
  });
});

describe('executeGraphqlUpdate', () => {
  it('moves a standalone event and its occurrence', async () => {
    const event = graphqlEvent({ recurrenceLines: [] });
    const host = fakeHost(event, [instance(6)]);
    const { calls, client } = fakeClient('committed');

    await executeGraphqlUpdate(
      host,
      {
        eventId: 'event-1',
        patch: {
          title: 'Moved',
          time: {
            kind: 'timed',
            startsAt: '2026-10-07T10:00:00Z',
            endsAt: '2026-10-07T10:30:00Z',
          },
        },
      },
      client
    );

    const [call] = calls;
    const optimistic = response(call!);
    expect(optimistic.event?.title).toBe('Moved');
    expect(optimistic.event?.sources?.[0]?.title).toBe('Moved');
    expect(optimistic.event?.sources?.[1]?.title).toBe('Team standup');
    expect(optimistic.occurrences).toEqual([
      {
        __typename: 'GraphqlCalendarOccurrence',
        id: 'event-1:2026-10-06T09:00:00+00:00',
        time: {
          __typename: 'GraphqlTimedEventTime',
          startsAt: '2026-10-07T10:00:00+00:00',
          endsAt: '2026-10-07T10:30:00+00:00',
          timeZone: null,
        },
      },
    ]);
    expect(call?.variables.input).toMatchObject({
      eventId: 'event-1',
      title: 'Moved',
      time: {
        timed: {
          startsAt: '2026-10-07T10:00:00Z',
          endsAt: '2026-10-07T10:30:00Z',
        },
      },
    });
    expect(call?.optimistic.uncertainCalendarEventKeys).toBeUndefined();
  });

  it.each([
    ['a standalone event', { eventId: 'event-1' }, []],
    [
      'one occurrence of a series',
      {
        eventId: 'event-1',
        scope: 'this_event' as const,
        recurrenceId: 'r6',
        occurrenceKey: '2026-10-06T09:00:00+00:00',
      },
      ['RRULE:FREQ=DAILY'],
    ],
  ])(
    'gives a moved occurrence of %s no time zone, as the server’s carry none',
    async (_, target, recurrenceLines) => {
      const host = fakeHost(graphqlEvent({ recurrenceLines }), [instance(6)]);
      const { calls, client } = fakeClient('committed');
      const time = {
        kind: 'timed' as const,
        startsAt: '2026-10-07T10:00:00Z',
        endsAt: '2026-10-07T10:30:00Z',
        timeZone: 'America/New_York',
      };

      await executeGraphqlUpdate(host, { ...target, patch: { time } }, client);

      const [call] = calls;
      expect(response(call!).occurrences).toEqual([
        expect.objectContaining({
          id: 'event-1:2026-10-06T09:00:00+00:00',
          time: {
            __typename: 'GraphqlTimedEventTime',
            startsAt: '2026-10-07T10:00:00+00:00',
            endsAt: '2026-10-07T10:30:00+00:00',
            timeZone: null,
          },
        }),
      ]);
      expect(call?.variables.input).toMatchObject({
        time: { timed: { timeZone: 'America/New_York' } },
      });
    }
  );

  it('leaves recurring instances in place and marks the series uncertain', async () => {
    const host = fakeHost(graphqlEvent(), [instance(6)]);
    const { calls, client } = fakeClient('committed');

    await executeGraphqlUpdate(
      host,
      {
        eventId: 'event-1',
        patch: {
          time: {
            kind: 'timed',
            startsAt: '2026-10-07T10:00:00Z',
            endsAt: '2026-10-07T10:30:00Z',
          },
        },
      },
      client
    );

    expect(response(calls[0]!).occurrences).toEqual([]);
    expect(calls[0]?.optimistic.uncertainCalendarEventKeys).toEqual([
      'GraphqlCalendarEvent:event-1',
    ]);
  });

  it('patches only the addressed copy of a multi-calendar event', async () => {
    const host = fakeHost(graphqlEvent(), []);
    const { calls, client } = fakeClient('committed');

    await executeGraphqlUpdate(
      host,
      {
        eventId: 'event-1',
        calendarId: 'calendar-2',
        patch: { title: 'Mine' },
      },
      client
    );

    const optimistic = response(calls[0]!);
    expect(optimistic.event?.title).toBe('Standup');
    expect(optimistic.event?.sources?.[1]?.title).toBe('Mine');
  });

  it('writes a one-occurrence patch as that occurrence’s exception', async () => {
    const host = fakeHost(graphqlEvent(), [instance(5), instance(6)]);
    const { calls, client } = fakeClient('committed');

    await executeGraphqlUpdate(
      host,
      {
        eventId: 'event-1',
        scope: 'this_event',
        recurrenceId: 'r6',
        occurrenceKey: '2026-10-06T09:00:00+00:00',
        patch: { title: 'Just today', location: '' },
      },
      client
    );

    const optimistic = response(calls[0]!);
    expect(optimistic.event).toBeUndefined();
    expect(optimistic.occurrences).toEqual([
      {
        __typename: 'GraphqlCalendarOccurrence',
        id: 'event-1:2026-10-06T09:00:00+00:00',
        overrideTitle: 'Just today',
        overrideLocation: '',
      },
    ]);
  });

  it.each([undefined, '00000000-0000-4000-8000-000000000123'])(
    'replaces the event’s occurrences with the committed answer stamped %s',
    async (generation) => {
      const host = fakeHost(graphqlEvent(), [instance(6)]);
      const moved = instance(7);
      const removed = { ...instance(6), isCancelled: true };
      const { client } = fakeClient(
        'committed',
        {
          event: graphqlEvent({ title: 'Moved' }),
          occurrences: [moved, removed],
        },
        undefined,
        generation
      );

      const outcome = await executeGraphqlUpdate(
        host,
        { eventId: 'event-1', patch: { title: 'Moved' } },
        client
      );

      expect(host.calendarCommit).toHaveBeenCalledWith(
        {
          replacedEvents: [
            {
              eventKey: 'GraphqlCalendarEvent:event-1',
              occurrenceKeys: [`GraphqlCalendarOccurrence:${moved.id}`],
            },
          ],
        },
        generation ?? UNKNOWN_CACHE_GENERATION
      );
      expect(committedEvent(outcome)?.title).toBe('Moved');
    }
  );

  it('surfaces a rejection with its code', async () => {
    const host = fakeHost(graphqlEvent(), []);
    const { client } = fakeClient('failed');

    const failure = executeGraphqlUpdate(
      host,
      { eventId: 'event-1', patch: { title: 'Nope' } },
      client
    );

    await expect(failure).rejects.toBeInstanceOf(CalendarMutationError);
    await expect(failure).rejects.toMatchObject({
      message: 'this calendar is read-only',
      code: 'read_only',
      retryable: false,
    });
    expect(host.calendarCommit).not.toHaveBeenCalled();
  });
});

describe('executeGraphqlUpdate moving an occurrence', () => {
  const key = (day: number) => `2026-10-0${day}T09:00:00+00:00`;
  const at = (day: number, hour = 9) => ({
    kind: 'timed' as const,
    startsAt: `2026-10-0${day}T${String(hour).padStart(2, '0')}:00:00Z`,
    endsAt: `2026-10-0${day}T${String(hour + 1).padStart(2, '0')}:00:00Z`,
  });
  const timeRecord = (day: number, hour: number) => ({
    __typename: 'GraphqlTimedEventTime' as const,
    startsAt: `2026-10-0${day}T${String(hour).padStart(2, '0')}:00:00+00:00`,
    endsAt: `2026-10-0${day}T${String(hour + 1).padStart(2, '0')}:00:00+00:00`,
    timeZone: null,
  });
  const moves: Array<() => void> = [];
  afterEach(() => {
    for (const stop of moves.splice(0)) stop();
  });

  /** Every move announced to a listener, in order; `undefined` ends a move. */
  function listen() {
    const announced: Array<unknown> = [];
    moves.push(onCalendarOccurrenceMoved((move) => announced.push(move)));
    return announced;
  }

  it('announces the occurrence a standalone event’s answer puts in place of the moved one', async () => {
    const event = graphqlEvent({ recurrenceLines: [] });
    const host = fakeHost(event, [instance(6)]);
    const answered = instance(7, { time: timeRecord(7, 9) });
    let movingWhileSent = false;
    const { client } = fakeClient(
      'committed',
      { event, occurrences: [answered, { ...instance(6), isCancelled: true }] },
      () => {
        movingWhileSent = isCalendarOccurrenceMoving('event-1', key(6));
      }
    );
    const announced = listen();
    let announcedAtCommit: unknown[] = [];
    host.calendarCommit.mockImplementationOnce(async () => {
      announcedAtCommit = [...announced];
      return { kind: 'committed', revision: '2' as never, changed: [] };
    });

    await executeGraphqlUpdate(
      host,
      { eventId: 'event-1', patch: { time: at(7) } },
      client
    );

    const move = {
      from: { eventId: 'event-1', occurrenceKey: key(6) },
      to: { eventId: 'event-1', occurrenceKey: key(7) },
    };
    expect(movingWhileSent).toBe(true);
    // Open details know where the occurrence went before it leaves the page.
    expect(announcedAtCommit).toEqual([move]);
    expect(announced).toEqual([move, undefined]);
    expect(isCalendarOccurrenceMoving('event-1', key(6))).toBe(false);
  });

  it('announces nothing for a resize, which keeps the occurrence', async () => {
    const event = graphqlEvent({ recurrenceLines: [] });
    const host = fakeHost(event, [instance(3)]);
    const { client } = fakeClient('committed', {
      event,
      occurrences: [instance(3, { time: timeRecord(3, 9) })],
    });
    const announced = listen();

    await executeGraphqlUpdate(
      host,
      {
        eventId: 'event-1',
        patch: {
          time: {
            kind: 'timed',
            startsAt: '2026-10-03T09:00:00Z',
            endsAt: '2026-10-03T11:00:00Z',
          },
        },
      },
      client
    );

    expect(announced).toEqual([undefined]);
  });

  it.each([
    [
      'a series moved as a whole',
      graphqlEvent(),
      'committed' as const,
      [instance(4, { time: timeRecord(4, 10) })],
    ],
    [
      'an answer with more than one occurrence',
      graphqlEvent({ recurrenceLines: [] }),
      'committed' as const,
      [instance(4, { time: timeRecord(4, 10) }), instance(5)],
    ],
    [
      'an answer the queue holds',
      graphqlEvent({ recurrenceLines: [] }),
      'queued' as const,
      [],
    ],
    [
      'a refused move',
      graphqlEvent({ recurrenceLines: [] }),
      'failed' as const,
      [],
    ],
  ])(
    'announces no replacement for %s, so open details close as before',
    async (_, event, disposition, occurrences) => {
      const host = fakeHost(event, [instance(4)]);
      const { client } = fakeClient(disposition, { event, occurrences });
      const announced = listen();

      await executeGraphqlUpdate(
        host,
        { eventId: 'event-1', patch: { time: at(4, 10) } },
        client
      ).catch(() => undefined);

      expect(announced.filter((move) => move !== undefined)).toEqual([]);
      expect(isCalendarOccurrenceMoving('event-1', key(4))).toBe(false);
    }
  );

  it('keeps one occurrence of a series moved alone under its original start', async () => {
    const event = graphqlEvent();
    const moved = instance(8, { recurrenceId: key(8) });
    const host = fakeHost(event, [
      instance(7, { recurrenceId: key(7) }),
      moved,
    ]);
    const { client } = fakeClient('committed', {
      event,
      occurrences: [
        instance(7, { recurrenceId: key(7) }),
        { ...moved, time: timeRecord(8, 11) },
      ],
    });
    const announced = listen();

    await executeGraphqlUpdate(
      host,
      {
        eventId: 'event-1',
        scope: 'this_event',
        recurrenceId: key(8),
        occurrenceKey: key(8),
        patch: { time: at(8, 11) },
      },
      client
    );

    // The server keys an instance by its original start, so its details
    // stay on the occurrence they show.
    expect(announced).toEqual([]);
    expect(isCalendarOccurrenceMoving('event-1', key(8))).toBe(false);
  });

  it('holds the moved occurrence while either of two moves of it is answered', async () => {
    const event = graphqlEvent({ recurrenceLines: [] });
    const host = fakeHost(event, [instance(2)]);
    const first = fakeClient('committed', {
      event,
      occurrences: [instance(3, { time: timeRecord(3, 9) })],
    });
    let release!: () => void;
    const held = new Promise<void>((resolve) => {
      release = resolve;
    });
    const fake = first.client as unknown as {
      mutation: (...args: unknown[]) => { toPromise: () => Promise<unknown> };
    };
    const slow = {
      ...fake,
      mutation: (...args: unknown[]) => {
        const sent = fake.mutation(...args);
        return {
          toPromise: async () => {
            await held;
            return sent.toPromise();
          },
        };
      },
    } as unknown as Client;

    const answered = executeGraphqlUpdate(
      host,
      { eventId: 'event-1', patch: { time: at(3) } },
      slow
    );
    await vi.waitFor(() =>
      expect(isCalendarOccurrenceMoving('event-1', key(2))).toBe(true)
    );
    // A second move behind the first is held by the queue and returns at once.
    await executeGraphqlUpdate(
      host,
      { eventId: 'event-1', patch: { time: at(4) } },
      fakeClient('queued').client
    );

    expect(isCalendarOccurrenceMoving('event-1', key(2))).toBe(true);
    release();
    await answered;
    expect(isCalendarOccurrenceMoving('event-1', key(2))).toBe(false);
  });

  it('saves the move when a listener fails', async () => {
    const event = graphqlEvent({ recurrenceLines: [] });
    const host = fakeHost(event, [instance(1)]);
    const { client } = fakeClient('committed', {
      event,
      occurrences: [instance(2, { time: timeRecord(2, 9) })],
    });
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    moves.push(
      onCalendarOccurrenceMoved(() => {
        throw new Error('listener failed');
      })
    );

    const outcome = await executeGraphqlUpdate(
      host,
      { eventId: 'event-1', patch: { time: at(2) } },
      client
    );

    expect(outcome.kind).toBe('committed');
    expect(warn).toHaveBeenCalled();
    warn.mockRestore();
  });
});

describe('executeGraphqlDelete', () => {
  it('cancels the occurrence and everything after it', async () => {
    const host = fakeHost(graphqlEvent(), [
      instance(5),
      instance(6),
      instance(7),
    ]);
    const { calls, client } = fakeClient('committed');

    await executeGraphqlDelete(
      host,
      {
        eventId: 'event-1',
        scope: 'this_and_following',
        recurrenceId: 'r6',
        occurrenceKey: '2026-10-06T09:00:00+00:00',
      },
      { client }
    );

    expect(response(calls[0]!).occurrences.map((o) => o.id)).toEqual([
      'event-1:2026-10-06T09:00:00+00:00',
      'event-1:2026-10-07T09:00:00+00:00',
    ]);
    expect(calls[0]?.variables.input).toMatchObject({
      scope: 'THIS_AND_FOLLOWING',
    });
  });

  it('cancels one occurrence of a series cached past one selection page', async () => {
    const occurrences = Array.from({ length: 600 }, (_, day) => {
      const startsAt = new Date(Date.UTC(2026, 0, 1 + day, 9)).toISOString();
      return graphqlOccurrence({
        id: `event-1:${startsAt}`,
        occurrenceKey: startsAt,
      });
    });
    const host = fakeHost(graphqlEvent(), occurrences);
    const { calls, client } = fakeClient('committed');

    await executeGraphqlDelete(
      host,
      {
        eventId: 'event-1',
        scope: 'this_event',
        recurrenceId: 'r600',
        occurrenceKey: '2027-08-23T09:00:00.000Z',
      },
      { client }
    );

    expect(response(calls[0]!).occurrences).toEqual([
      {
        __typename: 'GraphqlCalendarOccurrence',
        id: 'event-1:2027-08-23T09:00:00.000Z',
        isCancelled: true,
      },
    ]);
  });

  it('drops one copy of a multi-calendar event and re-projects the next', async () => {
    const host = fakeHost(graphqlEvent(), [instance(6)]);
    const { calls, client } = fakeClient('committed');

    await executeGraphqlDelete(host, { eventId: 'event-1' }, { client });

    const optimistic = response(calls[0]!);
    expect(optimistic.occurrences).toEqual([]);
    expect(optimistic.event?.title).toBe('Team standup');
    expect(optimistic.event?.calendarId).toBe('calendar-2');
    expect(optimistic.event?.sources).toHaveLength(1);
  });

  it('cancels every cached occurrence of a single-copy event', async () => {
    const event = graphqlEvent();
    const host = fakeHost({ ...event, sources: event.sources.slice(0, 1) }, [
      instance(5),
      instance(6),
    ]);
    const { calls, client } = fakeClient('committed', {
      deletedEventId: 'event-1',
    });

    await executeGraphqlDelete(host, { eventId: 'event-1' }, { client });

    expect(
      response(calls[0]!).occurrences.every((o) => o.isCancelled === true)
    ).toBe(true);
    expect(response(calls[0]!).occurrences).toHaveLength(2);
    expect(host.calendarCommit).toHaveBeenCalledWith(
      {
        deletedEventKeys: ['GraphqlCalendarEvent:event-1'],
      },
      UNKNOWN_CACHE_GENERATION
    );
  });
  describe('held by the queue', () => {
    const refusal = (mutationUuid: string | undefined) => ({
      mutationUuid,
      transactionId: 'tx-1',
      status: 'permanently-failed' as const,
      error: '[GraphQL] this calendar is read-only',
      errorCode: 'read_only',
    });

    async function queuedDelete(
      beforeResult?: (host: ReturnType<typeof fakeHost>, uuid: string) => void
    ) {
      const host = fakeHost(graphqlEvent(), [instance(6)]);
      const { calls, client } = fakeClient('queued', undefined, () =>
        beforeResult?.(host, calls[0]!.optimistic.uuid)
      );
      const outcome = await executeGraphqlDelete(
        host,
        { eventId: 'event-1' },
        { client }
      );
      if (outcome.kind !== 'queued') throw new Error('delete was not queued');
      return { host, outcome, uuid: calls[0]!.optimistic.uuid };
    }

    it('reports the server refusing it after the call returned', async () => {
      const { host, outcome, uuid } = await queuedDelete();

      host.settle(refusal('another write'));
      host.settle(refusal(uuid));

      await expect(outcome.answer).resolves.toEqual({
        kind: 'refused',
        error: expect.objectContaining({
          message: 'this calendar is read-only',
          code: 'read_only',
        }),
      });
      expect(outcome.mutationUuid).toBe(uuid);
      expect(host.listeners()).toBe(0);
    });

    it('reports a refusal the queue settled before the call returned', async () => {
      const { outcome } = await queuedDelete((host, uuid) =>
        host.settle(refusal(uuid))
      );

      await expect(outcome.answer).resolves.toMatchObject({ kind: 'refused' });
    });

    it('reports a commit', async () => {
      const { host, outcome, uuid } = await queuedDelete();

      host.settle({
        mutationUuid: uuid,
        transactionId: 'tx-1',
        status: 'committed',
      });

      await expect(outcome.answer).resolves.toEqual({ kind: 'committed' });
    });

    it('counts a replay that finds the event already deleted as done', async () => {
      const { host, outcome, uuid } = await queuedDelete();

      host.settle({
        ...refusal(uuid),
        error: '[GraphQL] calendar event was not found',
        errorCode: 'not_found',
      });

      await expect(outcome.answer).resolves.toEqual({ kind: 'gone' });
    });

    it('puts a failure of the queue’s own in plain words', async () => {
      const { host, outcome, uuid } = await queuedDelete();

      host.settle({
        ...refusal(uuid),
        error:
          '[GraphQL] Mutation stopped after 10 server failures: [Network] Internal Server Error',
        errorCode: 'MUTATION_RETRY_EXHAUSTED',
      });

      const answer = await outcome.answer;
      if (answer.kind !== 'refused') throw new Error('delete was not refused');
      expect(answer.error.code).toBe('MUTATION_RETRY_EXHAUSTED');
      expect(answer.error.message).not.toMatch(/Mutation stopped|\[/);
    });

    it('claims no answer once the queue may have lost it', async () => {
      const { host, outcome } = await queuedDelete();

      host.resetQueue();

      await expect(outcome.answer).resolves.toEqual({ kind: 'unknown' });
      expect(host.listeners()).toBe(0);
    });
  });

  it('hands its trace to the queue, so a replay joins it', async () => {
    const traceparent =
      '00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01';
    const trace: Span = Object.assign(Object.create(NOOP_SPAN), {
      traceparent: () => traceparent,
    });
    const { client, calls } = fakeClient('queued');

    await executeGraphqlDelete(
      fakeHost(graphqlEvent(), [instance(6)]),
      { eventId: 'event-1' },
      { client, trace }
    );

    expect(calls[0]?.optimistic.clientMetadata).toEqual({
      admissionTraceparent: traceparent,
    });
  });

  it('stops listening for a later answer once the server answers', async () => {
    const committed = fakeHost(graphqlEvent(), [instance(6)]);
    await executeGraphqlDelete(
      committed,
      { eventId: 'event-1' },
      { client: fakeClient('committed').client }
    );
    const refused = fakeHost(graphqlEvent(), [instance(6)]);
    await expect(
      executeGraphqlDelete(
        refused,
        { eventId: 'event-1' },
        { client: fakeClient('failed').client }
      )
    ).rejects.toMatchObject({ code: 'read_only' });

    expect(committed.listeners() + refused.listeners()).toBe(0);
  });
});

describe('executeGraphqlCreate', () => {
  beforeEach(() => vi.clearAllMocks());

  it.each(['google_meet', 'microsoft_teams'] as const)(
    'shows a %s event at once under its idempotency key',
    async (conference) => {
      const { calls, client } = fakeClient('committed', {
        event: graphqlEvent({ id: 'server-1', title: 'Lunch' }),
      });

      const { event } = await executeGraphqlCreate(
        {
          title: 'Lunch',
          conference,
          time: {
            kind: 'timed',
            startsAt: '2026-10-07T12:00:00Z',
            endsAt: '2026-10-07T13:00:00Z',
          },
          attendees: [{ email: 'guest@example.com' }],
        },
        client
      );

      const [call] = calls;
      const clientId = call?.optimistic.uuid;
      expect(call?.variables.input.idempotencyKey).toBe(clientId);
      expect(call?.variables.input.conference).toBe(conference.toUpperCase());
      const optimistic = response(call!);
      expect(optimistic.event).toMatchObject({
        id: clientId,
        linkId: 'link-1',
        calendarId: 'calendar-1',
        title: 'Lunch',
        status: 'CONFIRMED',
      });
      expect(optimistic.occurrences).toEqual([
        expect.objectContaining({
          id: `${clientId}:2026-10-07T12:00:00+00:00`,
          eventId: clientId,
          linkId: 'link-1',
          isCancelled: false,
        }),
      ]);
      expect(call?.optimistic.identityBindings).toEqual([
        {
          localKey: `GraphqlCalendarEvent:${clientId}`,
          responsePath: ['createCalendarEvent', 'event'],
          referenceFields: ['GraphqlCalendarOccurrence.eventId'],
        },
      ]);
      expect(event?.id).toBe('server-1');
    }
  );

  it('asks the server for a Macro call only when the create requests one', async () => {
    const { calls, client } = fakeClient('committed', {
      event: graphqlEvent({ id: 'server-1', title: 'Lunch' }),
    });
    const time = {
      kind: 'allDay' as const,
      startDate: '2026-10-07',
      endDate: '2026-10-08',
    };

    await executeGraphqlCreate(
      { title: 'Lunch', time, macroCall: true },
      client
    );
    await executeGraphqlCreate({ title: 'Lunch', time }, client);

    expect(calls[0]?.variables.input.macroCall).toBe(true);
    expect(calls[1]?.variables.input).not.toHaveProperty('macroCall');
  });

  it('marks a recurring create uncertain', async () => {
    const { calls, client } = fakeClient('committed', {
      event: graphqlEvent({ id: 'server-1' }),
    });

    await executeGraphqlCreate(
      {
        title: 'Weekly',
        recurrenceLines: ['RRULE:FREQ=WEEKLY'],
        time: {
          kind: 'allDay',
          startDate: '2026-10-07',
          endDate: '2026-10-08',
        },
      },
      client
    );

    const clientId = calls[0]?.optimistic.uuid;
    expect(calls[0]?.optimistic.uncertainCalendarEventKeys).toEqual([
      `GraphqlCalendarEvent:${clientId}`,
    ]);
  });

  it('holds writes to a queued event until its create settles', async () => {
    let settle: ((settlement: MutationSettlement) => void) | undefined;
    const untrack = trackCalendarCreateSettlements({
      onMutationSettled: (callback) => {
        settle = callback;
        return () => {};
      },
      readRecordsByKeys: vi.fn(async () => ({
        revision: '1' as never,
        records: [],
      })),
    });
    const { client } = fakeClient('queued');
    const { outcome, event } = await executeGraphqlCreate(
      {
        title: 'Offline',
        time: {
          kind: 'allDay',
          startDate: '2026-10-07',
          endDate: '2026-10-08',
        },
      },
      client
    );
    if (!event) throw new Error('queued create did not return an event');
    const host = fakeHost(undefined, []);

    expect(outcome).toEqual({ kind: 'queued' });
    await expect(
      executeGraphqlUpdate(
        host,
        { eventId: event?.id, patch: { title: 'Renamed' } },
        fakeClient('committed').client
      )
    ).rejects.toMatchObject({ code: 'not_found' });

    settle?.({
      mutationUuid: event?.id,
      transactionId: 'tx-1',
      status: 'permanently-failed',
      error: 'refused',
    });
    await expect(
      executeGraphqlUpdate(
        host,
        { eventId: event?.id, patch: { title: 'Renamed' } },
        fakeClient('committed').client
      )
    ).resolves.toMatchObject({ kind: 'committed' });
    untrack();
  });

  it.each([
    [
      'refusal',
      {
        status: 'permanently-failed',
        error: '[GraphQL] the calendar mutation failed transiently; try again',
        errorCode: 'retryable',
      },
      {
        kind: 'refused',
        error: {
          code: 'retryable',
          message: 'the calendar mutation failed transiently; try again',
        },
      },
    ],
    ['commit', { status: 'committed' }, { kind: 'committed' }],
  ] as const)(
    'hands a queued create the server’s later %s',
    async (_answer, settlement, expected) => {
      let settle: ((settlement: MutationSettlement) => void) | undefined;
      const host = {
        onMutationSettled: (
          callback: (settled: MutationSettlement) => void
        ) => {
          settle = callback;
          return () => {};
        },
        onCacheGenerationChanged: () => () => {},
        readRecordsByKeys: vi.fn(async () => ({
          revision: '1' as never,
          records: [],
        })),
      };
      const { client } = fakeClient('queued');
      const { outcome, event, answer } = await executeGraphqlCreate(
        {
          title: 'Offline',
          time: {
            kind: 'allDay',
            startDate: '2026-10-07',
            endDate: '2026-10-08',
          },
        },
        client,
        host
      );

      expect(outcome).toEqual({ kind: 'queued' });
      settle?.({
        mutationUuid: event?.id,
        transactionId: 'tx-1',
        ...settlement,
      });
      await expect(answer).resolves.toMatchObject(expected);
    }
  );

  it('releases a queued create the queue settled before the call returned', async () => {
    let settle: ((settlement: MutationSettlement) => void) | undefined;
    const untrack = trackCalendarCreateSettlements({
      onMutationSettled: (callback) => {
        settle = callback;
        return () => {};
      },
      readRecordsByKeys: vi.fn(async () => ({
        revision: '1' as never,
        records: [],
      })),
    });
    let clientId: string | undefined;
    const { calls, client } = fakeClient('queued', undefined, () => {
      clientId = calls[0]?.optimistic.uuid;
      settle?.({
        mutationUuid: clientId,
        transactionId: 'tx-1',
        status: 'permanently-failed',
        error: 'refused',
      });
    });

    const { event } = await executeGraphqlCreate(
      {
        title: 'Settled early',
        time: {
          kind: 'allDay',
          startDate: '2026-10-07',
          endDate: '2026-10-08',
        },
      },
      client
    );

    if (!event) throw new Error('queued create did not return an event');
    expect(event.id).toBe(clientId);
    await expect(
      executeGraphqlUpdate(
        fakeHost(undefined, []),
        { eventId: event?.id, patch: { title: 'Renamed' } },
        fakeClient('committed').client
      )
    ).resolves.toMatchObject({ kind: 'committed' });
    untrack();
  });

  it('hands over the local event once the queue holds the create, before the server answers', async () => {
    let answer = () => {};
    const answered = new Promise<void>((resolve) => {
      answer = resolve;
    });
    const { calls, client } = fakeClient('committed', {
      event: graphqlEvent({ id: 'server-1', title: 'Offsite' }),
    });
    const held = {
      ...client,
      mutation: (...args: Parameters<Client['mutation']>) => {
        const source = client.mutation(...args);
        return {
          toPromise: async () => {
            await answered;
            return source.toPromise();
          },
        };
      },
    } as unknown as Client;
    const accepted = vi.fn();
    let settled = false;

    const created = (async () => {
      const result = await executeGraphqlCreate(
        {
          title: 'Offsite',
          time: {
            kind: 'allDay',
            startDate: '2026-11-28',
            endDate: '2026-11-29',
          },
          onAccepted: accepted,
        },
        held
      );
      settled = true;
      return result;
    })();
    await vi.waitFor(() => expect(accepted).toHaveBeenCalledTimes(1));

    const clientId = calls[0]?.optimistic.uuid ?? '';
    expect(accepted).toHaveBeenCalledWith(
      expect.objectContaining({ id: clientId, title: 'Offsite' }),
      expect.objectContaining({
        event: expect.objectContaining({ id: clientId, title: 'Offsite' }),
        occurrence: expect.objectContaining({
          eventId: clientId,
          time: {
            kind: 'allDay',
            startDate: '2026-11-28',
            endDate: '2026-11-29',
          },
        }),
      })
    );
    expect(calls[0]?.variables.input).not.toHaveProperty('onAccepted');
    expect(isCalendarEventCreating(clientId)).toBe(true);
    expect(settled).toBe(false);

    answer();
    await expect(created).resolves.toMatchObject({
      event: { id: 'server-1' },
    });
    expect(isCalendarEventCreating(clientId)).toBe(false);
  });

  it('queues a create on a calendar the caller holds without reading the calendar list', async () => {
    const { calls, client } = fakeClient('committed', {
      event: graphqlEvent({ id: 'server-5', title: 'Away' }),
    });
    const query = vi.spyOn(client, 'query');

    await executeGraphqlCreate(
      {
        title: 'Away',
        calendarId: 'calendar-2',
        calendar: {
          id: 'calendar-2',
          emailLinkId: 'link-2',
          emailAddress: 'work@example.com',
          capabilities: {
            autoDecline: true,
            customRecurrence: true,
            emailReminders: true,
            removeConference: true,
            resetRsvp: true,
            guestPolicy: true,
          },
        },
        outOfOffice: { autoDeclineMode: 'decline_none' },
        time: {
          kind: 'timed',
          startsAt: '2026-11-28T09:00:00Z',
          endsAt: '2026-11-28T17:00:00Z',
          timeZone: 'America/New_York',
        },
      },
      client
    );

    expect(query).not.toHaveBeenCalled();
    const call = calls[0]!;
    expect(call.variables.input).not.toHaveProperty('calendar');
    expect(call.variables.input).not.toHaveProperty('emailLinkId');
    expect(response(call).event).toMatchObject({
      calendarId: 'calendar-2',
      linkId: 'link-2',
      organizerEmail: 'work@example.com',
      eventType: 'OUT_OF_OFFICE',
      viewerCan: expect.objectContaining({ setGuestPolicy: true }),
    });
  });

  it('reads the calendar list for a create on a calendar the caller does not hold', async () => {
    const { calls, client } = fakeClient('committed', {
      event: graphqlEvent({ id: 'server-6' }),
    });
    const query = vi.spyOn(client, 'query');

    await executeGraphqlCreate(
      {
        title: 'Lunch',
        calendarId: 'calendar-1',
        calendar: {
          id: 'calendar-2',
          emailLinkId: 'link-2',
          emailAddress: 'work@example.com',
          capabilities: {
            autoDecline: true,
            customRecurrence: true,
            emailReminders: true,
            removeConference: true,
            resetRsvp: true,
            guestPolicy: false,
          },
        },
        time: {
          kind: 'allDay',
          startDate: '2026-11-28',
          endDate: '2026-11-29',
        },
      },
      client
    );

    expect(query).toHaveBeenCalledTimes(1);
    expect(response(calls[0]!).event).toMatchObject({
      calendarId: 'calendar-1',
      linkId: 'link-1',
    });
  });

  it('gives the local occurrence no time zone, as the server’s carry none', async () => {
    const { calls, client } = fakeClient('committed', {
      event: graphqlEvent({ id: 'server-7' }),
    });

    await executeGraphqlCreate(
      {
        title: 'Standup',
        time: {
          kind: 'timed',
          startsAt: '2026-11-28T15:00:00Z',
          endsAt: '2026-11-28T15:30:00Z',
          timeZone: 'America/New_York',
        },
      },
      client
    );

    const optimistic = response(calls[0]!);
    expect(optimistic.event?.time).toMatchObject({
      timeZone: 'America/New_York',
    });
    expect(optimistic.occurrences[0]?.time).toEqual({
      __typename: 'GraphqlTimedEventTime',
      startsAt: '2026-11-28T15:00:00+00:00',
      endsAt: '2026-11-28T15:30:00+00:00',
      timeZone: null,
    });
  });

  it('keeps the server’s copy of the occurrence drawn locally from the create’s answer', async () => {
    const event = graphqlEvent({
      id: 'server-8',
      title: 'Offsite',
      recurrenceLines: ['RRULE:FREQ=DAILY'],
    });
    const occurrence = (day: string) =>
      graphqlOccurrence({
        id: `server-8:${day}`,
        eventId: 'server-8',
        occurrenceKey: day,
        event,
      });
    const landed = vi.fn();
    const stop = onCalendarEventCreated(landed);
    const { calls, client } = fakeClient('committed', {
      event,
      occurrences: [occurrence('2026-11-28'), occurrence('2026-11-29')],
    });

    await executeGraphqlCreate(
      {
        title: 'Offsite',
        recurrenceLines: ['RRULE:FREQ=DAILY'],
        time: {
          kind: 'allDay',
          startDate: '2026-11-28',
          endDate: '2026-11-29',
        },
      },
      client
    );

    const clientId = calls[0]?.optimistic.uuid ?? '';
    expect(landed).toHaveBeenCalledWith(clientId, 'server-8');
    expect(createdCalendarOccurrence(clientId)).toEqual(
      expect.objectContaining({
        event: expect.objectContaining({ id: 'server-8', title: 'Offsite' }),
        occurrence: expect.objectContaining({
          eventId: 'server-8',
          occurrenceKey: '2026-11-28',
        }),
      })
    );
    stop();
  });

  it('leaves a create its own call still answers to that call when the alias is not readable yet', async () => {
    let settle: ((settlement: MutationSettlement) => void) | undefined;
    const untrack = trackCalendarCreateSettlements({
      onMutationSettled: (callback) => {
        settle = callback;
        return () => {};
      },
      readRecordsByKeys: vi.fn(async () => ({
        revision: '1' as never,
        records: [],
      })),
    });
    let answer = () => {};
    const answered = new Promise<void>((resolve) => {
      answer = resolve;
    });
    const { calls, client } = fakeClient('committed', {
      event: graphqlEvent({ id: 'server-4', title: 'Offsite' }),
    });
    const held = {
      ...client,
      mutation: (...args: Parameters<Client['mutation']>) => {
        const source = client.mutation(...args);
        return {
          toPromise: async () => {
            await answered;
            return source.toPromise();
          },
        };
      },
    } as unknown as Client;

    const created = executeGraphqlCreate(
      {
        title: 'Offsite',
        time: {
          kind: 'allDay',
          startDate: '2026-11-28',
          endDate: '2026-11-29',
        },
      },
      held
    );
    await vi.waitFor(() => expect(calls).toHaveLength(1));
    const clientId = calls[0]?.optimistic.uuid ?? '';
    settle?.({
      mutationUuid: clientId,
      transactionId: 'tx-1',
      status: 'committed',
    });
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(isCalendarEventCreating(clientId)).toBe(true);

    answer();
    await created;
    expect(isCalendarEventCreating(clientId)).toBe(false);
    expect(createdCalendarEventId(clientId)).toBe('server-4');
    untrack();
  });

  describe('a create that settles while the cache is paused', () => {
    const PAUSED = new CacheUnavailableError(
      'the cache lock is held',
      false,
      'owner-lock-timeout',
      'operation'
    );

    function trackedHost(
      readRecordsByKeys: CacheHost['readRecordsByKeys'] = () =>
        Promise.reject(PAUSED)
    ) {
      const host = {
        settle: (_settlement: MutationSettlement) => {},
        ownerReady: () => {},
        readRecordsByKeys: vi.fn(readRecordsByKeys),
      };
      const untrack = trackCalendarCreateSettlements({
        onMutationSettled: (callback) => {
          host.settle = callback;
          return () => {};
        },
        onOwnerReady: (callback) => {
          host.ownerReady = callback;
          return () => {
            host.ownerReady = () => {};
          };
        },
        readRecordsByKeys: (args) => host.readRecordsByKeys(args),
      });
      return { host, untrack };
    }

    const landedAs =
      (
        serverId: string,
        mutationUuid: string
      ): CacheHost['readRecordsByKeys'] =>
      async () => ({
        revision: '1' as never,
        records: [
          {
            recordKey: `GraphqlCalendarEvent:${serverId}`,
            record: { id: serverId },
            identity: { pending: false, mutationUuid },
          },
        ],
      });

    async function settledWhilePaused(
      settle: (settlement: MutationSettlement) => void
    ): Promise<string> {
      const { event } = await executeGraphqlCreate(
        {
          title: 'Offsite',
          time: {
            kind: 'allDay',
            startDate: '2026-11-28',
            endDate: '2026-11-29',
          },
        },
        fakeClient('queued').client
      );
      if (!event) throw new Error('queued create did not return an event');
      settle({
        mutationUuid: event.id,
        transactionId: 'tx-1',
        status: 'committed',
      });
      await new Promise((resolve) => setTimeout(resolve, 0));
      return event.id;
    }

    it('lands once the cache serves again', async () => {
      const { host, untrack } = trackedHost();
      const localId = await settledWhilePaused(host.settle);
      expect(isCalendarEventCreating(localId)).toBe(true);

      host.readRecordsByKeys.mockImplementation(landedAs('server-9', localId));
      host.ownerReady();
      await vi.waitFor(() =>
        expect(createdCalendarEventId(localId)).toBe('server-9')
      );
      expect(isCalendarEventCreating(localId)).toBe(false);
      untrack();
    });

    it('lands from the host that replaces the paused one', async () => {
      const { host, untrack } = trackedHost();
      const localId = await settledWhilePaused(host.settle);
      untrack();

      const next = trackedHost(landedAs('server-10', localId));
      await vi.waitFor(() =>
        expect(createdCalendarEventId(localId)).toBe('server-10')
      );
      next.untrack();
    });

    it('lands from the host that replaces one that fails while it is asked', async () => {
      const { host, untrack } = trackedHost();
      const localId = await settledWhilePaused(host.settle);
      let fail: (error: Error) => void = () => {};
      host.readRecordsByKeys.mockImplementation(
        () =>
          new Promise((_, reject) => {
            fail = reject;
          })
      );
      host.ownerReady();
      untrack();
      const next = trackedHost(landedAs('server-12', localId));
      fail(new Error('cache coordinator transport failed'));

      await vi.waitFor(() =>
        expect(createdCalendarEventId(localId)).toBe('server-12')
      );
      next.untrack();
    });

    it('is not landed by a host that is no longer tracked', async () => {
      const { host, untrack } = trackedHost();
      const localId = await settledWhilePaused(host.settle);
      host.readRecordsByKeys.mockImplementation(landedAs('server-13', localId));
      host.ownerReady();
      untrack();
      await new Promise((resolve) => setTimeout(resolve, 0));

      expect(createdCalendarEventId(localId)).toBeUndefined();
      trackedHost(landedAs('server-13', localId)).untrack();
    });

    it('is asked for again by an edit it refuses', async () => {
      const { host, untrack } = trackedHost();
      const localId = await settledWhilePaused(host.settle);
      host.readRecordsByKeys.mockImplementation(landedAs('server-17', localId));
      const edit = () =>
        executeGraphqlUpdate(
          fakeHost(graphqlEvent(), []),
          { eventId: localId, patch: { title: 'Later' } },
          fakeClient('queued').client
        );

      await expect(edit()).rejects.toThrow('still being created');
      await vi.waitFor(() =>
        expect(createdCalendarEventId(localId)).toBe('server-17')
      );
      untrack();
    });

    it('is told of once when two reads find it', async () => {
      const { host, untrack } = trackedHost();
      const localId = await settledWhilePaused(host.settle);
      const landed = vi.fn();
      const stop = onCalendarEventCreated(landed);
      host.readRecordsByKeys.mockImplementation(landedAs('server-14', localId));
      host.ownerReady();
      host.ownerReady();
      await new Promise((resolve) => setTimeout(resolve, 0));

      expect(landed).toHaveBeenCalledExactlyOnceWith(localId, 'server-14');
      stop();
      untrack();
    });

    it.each([
      { asked: 'cannot answer', current: true },
      { asked: 'is gone', current: false },
    ])(
      'stays pending when its own answer came without content and the cache $asked',
      async ({ current }) => {
        const { host, untrack } = trackedHost();
        const { calls, client } = fakeClient('committed');
        const retired = {
          ...client,
          mutation: (...args: Parameters<Client['mutation']>) => {
            const source = client.mutation(...args);
            return {
              toPromise: async () => ({
                ...(await source.toPromise()),
                data: undefined,
              }),
            };
          },
        } as unknown as Client;

        const created = await executeGraphqlCreate(
          {
            title: 'Offsite',
            time: {
              kind: 'allDay',
              startDate: '2026-11-28',
              endDate: '2026-11-29',
            },
          },
          retired,
          current ? host : undefined
        );
        expect(created).toEqual({ outcome: { kind: 'committed' } });
        const localId = calls[0]?.optimistic.uuid ?? '';
        expect(isCalendarEventCreating(localId)).toBe(true);
        await expect(
          executeGraphqlUpdate(
            fakeHost(undefined, []),
            { eventId: localId, patch: { title: 'Renamed' } },
            client
          )
        ).rejects.toMatchObject({ code: 'not_found' });

        host.readRecordsByKeys.mockImplementation(
          landedAs('server-15', localId)
        );
        host.ownerReady();
        await vi.waitFor(() =>
          expect(createdCalendarEventId(localId)).toBe('server-15')
        );
        expect(isCalendarEventCreating(localId)).toBe(false);
        untrack();
      }
    );

    /** A client whose answer waits for `answer`. */
    function heldClient({ client }: ReturnType<typeof fakeClient>) {
      let answer = () => {};
      const answered = new Promise<void>((resolve) => {
        answer = resolve;
      });
      const held = {
        ...client,
        mutation: (...args: Parameters<Client['mutation']>) => {
          const source = client.mutation(...args);
          return {
            toPromise: async () => {
              await answered;
              return source.toPromise();
            },
          };
        },
      } as unknown as Client;
      return { client: held, answer: () => answer() };
    }

    it('is forgotten when its own call fails after it', async () => {
      const { host, untrack } = trackedHost();
      const fake = fakeClient('failed');
      const held = heldClient(fake);
      const created = executeGraphqlCreate(
        {
          title: 'Offsite',
          time: {
            kind: 'allDay',
            startDate: '2026-11-28',
            endDate: '2026-11-29',
          },
        },
        held.client
      );
      await vi.waitFor(() => expect(fake.calls).toHaveLength(1));
      host.settle({
        mutationUuid: fake.calls[0]?.optimistic.uuid ?? '',
        transactionId: 'tx-1',
        status: 'committed',
      });
      held.answer();
      await expect(created).rejects.toBeInstanceOf(CalendarMutationError);

      host.readRecordsByKeys.mockClear();
      host.ownerReady();
      expect(host.readRecordsByKeys).not.toHaveBeenCalled();
      untrack();
    });

    it('lands once its own call turns out to be queued', async () => {
      const { host, untrack } = trackedHost(async () => ({
        revision: '1' as never,
        records: [],
      }));
      const fake = fakeClient('queued');
      const held = heldClient(fake);
      const created = executeGraphqlCreate(
        {
          title: 'Offsite',
          time: {
            kind: 'allDay',
            startDate: '2026-11-28',
            endDate: '2026-11-29',
          },
        },
        held.client
      );
      await vi.waitFor(() => expect(fake.calls).toHaveLength(1));
      const localId = fake.calls[0]?.optimistic.uuid ?? '';
      host.settle({
        mutationUuid: localId,
        transactionId: 'tx-1',
        status: 'committed',
      });
      await new Promise((resolve) => setTimeout(resolve, 0));
      expect(isCalendarEventCreating(localId)).toBe(true);

      host.readRecordsByKeys.mockImplementation(landedAs('server-16', localId));
      held.answer();
      await created;
      await vi.waitFor(() =>
        expect(createdCalendarEventId(localId)).toBe('server-16')
      );
      expect(isCalendarEventCreating(localId)).toBe(false);
      untrack();
    });

    it('is asked for once', async () => {
      const { host, untrack } = trackedHost();
      const localId = await settledWhilePaused(host.settle);
      host.readRecordsByKeys.mockImplementation(landedAs('server-11', localId));
      host.ownerReady();
      await vi.waitFor(() =>
        expect(createdCalendarEventId(localId)).toBe('server-11')
      );
      host.readRecordsByKeys.mockClear();

      host.ownerReady();
      expect(host.readRecordsByKeys).not.toHaveBeenCalled();
      untrack();
    });
  });

  it('sends a write addressed to a created event’s local id to the id it landed under', async () => {
    const landed = vi.fn();
    const stop = onCalendarEventCreated(landed);
    const { calls, client } = fakeClient('committed', {
      event: graphqlEvent({ id: 'server-2', title: 'Offsite' }),
    });

    await executeGraphqlCreate(
      {
        title: 'Offsite',
        time: {
          kind: 'allDay',
          startDate: '2026-11-28',
          endDate: '2026-11-29',
        },
      },
      client
    );
    const clientId = calls[0]?.optimistic.uuid ?? '';
    const update = fakeClient('committed');
    await executeGraphqlUpdate(
      fakeHost(undefined, []),
      { eventId: clientId, patch: { title: 'Renamed' } },
      update.client
    );

    expect(createdCalendarEventId(clientId)).toBe('server-2');
    expect(landed).toHaveBeenCalledWith(clientId, 'server-2');
    expect(update.calls[0]?.variables.input.eventId).toBe('server-2');
    stop();
  });

  it('learns where a queued create landed from the cache’s alias', async () => {
    let settle: ((settlement: MutationSettlement) => void) | undefined;
    let clientId = '';
    const untrack = trackCalendarCreateSettlements({
      onMutationSettled: (callback) => {
        settle = callback;
        return () => {};
      },
      readRecordsByKeys: vi.fn(async () => ({
        revision: '1' as never,
        records: [
          {
            recordKey: `GraphqlCalendarEvent:${clientId}`,
            record: { __typename: 'GraphqlCalendarEvent', id: 'server-3' },
            identity: { mutationUuid: clientId, pending: false },
          },
        ],
      })),
    });
    const { calls, client } = fakeClient('queued');
    await executeGraphqlCreate(
      {
        title: 'Offline',
        time: {
          kind: 'allDay',
          startDate: '2026-11-28',
          endDate: '2026-11-29',
        },
      },
      client
    );
    clientId = calls[0]?.optimistic.uuid ?? '';
    expect(isCalendarEventCreating(clientId)).toBe(true);

    settle?.({
      mutationUuid: clientId,
      transactionId: 'tx-1',
      status: 'committed',
    });

    await vi.waitFor(() =>
      expect(createdCalendarEventId(clientId)).toBe('server-3')
    );
    expect(isCalendarEventCreating(clientId)).toBe(false);
    untrack();
  });

  it('forgets a create the server rejected', async () => {
    const { calls, client } = fakeClient('failed');

    await expect(
      executeGraphqlCreate(
        {
          title: 'Rejected',
          time: {
            kind: 'allDay',
            startDate: '2026-10-07',
            endDate: '2026-10-08',
          },
        },
        client
      )
    ).rejects.toBeInstanceOf(CalendarMutationError);

    const clientId = calls[0]?.optimistic.uuid ?? '';
    await expect(
      executeGraphqlUpdate(
        fakeHost(undefined, []),
        { eventId: clientId, patch: { title: 'Renamed' } },
        fakeClient('committed').client
      )
    ).resolves.toMatchObject({ kind: 'committed' });
  });
});
