import type { CalendarMentionEvent } from '@service-storage/generated/schemas/calendarMentionEvent';
import type { CalendarMentionPreviewItem } from '@service-storage/generated/schemas/calendarMentionPreviewItem';

const meeting = (
  event: Pick<CalendarMentionEvent, 'title'> & Partial<CalendarMentionEvent>
): CalendarMentionEvent => ({
  time: {
    kind: 'timed',
    startsAt: '2030-01-03T15:00:00Z',
    endsAt: '2030-01-03T16:00:00Z',
  },
  isRecurring: false,
  attendeeCount: 2,
  organizerEmail: 'alex@example.com',
  updatedAt: '2029-12-20T10:00:00Z',
  ...event,
});

// Meetings someone mentioned in a channel, shared with one of the viewer's
// channels and on none of their calendars.
export const MENTIONED_EVENTS = [
  {
    label: 'Shared series',
    id: '01a16d56-0000-7000-8000-000000000001',
    event: meeting({
      title: 'Planning review',
      isRecurring: true,
      attendeeCount: 3,
      organizerName: 'Alex Example',
      canRequestToJoin: true,
    }),
  },
  {
    label: 'Unjoinable offsite',
    id: '01a16d56-0000-7000-8000-000000000002',
    event: meeting({
      title: 'Offsite',
      time: {
        kind: 'allDay',
        startDate: '2030-01-07',
        endDate: '2030-01-09',
      },
      canRequestToJoin: false,
    }),
  },
] as const;

/** The preview API's answer for `eventIds`. */
export function previewAnswer(
  eventIds: readonly string[]
): CalendarMentionPreviewItem[] {
  return eventIds.map((eventId) => {
    const mentioned = MENTIONED_EVENTS.find(({ id }) => id === eventId);
    return mentioned
      ? { eventId, type: 'access', event: mentioned.event }
      : { eventId, type: 'does_not_exist' };
  });
}
