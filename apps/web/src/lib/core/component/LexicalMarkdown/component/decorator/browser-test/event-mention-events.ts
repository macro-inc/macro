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

export const SHARED_SERIES_ID = '01a16d56-0000-7000-8000-000000000001';

// Meetings someone mentioned in a channel, as the preview API answers for
// the viewer: shared with one of their channels and on none of their
// calendars, or held on their calendar under an invitation of their own.
export const MENTIONED_EVENTS = [
  {
    label: 'Shared series',
    id: SHARED_SERIES_ID,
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
  {
    label: 'Declined meeting',
    id: '01a16d56-0000-7000-8000-000000000003',
    event: meeting({
      title: 'Roadmap sync',
      canRequestToJoin: true,
      joinRequestStatus: 'declined',
    }),
  },
  {
    label: 'Next week',
    id: '01a16d56-0000-7000-8000-000000000007',
    event: meeting({
      title: 'Quarterly kickoff',
      time: {
        kind: 'timed',
        startsAt: '2030-01-10T15:00:00Z',
        endsAt: '2030-01-10T16:00:00Z',
      },
    }),
  },
  {
    label: 'Next year',
    id: '01a16d56-0000-7000-8000-000000000008',
    event: meeting({
      title: 'Annual review',
      time: {
        kind: 'timed',
        startsAt: '2031-02-03T15:00:00Z',
        endsAt: '2031-02-03T16:00:00Z',
      },
    }),
  },
  {
    label: 'Invited meeting',
    id: '01a16d56-0000-7000-8000-000000000004',
    event: meeting({
      title: 'Design critique',
      attendeeCount: 1,
      viewerEventId: '01a16d56-0000-7000-8000-0000000000ff',
      viewerCopy: 'invitation',
    }),
  },
] as const;

// Mentions the viewer can't open: a deleted meeting and one only its
// guests can see. Their chips keep the name the mention was written with.
export const UNREADABLE_EVENTS = [
  {
    label: 'Deleted event',
    id: '01a16d56-0000-7000-8000-000000000005',
    name: 'Standup',
    access: 'does_not_exist',
  },
  {
    label: 'Hidden event',
    id: '01a16d56-0000-7000-8000-000000000006',
    name: 'Board review',
    access: 'no_access',
  },
] as const;

/**
 * The preview API's answer for `eventIds`; once the viewer has asked to join
 * the shared series, it carries their pending request.
 */
export function previewAnswer(
  eventIds: readonly string[],
  joinRequested = false
): CalendarMentionPreviewItem[] {
  return eventIds.map((eventId) => {
    const mentioned = MENTIONED_EVENTS.find(({ id }) => id === eventId);
    if (mentioned) {
      const event: CalendarMentionEvent =
        joinRequested && eventId === SHARED_SERIES_ID
          ? { ...mentioned.event, joinRequestStatus: 'pending' }
          : mentioned.event;
      return { eventId, type: 'access', event };
    }
    const unreadable = UNREADABLE_EVENTS.find(({ id }) => id === eventId);
    return { eventId, type: unreadable?.access ?? 'does_not_exist' };
  });
}
