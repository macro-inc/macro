import type { EventInput } from '@fullcalendar/core';
import type { CalendarAttendee } from '@service-storage/generated/schemas/calendarAttendee';
import type { CalendarEventSourceContent } from '@service-storage/generated/schemas/calendarEventSourceContent';
import type { CalendarOccurrenceItem } from '@service-storage/generated/schemas/calendarOccurrenceItem';
import type { EventReminders } from '@service-storage/generated/schemas/eventReminders';
import type { EventTransparency } from '@service-storage/generated/schemas/eventTransparency';
import type { EventType } from '@service-storage/generated/schemas/eventType';
import type { EventVisibility } from '@service-storage/generated/schemas/eventVisibility';
import type { GuestPolicy } from '@service-storage/generated/schemas/guestPolicy';
import type { ViewerCapabilities } from '@service-storage/generated/schemas/viewerCapabilities';
import { googleEventColor } from './core/calendar-color';
import {
  isTimedPointEvent,
  multiDayTimedDisplayRange,
} from './utils/calendar-date';
import {
  calendarEventTimeLock,
  canEditCalendarEventTime,
} from './utils/event-interaction';

/** Periods rendered by the FullCalendar grid. */
export type CalendarGridPeriodView =
  | 'dayGridMonth'
  | 'timeGridWeek'
  | 'timeGridDay'
  | 'timeGridThreeDay';

/** Route periods; Agenda is not a FullCalendar view. */
export type CalendarPeriodView = CalendarGridPeriodView | 'agenda';

/** The conferencing system backing an event's join URL. */
type ConferenceProvider = 'google_meet' | 'microsoft_teams' | 'other';

/** Supported first day of the calendar week. */
export type CalendarWeekStart = 0 | 1;

/** Supported calendar time display formats. */
export type CalendarTimeFormat = '12-hour' | '24-hour';

/** A calendar source used to group and style events. */
export interface CalendarSource {
  provider?: 'google' | 'outlook';
  capabilities?: import('@service-calendar/generated/schemas/calendarCapabilities').CalendarCapabilities;
  /** Stable source identifier. */
  id: string;
  /** Human-readable source name. */
  name: string;
  /** Semantic CSS color used for events from this source. */
  color: string;
  /**
   * Whether `color` is the person's own choice for this calendar, not the
   * account default or the provider's.
   */
  hasCustomColor?: boolean;
  /**
   * Whether `color` is one the person picked, for this calendar or as its
   * account's default, rather than the provider's. Events show it as picked.
   */
  hasPickedColor?: boolean;
  /** Connected inbox address, when the source came from a visible calendar. */
  emailAddress?: string;
  /** Connected inbox link that syncs this calendar, for grouping by account. */
  emailLinkId?: string;
  /** Whether this source is its connected inbox's primary calendar. */
  isPrimary?: boolean;
  /** Whether the account subscribes to this calendar as a feed (Google's holidays and birthdays, or one added by URL or from the web). */
  isSubscription?: boolean;
  /** A persistent sync failure isolated to this calendar, for a settings badge. */
  syncError?: string;
}

