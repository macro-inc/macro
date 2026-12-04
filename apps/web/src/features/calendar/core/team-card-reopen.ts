import type { CalendarEvent } from '../types';

type ClosedOccurrence = Pick<
  CalendarEvent,
  'eventId' | 'occurrenceKey' | 'allDay' | 'start' | 'end'
>;

interface OutOfOfficeAnswer {
  range: { start: string; end: string; startDate: string; endDate: string };
  items: readonly { eventId: string; occurrenceKey: string }[];
}

/**
 * What a refreshed out-of-office answer means for a teammate's card the data
 * lease closed: the answer lists the occurrence again, so the card reopens; it
 * covers the occurrence's dates without it, as after a revoked share, so the
 * card stays closed; or it answers for other dates.
 */
export function teamCardAfterAnswer(
  closed: ClosedOccurrence,
  answer: OutOfOfficeAnswer
): 'reopen' | 'stay-closed' | 'wait' {
  if (
    answer.items.some(
      (item) =>
        item.eventId === closed.eventId &&
        item.occurrenceKey === closed.occurrenceKey
    )
  )
    return 'reopen';
  // The server's overlap rule: all-day absences by date, timed ones by instant.
  const covered = closed.allDay
    ? closed.start < answer.range.endDate && closed.end > answer.range.startDate
    : Date.parse(closed.start) < Date.parse(answer.range.end) &&
      Date.parse(closed.end) > Date.parse(answer.range.start);
  return covered ? 'stay-closed' : 'wait';
}
