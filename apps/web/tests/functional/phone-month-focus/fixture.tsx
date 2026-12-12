import '../../../src/index.css';
import { CalendarNavigationProvider } from '@app/features/calendar/context/calendar-navigation-context';
import type { CalendarEvent } from '@app/features/calendar/types';
import type { CalendarFocusTarget } from '@app/features/calendar-view/calendar-focus-target';
import { PhoneMonthBars } from '@app/features/calendar-view/views/mobile/month-bars';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';

const params = new URLSearchParams(location.search);
// A Saturday, hidden when weekends are off.
const weekend = params.has('weekend');
const MONTH = new Date(2026, 11, 1);
const DAY = new Date(2026, 11, weekend ? 19 : 16, 15);

const occurrenceKey = DAY.toISOString();
const event: CalendarEvent = {
  id: JSON.stringify(['planning', occurrenceKey]),
  eventId: 'planning',
  occurrenceKey,
  isCancelled: false,
  isReadOnly: false,
  attendees: [],
  guestPolicy: {
    canModify: false,
    canInviteOthers: false,
    canSeeOtherGuests: false,
  },
  viewerCan: {
    editDetails: false,
    inviteGuests: false,
    organize: false,
    removeGuests: false,
    rsvp: false,
    setGuestPolicy: false,
  },
  sourceCalendarIds: [],
  recurrenceLines: [],
  title: 'Planning',
  start: DAY.toISOString(),
  end: new Date(DAY.getTime() + 60 * 60 * 1000).toISOString(),
  allDay: false,
  calendar: { id: 'calendar', name: 'Calendar', color: '#517be6' },
  visibleCalendars: [],
};

// Records whether the day sheet ever opened, however briefly.
new MutationObserver(() => {
  if (document.querySelector('[role="dialog"][aria-label="Day events"]'))
    document.documentElement.dataset.daySheetShown = 'true';
}).observe(document.body, { childList: true, subtree: true });

function PhoneMonthFocusFixture() {
  document.documentElement.dataset.touchDevice = String(isTouchDevice());
  // A search result opens the calendar with the event as its focus target.
  const [target, setTarget] = createSignal<CalendarFocusTarget | undefined>({
    eventId: event.eventId,
    occurrenceKey: event.occurrenceKey,
    date: DAY,
    requestId: 1,
    requestedAt: Date.now(),
  });
  const [events, setEvents] = createSignal(params.has('late') ? [] : [event]);
  // The event can load after the calendar has its focus target.
  if (params.has('late')) setTimeout(() => setEvents([event]), 300);
  const [selected, setSelected] = createSignal<string[]>([]);
  const date = () => MONTH;
  const range = () => undefined;

  return (
    <CalendarNavigationProvider
      value={{
        periodView: () => 'dayGridMonth',
        activeDate: date,
        navigationDate: date,
        displayRange: range,
        weekRange: range,
        visibleRange: range,
        gotoDate: () => {},
        navigateToDate: () => {},
        navigateToToday: () => {},
        previousPeriod: () => {},
        nextPeriod: () => {},
        changeView: () => {},
      }}
    >
      <div class="relative h-[700px] w-full bg-panel text-ink">
        <PhoneMonthBars
          range={{
            start: new Date(2026, 10, 29),
            end: new Date(2027, 0, 10),
            view: {
              type: 'dayGridMonth',
              currentStart: MONTH,
              currentEnd: new Date(2027, 0, 1),
            },
          }}
          initialDate={MONTH}
          events={events()}
          tasks={{
            selected: () => undefined,
            selectedTask: () => undefined,
            close: () => {},
            tasks: () => [],
            pending: () => false,
            failed: () => false,
            grid: {
              tasks: [],
              isOverdue: () => false,
              canComplete: () => false,
              complete: () => {},
              open: () => {},
            },
            isOverdue: () => false,
            canComplete: () => false,
            complete: () => {},
            open: () => {},
          }}
          showWeekends={!weekend}
          weekStartsOn={0}
          timeFormat="12-hour"
          loading={false}
          focusTarget={target()}
          onFocusHandled={() => setTarget(undefined)}
          onSelect={(selection, anchor) =>
            setSelected((list) => [
              ...list,
              `${selection.eventId} ${anchor.dataset.date ?? 'month'}`,
            ])
          }
        />
      </div>
      <output data-testid="selected">{selected().join(', ')}</output>
    </CalendarNavigationProvider>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('Missing fixture root');
render(
  () => (
    <AnalyticsContextProvider>
      <PosthogProvider>
        <QueryClientProvider client={queryClient}>
          <PhoneMonthFocusFixture />
        </QueryClientProvider>
      </PosthogProvider>
    </AnalyticsContextProvider>
  ),
  root
);
