import '@fontsource-variable/inter';
import '../../../index.css';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { calendarKeys } from '@queries/calendar/keys';
import { handleRefreshCalendar } from '@queries/calendar/sync';
import { calendarTeamKeys } from '@queries/calendar/team-keys';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { Show } from 'solid-js';
import { render } from 'solid-js/web';
import { TeamEventDetails } from '../../calendar-team/components/team-event-details';
import { TeamOooUpcomingList } from '../../calendar-view/components/CalendarSidebar';
import { useCalendarView } from '../components/CalendarViewContext';
import type { CalendarEvent } from '../types';

declare global {
  interface Window {
    calendarFixture: {
      /** Hands the app a `refresh_calendar` frame, as its socket does. */
      refreshCalendar: (payload: unknown) => void;
    };
    pageFixture: {
      /** Hides or shows the page, as switching browser tabs does. */
      setVisible: (visible: boolean) => void;
    };
    teamCacheFixture: {
      /**
       * How long ago the oldest answer of a team calendar query landed, or
       * undefined while none holds an answer.
       */
      oldestAnswerAge: () => number | undefined;
    };
  }
}
let visibility: DocumentVisibilityState = 'visible';
Object.defineProperty(document, 'visibilityState', {
  configurable: true,
  get: () => visibility,
});
Object.defineProperty(document, 'hidden', {
  configurable: true,
  get: () => visibility === 'hidden',
});
window.calendarFixture = { refreshCalendar: handleRefreshCalendar };
window.pageFixture = {
  setVisible: (visible) => {
    visibility = visible ? 'visible' : 'hidden';
    document.dispatchEvent(new Event('visibilitychange', { bubbles: true }));
  },
};
window.teamCacheFixture = {
  oldestAnswerAge: () => {
    const [scope, name] = calendarKeys.teamOutOfOffice._def;
    const answeredAt = queryClient
      .getQueryCache()
      .findAll({
        predicate: ({ queryKey: key }) =>
          key[0] === calendarTeamKeys._def[0] ||
          (key[0] === scope && key[1] === name),
      })
      .filter((query) => query.state.data !== undefined)
      .map((query) => query.state.dataUpdatedAt);
    return answeredAt.length > 0
      ? Date.now() - Math.min(...answeredAt)
      : undefined;
  },
};
document.documentElement.dataset.touchDevice = String(isTouchDevice());

/** One of the viewer's own events, as the calendar grid beside the list opens it. */
const MY_MEETING = {
  id: 'my-meeting',
  eventId: 'my-meeting',
  occurrenceKey: 'single',
  title: 'My meeting',
  calendar: { id: 'mine', name: 'Mine', color: '#2563eb' },
} as CalendarEvent;

function MyMeeting() {
  const calendarView = useCalendarView();
  return (
    <button
      type="button"
      class="mt-4 rounded-lg px-2 py-1.5 text-left text-xs hover:bg-hover"
      aria-current={
        calendarView.selectedEvent()?.id === MY_MEETING.id ? 'true' : undefined
      }
      onClick={(event) =>
        calendarView.selectEvent(MY_MEETING, event.currentTarget)
      }
    >
      My meeting
    </button>
  );
}

/** The title of the event whose details are open, as the details card shows it. */
function OpenDetails() {
  const calendarView = useCalendarView();
  return (
    <output aria-label="Open details" class="mt-4 text-xs">
      {calendarView.selectedEvent()?.title ?? ''}
    </output>
  );
}

/** A teammate's card, as the details panel shows it for a time-off row. */
function TeammateCard() {
  const calendarView = useCalendarView();
  const teammate = () => {
    const event = calendarView.selectedEvent();
    return event?.teamProjection ? event : undefined;
  };
  return (
    <Show when={teammate()}>
      {(event) => (
        <TeamEventDetails
          event={event()}
          timeFormat="12-hour"
          onOpenLink={() => {}}
        />
      )}
    </Show>
  );
}

/** The calendar sidebar's team out-of-office list over the real queries. */
function Fixture() {
  return (
    <QueryClientProvider client={queryClient}>
      <main class="flex w-72 flex-col bg-page p-4 text-ink">
        <h1 class="pb-2 text-sm font-medium">Team out of office</h1>
        <TeamOooUpcomingList />
        <MyMeeting />
        <OpenDetails />
        <TeammateCard />
      </main>
    </QueryClientProvider>
  );
}

const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