/** Calendar occurrence data, independent from FullCalendar. */
export interface CalendarEvent {
  /** A sanitized team projection grants read access only, never provider actions. */
  teamProjection?: {
    ownerId: string;
    kind: 'busy' | 'details';
    /** Legacy OOO status does not carry an availability classification. */
    contributesToAvailability?: boolean;
  };
  /** Stable identifier for this rendered occurrence. */
  id: string;
  /** Stable canonical calendar event identifier. */
  eventId: string;
  /** Stable key for this occurrence within its event. */
  occurrenceKey: string;
  /** Provider recurrence identifier, when applicable. */
  recurrenceId?: string;
  /** Whether this materialized occurrence was cancelled. */
  isCancelled: boolean;
  /** Whether the displayed copy's calendar prohibits editing it. */
  isReadOnly: boolean;
  /** Direct conference join URL, when available. */
  conferenceUrl?: string;
  /**
   * Which conferencing system backs `conferenceUrl`. Macro can generate a
   * Google Meet; other conferencing is preserved unless explicitly replaced.
   */
  conferenceProvider?: ConferenceProvider;
  /** Event organizer display name. */
  organizerName?: string;
  /** Event organizer email address. */
  organizerEmail?: string;
  /** Provider-reported creator display name. */
  creatorName?: string;
  /** Provider-reported creator email address. */
  creatorEmail?: string;
  /** Attendees and their RSVP metadata. */
  attendees: CalendarAttendee[];
  /** What the organizer lets guests do. */
  guestPolicy: GuestPolicy;
  /**
   * Whether the event is the viewer's snapshot of a meeting shared in one of
   * their channels: a private copy the meeting's changes never reach and
   * whose answers never reach the organizer. Absent on a regular event.
   */
  isSnapshot?: boolean;
  /**
   * What the viewer may do with the displayed copy. Nothing when that copy's
   * calendar is read-only, even if another copy is writable.
   */
  viewerCan: ViewerCapabilities;
  /**
   * Reminder configuration of the primary copy, the one Macro's alerts
   * follow whichever copy a chip shows. Absent means the calendar default.
   */
  reminders?: EventReminders;
  /** Calendar whose defaults `reminders` resolve against: the primary copy's. */
  reminderCalendarId?: string;
  /**
   * Event type of the primary copy. Status types such as out of office never
   * resolve `reminders` to the calendar defaults.
   */
  reminderEventType?: EventType;
  /** Provider event type; absent means a regular event. */
  eventType?: EventType;
  /** `transparent` events show the owner as free; absent means busy. */
  transparency?: EventTransparency;
  /** Sharing visibility of the displayed calendar copy. */
  visibility?: EventVisibility;
  /** Calendar of the copy this chip shows. Mutations address that copy. */
  calendarId?: string;
  /**
   * Calendars whose visibility governs this chip: every calendar the event
   * is synced from, or the overlay id for a teammate's out-of-office event.
   * Empty when the event has no copy data, in which case `calendar` decides.
   */
  sourceCalendarIds: string[];
  /** Raw recurrence rules attached to the canonical event. */
  recurrenceLines: string[];
  /** Original IANA timezone for a timed occurrence. */
  timeZone?: string;
  /** Event title. */
  title: string;
  /** ISO timestamp or local date string for all-day events. */
  start: string;
  /** Exclusive ISO timestamp or local date string. */
  end: string;
  /** Whether the canonical occurrence is all-day rather than timed. */
  allDay: boolean;
  /** Calendar of the copy this chip shows. */
  calendar: CalendarSource;
  /**
   * Color picked for this event itself in Google Calendar, resolved to a CSS
   * hex color. Wins over `calendar.color` when coloring the event.
   */
  color?: string;
  /**
   * Every shown calendar the event is on, the displayed copy's first. A chip
   * draws one color bar per entry, so an event synced to several calendars
   * reads as one event that belongs to each of them.
   */
  visibleCalendars: CalendarSource[];
  /** Optional event location. */
  location?: string;
  /** Optional event description. */
  description?: string;
}

/** Source id every teammate out-of-office event carries; hiding it hides the overlay. */
export const TEAM_OOO_SOURCE_ID = 'team-ooo';

/** Google's default guest policy, for events Macro builds itself. */
export const DEFAULT_GUEST_POLICY: GuestPolicy = {
  canModify: false,
  canInviteOthers: true,
  canSeeOtherGuests: true,
};

/** No capability at all. */
export const NO_VIEWER_CAPABILITIES: ViewerCapabilities = {
  editDetails: false,
  inviteGuests: false,
  removeGuests: false,
  setGuestPolicy: false,
  rsvp: false,
  organize: false,
};

/** Shared presentation source until calendar/account metadata is exposed. */
export const DEFAULT_CALENDAR_SOURCE: CalendarSource = {
  id: 'calendar',
  name: 'Calendar',
  color: 'var(--color-accent)',
};

