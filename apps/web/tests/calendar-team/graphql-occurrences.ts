import type { CalendarAttendee } from '@service-storage/generated/schemas/calendarAttendee';
import type { CalendarEvent } from '@service-storage/generated/schemas/calendarEvent';
import type { CalendarOccurrenceItem } from '@service-storage/generated/schemas/calendarOccurrenceItem';
import type { EventReminders } from '@service-storage/generated/schemas/eventReminders';
import type { EventTime } from '@service-storage/generated/schemas/eventTime';
import type {
  CalendarAttendeeFieldsFragment,
  CalendarEventFieldsFragment,
  CalendarEventTimeFieldsFragment,
  CalendarOccurrenceItemFieldsFragment,
  CalendarOccurrencesQuery,
  CalendarReminderFieldsFragment,
} from '@service-storage/graphql/generated/graphql';

/** One occurrence as a fixture writes it: the storage service's REST item. */
export interface RestOccurrence {
  event: Record<string, unknown> & { id: string };
  occurrence: Record<string, unknown>;
}

/** What a request needs to tell a GraphQL read from other traffic. */
interface GraphqlRequest {
  method(): string;
  postData(): string | null;
}

/**
 * Whether a request is the calendar's read of the viewer's occurrences: the
 * `CalendarOccurrences` operation posted to Soup's GraphQL endpoint, which a
 * calendar without the local cache reads directly. A named operation is the
 * one the server runs, whatever else its document holds; a request without a
 * name runs the document's only operation.
 */
export function isCalendarOccurrencesRead(request: GraphqlRequest): boolean {
  if (request.method() !== 'POST') return false;
  const body = request.postData();
  if (!body) return false;
  const parsed = JSON.parse(body) as {
    operationName?: string | null;
    query?: string;
  };
  if (parsed.operationName) {
    return parsed.operationName === 'CalendarOccurrences';
  }
  return /\bquery\s+CalendarOccurrences\b/.test(parsed.query ?? '');
}

/**
 * The server's answer to `CalendarOccurrences`, one page holding these
 * occurrences: the inverse of `lib/queries/calendar/graphql/map.ts`, so a
 * fixture keeps writing events in the REST shape it changes them in. A field
 * the fixture leaves out takes what the server sends for an event the viewer
 * organizes on their own calendar.
 */
export function calendarOccurrencesAnswer(items: RestOccurrence[]): {
  data: CalendarOccurrencesQuery;
} {
  return {
    data: {
      user: {
        id: 'fixture-viewer',
        calendarOccurrences: {
          nodes: items.map(graphqlOccurrence),
          hasNextPage: false,
          endCursor: null,
          syncStatus: 'READY',
          watermark: [],
        },
      },
    },
  };
}

const ORGANIZER_CAN = {
  editDetails: true,
  inviteGuests: true,
  removeGuests: true,
  setGuestPolicy: true,
  rsvp: false,
  organize: true,
};

const GUEST_POLICY = {
  canModify: false,
  canInviteOthers: true,
  canSeeOtherGuests: true,
};

const NO_REMINDERS: CalendarReminderFieldsFragment = {
  useDefault: true,
  overrides: [],
};

/** REST enums are the snake_case spelling of the GraphQL SCREAMING_CASE values. */
const graphqlEnum = <T extends string>(value: string): T =>
  value.toUpperCase() as T;

/** The server writes UTC instants as `+00:00`. */
const graphqlInstant = (value: string): string =>
  value.endsWith('Z') ? `${value.slice(0, -1)}+00:00` : value;

function graphqlTime(time: EventTime): CalendarEventTimeFieldsFragment {
  return time.kind === 'allDay'
    ? {
        __typename: 'GraphqlAllDayEventTime',
        startDate: time.startDate,
        endDate: time.endDate,
      }
    : {
        __typename: 'GraphqlTimedEventTime',
        startsAt: graphqlInstant(time.startsAt),
        endsAt: graphqlInstant(time.endsAt),
        timeZone: time.timeZone ?? null,
      };
}

function graphqlReminders(
  reminders: EventReminders | null | undefined
): CalendarReminderFieldsFragment {
  if (!reminders) return NO_REMINDERS;
  return {
    useDefault: reminders.useDefault,
    overrides: (reminders.overrides ?? []).map(({ method, minutes }) => ({
      method,
      minutes,
    })),
  };
}

function graphqlAttendee(
  attendee: CalendarAttendee
): CalendarAttendeeFieldsFragment {
  return {
    email: attendee.email,
    displayName: attendee.displayName ?? null,
    responseStatus: graphqlEnum(attendee.responseStatus),
    isOrganizer: attendee.isOrganizer,
    isOptional: attendee.isOptional,
    isSelf: attendee.isSelf,
    comment: attendee.comment ?? null,
  };
}

