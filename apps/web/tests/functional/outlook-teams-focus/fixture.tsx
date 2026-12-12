import '../../../src/index.css';
import { createCalendarEventFormController } from '@app/features/calendar/components/composer/create-calendar-event-form-controller';
import { EventComposer } from '@app/features/calendar/components/composer/EventComposer';
import { defaultEditorInitialValues } from '@app/features/calendar/components/composer/event-form-model';
import { EventReplacementDialog } from '@app/features/calendar/components/EventReplacementDialog';
import type { EventReplacementSource } from '@app/features/calendar/context/event-replacement-source';
import type { EventReplacementPreview } from '@app/features/calendar/core/event-replacement';
import { createCalendarComposer } from '@app/features/calendar/primitives/create-calendar-composer';
import { createEventReplacement } from '@app/features/calendar/primitives/create-event-replacement';
import { focusEventAfterEditorCloses } from '@app/features/calendar/utils/composer-focus';
import { MobileComposerConference } from '@app/features/calendar/views/composer/mobile/MobileComposerConference';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { createSignal, Show } from 'solid-js';
import { render } from 'solid-js/web';

const params = new URLSearchParams(location.search);
// Outlook answers the confirmation with the replacement still under way.
const inProgress = params.has('progress');

const preview = (
  status: EventReplacementPreview['status']
): EventReplacementPreview => ({
  operationId: 'operation',
  status,
  title: 'Planning',
  startsAt: '2026-12-16T15:00:00.000Z',
  endsAt: '2026-12-16T16:00:00.000Z',
  allDay: false,
  attendeeCount: 2,
  isSeries: false,
  removeConference: true,
  completedSteps: status === 'complete' ? 2 : 0,
  totalSteps: 2,
  replacementEventId: status === 'complete' ? 'replacement' : undefined,
});

// Outlook takes longer than the phone sheet's focus trap to answer.
const later = <T,>(value: T) =>
  new Promise<T>((resolve) => setTimeout(() => resolve(value), 300));

let prepares = 0;
const source: EventReplacementSource = {
  // The first preview fails when asked, as when Outlook is briefly unreachable.
  prepare: () =>
    params.has('retry') && prepares++ === 0
      ? later(undefined).then(() => {
          throw new Error('Outlook did not answer');
        })
      : later(preview('needs_confirmation')),
  confirm: () => later(preview(inProgress ? 'in_progress' : 'complete')),
  status: () => later(preview('complete')),
  discard: () => Promise.resolve(),
};

function OutlookTeamsFocusFixture() {
  document.documentElement.dataset.touchDevice = String(isTouchDevice());
  // An Outlook event you organize, whose Teams meeting Outlook keeps.
  const controller = createCalendarEventFormController({
    initialValue: {
      ...defaultEditorInitialValues(new Date('2026-12-09T12:00:00')),
      title: 'Planning',
      calendarId: 'outlook',
      start: '2026-12-16T10:00',
      end: '2026-12-16T11:00',
      allDay: false,
      conference: 'microsoft_teams',
    },
    calendarOptions: () => [
      {
        id: 'outlook',
        label: 'Outlook',
        color: '#0f6cbd',
        provider: 'outlook',
        capabilities: {
          autoDecline: true,
          conferenceProvider: 'microsoft_teams',
          customRecurrence: false,
          emailReminders: false,
          guestPolicy: false,
          removeConference: false,
          resetRsvp: false,
        },
      },
    ],
    guestOptions: () => [],
    isEdit: true,
  });
  const composer = createCalendarComposer({
    controller,
    pending: false,
    timeFormat: '12-hour',
    onSubmit: () => {},
    isEdit: true,
    existingConference: { url: 'https://teams.example.com/meet' },
  });
  const replacement = createEventReplacement(source);
  const [done, setDone] = createSignal(false);
  // The calendar draws the replacement once its occurrences are read again.
  const [drawn, setDrawn] = createSignal(false);
  const occurrence = (eventId: string) =>
    JSON.stringify([eventId, '2026-12-16T15:00:00Z']);
  let editor: HTMLDivElement | undefined;
  let calendar: HTMLDivElement | undefined;
  return (
    <main class="portal-scope flex flex-col gap-4 p-4">
      <div tabIndex={0} data-calendar-event-id={occurrence('replacement')}>
        Planning in another calendar
      </div>
      <Show when={!done()}>
        <div ref={editor} class="flex flex-col gap-4">
          <EventComposer.Root model={composer}>
            <Show when={params.has('phone')} fallback={<EventComposer.Call />}>
              <MobileComposerConference />
            </Show>
            <EventComposer.Notices />
          </EventComposer.Root>
          <button
            type="button"
            onClick={() =>
              fireAndForget(
                replacement.start({
                  target: { eventId: 'planning' },
                  changes: {},
                }),
                'calendar-replacement'
              )
            }
          >
            Replace without meeting
          </button>
          <EventReplacementDialog
            controller={replacement}
            timeFormat="12-hour"
            onOpenUrl={() => {}}
            onDone={(replacementEventId) => {
              if (editor && calendar && replacementEventId)
                focusEventAfterEditorCloses(editor, {
                  calendar,
                  eventId: replacementEventId,
                  occurrenceKey: '2026-12-16T15:00:00Z',
                  openedFromId: occurrence('planning'),
                });
              setDone(true);
              setTimeout(() => setDrawn(true), 300);
            }}
          />
        </div>
      </Show>
      <div ref={calendar} tabIndex={-1}>
        <Show when={drawn()}>
          <div
            tabIndex={0}
            data-testid="replacement-chip"
            data-calendar-event-id={occurrence('replacement')}
          >
            Planning
          </div>
        </Show>
      </div>
    </main>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('Missing fixture root');
render(
  () => (
    <AnalyticsContextProvider>
      <PosthogProvider>
        <QueryClientProvider client={queryClient}>
          <OutlookTeamsFocusFixture />
        </QueryClientProvider>
      </PosthogProvider>
    </AnalyticsContextProvider>
  ),
  root
);