function optionalText(value: string | null | undefined) {
  return value ?? undefined;
}

/** How an occurrence is attributed to the calendars the viewer is showing. */
interface CalendarOccurrenceMappingOptions {
  sourceById?: ReadonlyMap<string, CalendarSource>;
  isSourceVisible?: (sourceId: string) => boolean;
}

/** A copy of an event on a calendar the viewer is showing, with that calendar. */
interface ShownEventCopy {
  copy: CalendarEventSourceContent;
  calendar: CalendarSource;
}

/**
 * The copies whose calendar is shown and loaded, in the server's
 * canonical-first order (primary calendar, then freshest). The first one is
 * the copy a chip displays.
 */
function shownEventCopies(
  sources: CalendarEventSourceContent[],
  options: CalendarOccurrenceMappingOptions
): ShownEventCopy[] {
  return sources.flatMap((copy) => {
    if (options.isSourceVisible?.(copy.calendarId) === false) return [];
    const calendar = options.sourceById?.get(copy.calendarId);
    return calendar ? [{ copy, calendar }] : [];
  });
}

/**
 * The copy to display when no shown copy's calendar is loaded: the first
 * copy whose calendar is shown, falling back to the canonical copy when none
 * of them is.
 */
function selectEventSource(
  sources: CalendarEventSourceContent[],
  isSourceVisible?: (sourceId: string) => boolean
): CalendarEventSourceContent | undefined {
  return (
    sources.find((source) => isSourceVisible?.(source.calendarId) !== false) ??
    sources[0]
  );
}

/**
 * Whether an event renders under a per-source visibility predicate: it
 * stays visible while any of its calendars is shown. The displayed calendar
 * is the fallback for events without copy data.
 */
export function isCalendarEventVisible(
  event: Pick<CalendarEvent, 'calendar' | 'sourceCalendarIds'>,
  isSourceVisible?: (sourceId: string) => boolean
): boolean {
  if (!isSourceVisible) return true;
  // Team overlays require both the master switch and their member calendar.
  if (event.sourceCalendarIds.includes(TEAM_OOO_SOURCE_ID)) {
    return (
      isSourceVisible(TEAM_OOO_SOURCE_ID) && isSourceVisible(event.calendar.id)
    );
  }
  const sourceIds =
    event.sourceCalendarIds.length > 0
      ? event.sourceCalendarIds
      : [event.calendar.id];
  return sourceIds.some(isSourceVisible);
}

/** Calendar whose defaults the event's reminders resolve against. */
export function reminderCalendarIdOf(
  event: Pick<CalendarEvent, 'reminderCalendarId' | 'calendarId'>
) {
  return event.reminderCalendarId ?? event.calendarId;
}

type OccurrenceTime = CalendarOccurrenceItem['occurrence']['time'];

/**
 * A timed occurrence's zone. The server stores occurrences without one, so a
 * read from the occurrence table falls back to the series' own zone, which
 * wording a repeat rule on the reader's days needs.
 */
function occurrenceTimeZone(time: OccurrenceTime, series: OccurrenceTime) {
  if (time.kind !== 'timed') return undefined;
  if (time.timeZone) return time.timeZone;
  return series.kind === 'timed' ? (series.timeZone ?? undefined) : undefined;
}

/**
 * Maps one backend occurrence projection into the single chip it renders as,
 * showing the first copy whose calendar the viewer has on and loaded, and
 * listing every such calendar the event is synced to. The entity itself
 * carries the canonical copy's content, so an event with no copy data reads
 * the same as its first copy.
 */