/** The event's kinds, with the server's defaults where the fixture has none. */
function graphqlEventKinds(
  event: Partial<CalendarEvent>
): Pick<
  CalendarEventFieldsFragment,
  'status' | 'visibility' | 'transparency' | 'eventType'
> {
  return {
    status: graphqlEnum(event.status ?? 'confirmed'),
    visibility: graphqlEnum(event.visibility ?? 'default'),
    transparency: graphqlEnum(event.transparency ?? 'opaque'),
    eventType: graphqlEnum(event.eventType ?? 'default'),
  };
}

/** The event's organizer, creator and conference, null where left out. */
function graphqlEventPeople(
  event: Partial<CalendarEvent>
): Pick<
  CalendarEventFieldsFragment,
  | 'organizerEmail'
  | 'organizerName'
  | 'creatorEmail'
  | 'creatorName'
  | 'conferenceUrl'
  | 'conferenceProvider'
> {
  return {
    organizerEmail: event.organizerEmail ?? null,
    organizerName: event.organizerName ?? null,
    creatorEmail: event.creatorEmail ?? null,
    creatorName: event.creatorName ?? null,
    conferenceUrl: event.conferenceUrl ?? null,
    conferenceProvider: event.conferenceProvider
      ? graphqlEnum<
          NonNullable<CalendarEventFieldsFragment['conferenceProvider']>
        >(event.conferenceProvider)
      : null,
  };
}

function graphqlEvent(
  restEvent: RestOccurrence['event']
): CalendarEventFieldsFragment {
  const event = restEvent as Partial<CalendarEvent> & { id: string };
  const title = event.title ?? '';
  const time = event.time as EventTime;
  const createdAt = event.createdAt ?? '2029-12-01T00:00:00Z';
  return {
    __typename: 'GraphqlCalendarEvent',
    id: event.id,
    ownerId: event.ownerId ?? 'macro|viewer@example.com',
    linkId: 'link-1',
    icalUid: event.icalUid ?? `${event.id}@example.com`,
    // A snapshot can have no calendar: only a field left out takes the default.
    calendarId:
      event.calendarId === undefined ? 'calendar-1' : event.calendarId,
    sources: (event.sources ?? []).map((source) => ({
      calendarId: source.calendarId,
      title: source.title,
      description: source.description ?? null,
      location: source.location ?? null,
      eventType: graphqlEnum(source.eventType),
      visibility: graphqlEnum(source.visibility),
      transparency: graphqlEnum(source.transparency),
      isReadOnly: source.isReadOnly,
      reminders: graphqlReminders(source.reminders),
      creatorEmail: source.creatorEmail ?? null,
      creatorName: source.creatorName ?? null,
    })),
    title,
    description: event.description ?? null,
    location: event.location ?? null,
    ...graphqlEventKinds(event),
    time: graphqlTime(time),
    recurrenceLines: event.recurrenceLines ?? [],
    ...graphqlEventPeople(event),
    sequence: event.sequence ?? 0,
    isReadOnly: event.isReadOnly ?? false,
    attendees: (event.attendees ?? []).map(graphqlAttendee),
    reminders: graphqlReminders(event.reminders),
    guestPolicy: event.guestPolicy ?? GUEST_POLICY,
    isSnapshot: event.isSnapshot ?? false,
    viewerCan: event.viewerCan ?? ORGANIZER_CAN,
    createdAt: graphqlInstant(createdAt),
    updatedAt: graphqlInstant(event.updatedAt ?? createdAt),
  };
}

function graphqlOccurrence(
  item: RestOccurrence
): CalendarOccurrenceItemFieldsFragment {
  const occurrence = item.occurrence as Partial<
    CalendarOccurrenceItem['occurrence']
  >;
  const event = graphqlEvent(item.event);
  const occurrenceKey = occurrence.occurrenceKey ?? '';
  return {
    __typename: 'GraphqlCalendarOccurrence',
    id: `${event.id}:${occurrenceKey}`,
    eventId: occurrence.eventId ?? event.id,
    linkId: event.linkId,
    occurrenceKey,
    recurrenceId: occurrence.recurrenceId ?? null,
    isCancelled: occurrence.isCancelled ?? false,
    time: graphqlTime((occurrence.time ?? item.event.time) as EventTime),
    overrideTitle: null,
    overrideDescription: null,
    overrideLocation: null,
    overrideStatus: null,
    overrideAttendees: null,
    event,
  };
}
