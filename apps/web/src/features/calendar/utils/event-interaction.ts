import { t } from '@app/lib/i18n';
import { formatLocalDate } from '@core/util/local-date';
import type { EventApi } from '@fullcalendar/core';
import type { EventTime } from '@service-calendar/generated/schemas/eventTime';
import { match } from 'ts-pattern';
import type { CalendarEvent } from '../types';
import { isTimedPointEvent, multiDayTimedDisplayRange } from './calendar-date';
import { guestEditsRestricted } from './event-guest-editing';

interface FullCalendarEventRange {
  allDay: boolean;
  end: Date | null;
  start: Date | null;
  startStr?: string;
  endStr?: string;
}

const ISO_DATE_ONLY = /^\d{4}-\d{2}-\d{2}$/;

/** Resolves the occurrence id retained in FullCalendar's interaction copies. */
export function calendarEventRenderId(
  event: Pick<EventApi, 'extendedProps' | 'id'>
) {
  const calendarEventId = event.extendedProps.calendarEventId;
  return typeof calendarEventId === 'string' ? calendarEventId : event.id;
}

/**
 * Every occurrence id a rendered bar stands in for. A merged working-location
 * run covers several days, only one of which has a chip, so selection, focus,
 * and chip registration key off all of them.
 */
export function calendarEventRenderIds(
  event: Pick<EventApi, 'extendedProps' | 'id'>
): string[] {
  const merged = event.extendedProps.mergedOccurrenceIds;
  return Array.isArray(merged) && merged.length > 0
    ? merged
    : [calendarEventRenderId(event)];
}

/** Whether the viewer may delete an occurrence from their calendar. */
export function canDeleteCalendarEvent(event: CalendarEvent) {
  return !event.teamProjection && !event.isReadOnly && !event.isCancelled;
}

/**
 * Whether an occurrence opens in the event composer. A snapshot of a shared
 * meeting does not: it keeps the organizer's details, and a composer that
 * could change only its reminders reads as editing the meeting itself.
 */
export function canEditCalendarEvent(event: CalendarEvent) {
  return canDeleteCalendarEvent(event) && !event.isSnapshot;
}

/**
 * Whether the viewer can answer an occurrence's invitation from event details.
 * Shared by the RSVP context and the phone details sheet so the pinned footer
 * reserves space only when RSVP controls render.
 */
export function canRsvpToCalendarEvent(event: CalendarEvent) {
  const selfIsOrganizer =
    event.viewerCan.organize ||
    event.attendees.some((attendee) => attendee.isSelf && attendee.isOrganizer);

  return (
    !event.teamProjection &&
    !event.isCancelled &&
    event.viewerCan.rsvp &&
    event.attendees.some((attendee) => attendee.isSelf) &&
    (!selfIsOrganizer || event.attendees.some((attendee) => !attendee.isSelf))
  );
}

/** Whether an occurrence can safely be moved or resized from the calendar. */
export function canEditCalendarEventTime(event: CalendarEvent) {
  return (
    canEditCalendarEvent(event) &&
    !guestEditsRestricted(event) &&
    !isTimedPointEvent(event) &&
    event.recurrenceLines.length === 0 &&
    event.recurrenceId === undefined
  );
}

/**
 * Why an occurrence's time can't be changed from the calendar, shown when
 * someone tries to drag it: the calendar is read-only, the viewer is a guest
 * the organizer doesn't let change it, it repeats, or only the event itself
 * can change it (an instant, or a timed event drawn across days in the all-day
 * row), or it was cancelled.
 */
export type CalendarEventTimeLock =
  | 'cancelled'
  | 'read-only'
  | 'organizer-only'
  | 'repeating'
  | 'open-event';

/** Google names a secondary calendar an event was made on as its organizer. */
export const GOOGLE_GROUP_CALENDAR_DOMAIN = '@group.calendar.google.com';

const sameAddress = (first: string, second: string) =>
  first.trim().toLowerCase() === second.trim().toLowerCase();

/**
 * Whether only the organizer can change an occurrence that came with no
 * capability at all, read from the event itself as the provider will: it is
 * someone else's meeting on the calendar's inbox, and either lists no row of
 * that inbox (it arrived under another address: a group, an alias) or lists
 * it as a guest the organizer doesn't let modify it.
 *
 * The guest check keys on the answer, which the server leaves out when it
 * can't tie the inbox to the viewer (or before cached linked-inbox events
 * refetch). It still lets them change such an inbox's events by their
 * calendar access, so no capability alone doesn't lock an event: one the
 * inbox organizes, one on a calendar other than its primary, one with a copy
 * on another calendar too, and one whose organizer lets guests modify it stay
 * movable.
 */