export function mapCalendarOccurrence(
  item: CalendarOccurrenceItem,
  options: CalendarOccurrenceMappingOptions = {}
): CalendarEvent {
  const { event, occurrence } = item;
  const time = occurrence.time;
  const range =
    time.kind === 'timed'
      ? { allDay: false, start: time.startsAt, end: time.endsAt }
      : { allDay: true, start: time.startDate, end: time.endDate };
  const sources = event.sources ?? [];
  const shown = shownEventCopies(sources, options);
  const copy =
    shown[0]?.copy ?? selectEventSource(sources, options.isSourceVisible);
  const content = copy ?? event;
  const canonical = sources[0] ?? event;
  const calendarId = copy?.calendarId ?? event.calendarId ?? undefined;
  const source =
    shown[0]?.calendar ??
    (calendarId ? options.sourceById?.get(calendarId) : undefined) ??
    DEFAULT_CALENDAR_SOURCE;
  const visibleCalendars = shown.map(({ calendar }) => calendar);
  const color = googleEventColor(content.colorId);

  return {
    ...range,
    ...(color ? { color } : {}),
    id: JSON.stringify([event.id, occurrence.occurrenceKey]),
    eventId: event.id,
    occurrenceKey: occurrence.occurrenceKey,
    recurrenceId: occurrence.recurrenceId ?? undefined,
    recurrenceLines: event.recurrenceLines ?? [],
    isCancelled: occurrence.isCancelled,
    isReadOnly: content.isReadOnly,
    conferenceUrl: event.conferenceUrl ?? undefined,
    conferenceProvider:
      (event.conferenceProvider as ConferenceProvider | null | undefined) ??
      undefined,
    organizerName: event.organizerName ?? undefined,
    organizerEmail: event.organizerEmail ?? undefined,
    creatorName: optionalText(content.creatorName),
    creatorEmail: optionalText(content.creatorEmail),
    attendees: event.attendees ?? [],
    guestPolicy: event.guestPolicy,
    isSnapshot: event.isSnapshot,
    viewerCan: content.isReadOnly ? NO_VIEWER_CAPABILITIES : event.viewerCan,
    reminders: canonical.reminders ?? undefined,
    reminderCalendarId: canonical.calendarId ?? undefined,
    reminderEventType: canonical.eventType ?? undefined,
    eventType: content.eventType ?? undefined,
    transparency: content.transparency,
    visibility: content.visibility,
    calendarId,
    sourceCalendarIds: sources.map((candidate) => candidate.calendarId),
    timeZone: occurrenceTimeZone(time, event.time),
    title: content.title,
    calendar: source,
    visibleCalendars: visibleCalendars.length > 0 ? visibleCalendars : [source],
    location: content.location ?? undefined,
    description: content.description ?? undefined,
  };
}

/** Maps calendar event data into FullCalendar's rendering contract. */
export function mapCalendarEventToFullCalendar(
  event: CalendarEvent,
  timeZone?: string
): EventInput {
  const allDayRange = event.allDay
    ? undefined
    : multiDayTimedDisplayRange(
        new Date(event.start),
        new Date(event.end),
        timeZone
      );
  const isRenderedAllDay = event.allDay || allDayRange !== undefined;
  // FullCalendar reports interactions from the all-day row as true all-day
  // ranges, so projected timed events stay fixed (`calendarEventTimeLock`):
  // their timestamps must not be replaced with date-only API values.
  const interactionEditable =
    canEditCalendarEventTime(event) &&
    calendarEventTimeLock(event, timeZone) === undefined;
  // FullCalendar replaces an equal end with its default one-hour duration.
  // Give an instant a minimal rendering footprint without changing the model.
  // Point events cannot be dragged/resized, so this display end is never saved.
  const displayEnd = isTimedPointEvent(event)
    ? new Date(Date.parse(event.start) + 1).toISOString()
    : event.end;

  return {
    id: event.id,
    title: event.title,
    start: allDayRange?.start ?? event.start,
    end: allDayRange?.end ?? displayEnd,
    allDay: isRenderedAllDay,
    display: 'auto',
    startEditable: interactionEditable,
    durationEditable: interactionEditable,
    extendedProps: {
      calendarEventId: event.id,
    },
  };
}
