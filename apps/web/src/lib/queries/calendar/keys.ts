import { createQueryKeys } from '@lukemorales/query-key-factory';

export interface CalendarOccurrenceQueryRange {
  start: string;
  end: string;
  startDate: string;
  endDate: string;
}

export const isCalendarOccurrenceQueryRange = (
  value: unknown
): value is CalendarOccurrenceQueryRange =>
  typeof value === 'object' &&
  value !== null &&
  'start' in value &&
  typeof value.start === 'string' &&
  'end' in value &&
  typeof value.end === 'string' &&
  'startDate' in value &&
  typeof value.startDate === 'string' &&
  'endDate' in value &&
  typeof value.endDate === 'string';

/** Mutation key shared by the RSVP mutation and the websocket refresh
 * handler, which must not refetch occurrences over in-flight optimistic
 * RSVP state. */
export const RSVP_MUTATION_KEY = ['calendar', 'rsvp'] as const;

/** Saves of which calendars count as busy; a refresh waits for them to settle. */
export const AVAILABILITY_CALENDAR_MUTATION_KEY = [
  'calendar',
  'set-availability-calendar',
] as const;

/** Saves of a person's own calendar colors; a refresh waits for them to settle. */
export const CALENDAR_COLOR_MUTATION_KEY = [
  'calendar',
  'set-calendar-color',
] as const;

/** Saves of a person's time zone settings; a refresh waits for them to settle. */
export const CALENDAR_TIME_ZONE_MUTATION_KEY = [
  'calendar',
  'set-time-zone',
] as const;

/**
 * Cache-backed reads nest under the keys of reads without the cache, so invalidations and the
 * optimistic patches applied to `occurrences._def` reach both.
 */
export const calendarKeys = createQueryKeys('calendar', {
  // Keyed by account, so a persisted list is only restored for its owner.
  visibleCalendars: (userId: string | undefined) => ({
    queryKey: [userId],
    contextQueries: { graphql: null },
  }),
  firstSync: (
    userId: string | undefined,
    session: number | undefined,
    linkIds: readonly string[]
  ) => ({
    queryKey: [userId, session, linkIds],
  }),
  invitations: (threadId: string) => ({
    queryKey: [threadId],
  }),
  occurrences: (
    userId: string,
    range: CalendarOccurrenceQueryRange | undefined
  ) => ({
    queryKey: [userId, range],
    contextQueries: { graphql: null },
  }),
  teamOutOfOffice: (
    userId: string,
    range: CalendarOccurrenceQueryRange | undefined,
    teamId?: string
  ) => ({
    queryKey: [userId, range, teamId],
  }),
  mentionPreview: (eventId: string, occurrenceKey: string | undefined) => ({
    queryKey: [eventId, occurrenceKey],
  }),
  searchPreviews: (
    items: readonly { eventId: string; occurrenceKey?: string | null }[]
  ) => ({ queryKey: [items] }),
  joinRequests: (eventId: string) => ({
    queryKey: [eventId],
  }),
  teamAvailability: (
    userId: string,
    start: string | undefined,
    end: string | undefined,
    members: readonly string[]
  ) => ({
    queryKey: [userId, start, end, members],
  }),
  availabilityCalendars: (userId: string) => ({
    queryKey: [userId],
  }),
  timeZone: (userId: string) => ({
    queryKey: [userId],
  }),
});