function onlyOrganizerWithoutCapabilities(event: CalendarEvent) {
  if (event.viewerCan.editDetails || event.viewerCan.rsvp) return false;
  // An invitation lands on its inbox's primary calendar. Another calendar
  // the viewer writes, such as a colleague's shared with them, is theirs to
  // change whoever organized the event.
  if (!event.calendar.isPrimary) return false;
  // A copy on another calendar, such as the organizer's shared with the
  // viewer to edit, is one the server can move the meeting through.
  if (event.sourceCalendarIds.length > 1) return false;
  const inbox = event.calendar.emailAddress;
  const organizer =
    event.organizerEmail ??
    event.attendees.find((attendee) => attendee.isOrganizer)?.email;
  if (!inbox || !organizer || event.attendees.length === 0) return false;
  if (
    sameAddress(organizer, inbox) ||
    organizer.toLowerCase().endsWith(GOOGLE_GROUP_CALENDAR_DOMAIN)
  )
    return false;
  const invited = event.attendees.some((attendee) =>
    sameAddress(attendee.email, inbox)
  );
  return !invited || !event.guestPolicy.canModify;
}

/**
 * The reason the calendar won't move or resize an occurrence, if it won't. A
 * missing permission comes first, after a cancellation, so a repeating event
 * the viewer can't change says why they can't, not that it repeats.
 */
export function calendarEventTimeLock(
  event: CalendarEvent,
  timeZone?: string
): CalendarEventTimeLock | undefined {
  if (event.isCancelled) return 'cancelled';
  if (guestEditsRestricted(event)) return 'organizer-only';
  if (!canEditCalendarEvent(event)) return 'read-only';
  if (onlyOrganizerWithoutCapabilities(event)) return 'organizer-only';
  if (event.recurrenceLines.length > 0 || event.recurrenceId !== undefined)
    return 'repeating';
  if (
    isTimedPointEvent(event) ||
    (!event.allDay &&
      multiDayTimedDisplayRange(
        new Date(event.start),
        new Date(event.end),
        timeZone
      ) !== undefined)
  )
    return 'open-event';
  return undefined;
}

/** The one line that says why an occurrence won't move. */
export function calendarEventTimeLockMessage(lock: CalendarEventTimeLock) {
  return match(lock)
    .with('cancelled', () => t('calendar.timeLockCancelled'))
    .with('read-only', () => t('calendar.timeLockReadOnly'))
    .with('organizer-only', () => t('calendar.timeLockOrganizerOnly'))
    .with('repeating', () => t('calendar.timeLockRepeating'))
    .with('open-event', () => t('calendar.timeLockOpenEvent'))
    .exhaustive();
}

/** How far a press moves before it counts as a drag. */
export const LOCKED_DRAG_THRESHOLD_PX = 3;
/** The farthest an event that won't move follows the pointer. */
export const LOCKED_DRAG_LIMIT_PX = 8;
/** How quickly the pull past the threshold stiffens toward the limit. */
const LOCKED_DRAG_RESISTANCE_PX = 18.5;

/**
 * Where an event that won't move sits while the pointer pulls it `x`, `y`
 * from where it was pressed: with the pointer up to the drag threshold, then
 * against growing resistance that never lets it pass the limit, in the
 * direction of the pull.
 */
export function lockedDragOffset(x: number, y: number) {
  const distance = Math.hypot(x, y);
  if (distance <= LOCKED_DRAG_THRESHOLD_PX) return { x, y };
  const slack = LOCKED_DRAG_LIMIT_PX - LOCKED_DRAG_THRESHOLD_PX;
  const pulled =
    LOCKED_DRAG_THRESHOLD_PX +
    slack *
      (1 -
        Math.exp(
          -(distance - LOCKED_DRAG_THRESHOLD_PX) / LOCKED_DRAG_RESISTANCE_PX
        ));
  const scale = pulled / distance;
  return { x: x * scale, y: y * scale };
}

/** Converts FullCalendar's post-interaction range into the update API shape. */
export function calendarEventTimeFromFullCalendar(
  event: FullCalendarEventRange,
  original: Pick<CalendarEvent, 'timeZone'>
): EventTime | undefined {
  const { start, end } = event;
  if (!start || !end || end <= start) return undefined;

  if (event.allDay) {
    const startDate =
      event.startStr && ISO_DATE_ONLY.test(event.startStr)
        ? event.startStr
        : formatLocalDate(start);
    const endDate =
      event.endStr && ISO_DATE_ONLY.test(event.endStr)
        ? event.endStr
        : formatLocalDate(end);
    if (endDate <= startDate) return undefined;

    return { kind: 'allDay', startDate, endDate };
  }

  return {
    kind: 'timed',
    startsAt: start.toISOString(),
    endsAt: end.toISOString(),
    ...(original.timeZone !== undefined ? { timeZone: original.timeZone } : {}),
  };
}

/** Minimal FullCalendar change payload shared by drop and resize callbacks. */
export interface CalendarEventTimeChange {
  event: EventApi;
  revert: () => void;
}
