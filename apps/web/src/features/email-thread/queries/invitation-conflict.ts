import type { CalendarOccurrenceItem } from '@service-storage/generated/schemas/calendarOccurrenceItem';
import type {
  CalendarInvitation,
  InvitationDateTime,
} from '../../email-message/core/calendar-invitation';

export interface InvitationOccurrenceTarget {
  eventId: string;
  occurrenceKey: string;
}

const EXCHANGE_WRAPPED_UID =
  /^040000008200e00074c5b7101a82e008[0-9a-f]{48}7643616c2d55696401000000((?:[2-46][0-9a-f]|5[0-9abd-f]|7[0-9a-e])+)00$/i;

/**
 * Normalizes an event's iCalendar UID to its meeting UID, matching SQL
 * `calendar_meeting_uid` by unwrapping Exchange's `vCal-Uid` hex wrapper so
 * Google and Outlook copies of one meeting pair together.
 */
export function calendarMeetingUid(uid: string): string {
  const wrapped = EXCHANGE_WRAPPED_UID.exec(uid)?.[1];
  if (!wrapped) return uid;

  let decoded = '';
  for (let index = 0; index < wrapped.length; index += 2) {
    decoded += String.fromCharCode(
      Number.parseInt(wrapped.slice(index, index + 2), 16)
    );
  }
  return decoded;
}

const instant = (value: InvitationDateTime | null | undefined) => {
  if (!value || value.kind === 'unresolved') return undefined;
  const date = new Date(
    value.kind === 'date' ? `${value.value}T00:00:00` : value.value
  );
  return Number.isFinite(date.getTime()) ? date.getTime() : undefined;
};

const occurrenceBounds = (item: CalendarOccurrenceItem) => {
  const time = item.occurrence.time;
  return {
    start: new Date(
      time.kind === 'timed' ? time.startsAt : `${time.startDate}T00:00:00`
    ).getTime(),
    end: new Date(
      time.kind === 'timed' ? time.endsAt : `${time.endDate}T00:00:00`
    ).getTime(),
  };
};

function isBusyOccurrence(item: CalendarOccurrenceItem): boolean {
  return (
    item.event.status !== 'cancelled' &&
    !item.occurrence.isCancelled &&
    item.event.transparency !== 'transparent' &&
    !item.event.attendees.some(
      (attendee) => attendee.isSelf && attendee.responseStatus === 'declined'
    )
  );
}

/**
 * Whether `item` is a copy of the invited meeting occurrence across any of the
 * viewer's own or linked inboxes.
 */
export function isInvitationOccurrence(
  invitation: CalendarInvitation,
  item: CalendarOccurrenceItem,
  target: InvitationOccurrenceTarget
): boolean {
  if (
    item.event.id === target.eventId &&
    item.occurrence.occurrenceKey === target.occurrenceKey
  ) {
    return true;
  }
  if (!invitation.uid || !item.event.icalUid) return false;

  return (
    calendarMeetingUid(item.event.icalUid) ===
      calendarMeetingUid(invitation.uid) &&
    (item.occurrence.occurrenceKey === target.occurrenceKey ||
      item.occurrence.recurrenceId === target.occurrenceKey)
  );
}

/**
 * The occurrence is at the invitation's own time, so it can stand for the
 * invitation; a proposal or a newer email than the calendar has its own time.
 */
export function occurrenceAtInvitationTime(
  invitation: CalendarInvitation,
  item: CalendarOccurrenceItem
): boolean {
  const start = instant(invitation.start);
  if (start === undefined) return false;
  // An all-day invitation and a timed copy from midnight to midnight span the
  // same instants but are different times.
  const allDay = invitation.start?.kind === 'date';
  if (allDay !== (item.occurrence.time.kind === 'allDay')) return false;
  const end = instant(invitation.end);
  const occurrence = occurrenceBounds(item);
  return (
    start === occurrence.start && (end === undefined || end === occurrence.end)
  );
}

function meetingOccurrenceKey(item: CalendarOccurrenceItem): string {
  const meeting = item.event.icalUid
    ? calendarMeetingUid(item.event.icalUid)
    : item.event.id;
  const instance =
    item.occurrence.recurrenceId ?? item.occurrence.occurrenceKey;
  return `${meeting}\n${instance}`;
}

function occurrenceCopyRank(
  item: CalendarOccurrenceItem,
  invitation: CalendarInvitation,
  target: InvitationOccurrenceTarget
): number {
  if (
    item.event.id === target.eventId &&
    item.occurrence.occurrenceKey === target.occurrenceKey
  ) {
    return 4;
  }
  if (isInvitationOccurrence(invitation, item, target)) {
    return occurrenceAtInvitationTime(invitation, item) ? 3 : 2;
  }
  return isBusyOccurrence(item) ? 1 : 0;
}

/**
 * Collapses per-inbox copies of the same meeting occurrence across the
 * viewer's own and linked inboxes into one agenda row, preferring the resolved
 * invitation copy and otherwise a busy copy over a declined or free one.
 */
export function deduplicateDayOccurrences(
  items: readonly CalendarOccurrenceItem[],
  invitation: CalendarInvitation,
  target: InvitationOccurrenceTarget
): CalendarOccurrenceItem[] {
  const deduped: CalendarOccurrenceItem[] = [];
  const indexByKey = new Map<string, { index: number; rank: number }>();

  for (const item of items) {
    const key = meetingOccurrenceKey(item);
    const rank = occurrenceCopyRank(item, invitation, target);
    const existing = indexByKey.get(key);
    if (!existing) {
      indexByKey.set(key, { index: deduped.length, rank });
      deduped.push(item);
      continue;
    }
    if (rank > existing.rank) {
      deduped[existing.index] = item;
      existing.rank = rank;
    }
  }

  return deduped;
}

/** Availability uses busy, noncancelled, nondeclined occurrences and exclusive ends. */
export function invitationConflicts(
  invitation: CalendarInvitation,
  item: CalendarOccurrenceItem,
  target: InvitationOccurrenceTarget
): boolean {
  if (
    isInvitationOccurrence(invitation, item, target) ||
    !isBusyOccurrence(item)
  )
    return false;
  const start = instant(invitation.start);
  const end = instant(invitation.end);
  if (start === undefined || end === undefined) return false;
  const other = occurrenceBounds(item);
  return start < other.end && end > other.start;
}
