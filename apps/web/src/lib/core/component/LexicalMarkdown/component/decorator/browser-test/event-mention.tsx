import '@app/index.css';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { ToastRegion } from '@core/component/Toast/ToastRegion';
import { UserContextProvider } from '@core/context/user';
import { DocumentMentionNode } from '@macro-inc/lexical-core';
import { setDecorator } from '@macro-inc/lexical-core/decoratorRegistry';
import { authKeys } from '@queries/auth/keys';
import type { UserInfoData } from '@queries/auth/user-info';
import { calendarKeys } from '@queries/calendar/keys';
import { queryClient } from '@queries/client';
import { previewKeys } from '@queries/preview/keys';
import type {
  PreviewCalendarEventAccess,
  PreviewItem,
} from '@queries/preview/types';
import { MemoryRouter, Route } from '@solidjs/router';
import { QueryClientProvider } from '@tanstack/solid-query';
import { For } from 'solid-js';
import { render } from 'solid-js/web';
import { channelTheme } from '../../../theme';
import { StaticMarkdownContext } from '../../core/StaticMarkdown';
import { DocumentMention } from '../DocumentMention';

setDecorator(DocumentMentionNode, DocumentMention);

const VIEWER = 'macro|viewer@example.com';

type MentionEvent = PreviewCalendarEventAccess['event'];

const meeting = (
  event: Pick<MentionEvent, 'title'> & Partial<MentionEvent>
): MentionEvent => ({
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

// Meetings someone mentioned in a channel, as the preview API answers for
// the viewer: shared with one of their channels and on none of their
// calendars, or held on their calendar under an invitation of their own.
const events = [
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

const deletedEventId = '01a16d56-0000-7000-8000-000000000005';

for (const { id, event } of events) {
  queryClient.setQueryData(previewKeys.item(id).queryKey, {
    id,
    type: 'calendar_event',
    access: 'access',
    loading: false,
    rawName: event.title,
    name: event.title,
    updatedAt: event.updatedAt,
    event,
  } satisfies PreviewItem);
}
queryClient.setQueryData(previewKeys.item(deletedEventId).queryKey, {
  id: deletedEventId,
  type: 'calendar_event',
  access: 'does_not_exist',
  loading: false,
} satisfies PreviewItem);
queryClient.setQueryData(authKeys.userInfo.queryKey, {
  authenticated: true,
  id: VIEWER,
  email: 'viewer@example.com',
} as UserInfoData);
// One Google calendar the viewer can write to: Add to calendar is one button.
queryClient.setQueryData(calendarKeys.visibleCalendars(VIEWER).queryKey, [
  {
    id: 'calendar-1',
    provider: 'google',
    name: 'Viewer',
    color: '#609fe2',
    emailAddress: 'viewer@example.com',
    emailLinkId: 'link-1',
    isPrimary: true,
    isSubscription: false,
    isWritable: true,
    contributesToAvailability: true,
    defaultReminders: [],
    capabilities: {
      autoDecline: true,
      emailReminders: true,
      customRecurrence: true,
      removeConference: true,
      resetRsvp: true,
      guestPolicy: true,
      conferenceProvider: 'google_meet',
    },
  },
]);

function Fixture() {
  return (
    <main class="p-4 text-ink bg-page space-y-2">
      <For each={events}>
        {({ label, id, event }) => (
          <p>
            {label}:{' '}
            <DocumentMention
              key={id}
              theme={channelTheme}
              documentId={id}
              documentName={event.title}
              blockName="calendar"
              createdAt={Date.now() - 10 * 60 * 1000}
            />
          </p>
        )}
      </For>
      <p>
        Deleted event:{' '}
        <DocumentMention
          key={deletedEventId}
          theme={channelTheme}
          documentId={deletedEventId}
          documentName="Standup"
          blockName="calendar"
          createdAt={Date.now() - 10 * 60 * 1000}
        />
      </p>
      <ToastRegion />
    </main>
  );
}

render(
  () => (
    <AnalyticsContextProvider>
      <PosthogProvider>
        <QueryClientProvider client={queryClient}>
          <UserContextProvider>
            <StaticMarkdownContext theme={channelTheme}>
              <MemoryRouter>
                <Route path="*" component={Fixture} />
              </MemoryRouter>
            </StaticMarkdownContext>
          </UserContextProvider>
        </QueryClientProvider>
      </PosthogProvider>
    </AnalyticsContextProvider>
  ),
  document.getElementById('root')!
);
