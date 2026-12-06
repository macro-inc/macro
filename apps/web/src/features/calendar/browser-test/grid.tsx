import '@fontsource-variable/inter';
import '../../../index.css';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { authKeys } from '@queries/auth/keys';
import { useCreateCalendarEventMutation } from '@queries/calendar/mutations';
import {
  type CalendarOccurrenceQueryRange,
  createCalendarOccurrenceQueryRange,
} from '@queries/calendar/occurrences';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { createSignal, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { CalendarEmbed } from '../components/CalendarEmbed';
import {
  CalendarGrid,
  type CalendarGridTaskDues,
} from '../components/CalendarGrid';
import { useCalendarOccurrenceData } from '../hooks/use-calendar-occurrence-data';
import { useCreatingEventIds } from '../hooks/use-creating-event-ids';
import type { CalendarGridPeriodView } from '../types';
import { VIEWER_ID } from './stubs/user-context';

document.documentElement.dataset.touchDevice = String(isTouchDevice());

const params = new URLSearchParams(location.search);
const VIEWS: Record<string, CalendarGridPeriodView> = {
  month: 'dayGridMonth',
  week: 'timeGridWeek',
  day: 'timeGridDay',
  threeDay: 'timeGridThreeDay',
};
const VIEW: CalendarGridPeriodView =
  VIEWS[params.get('view') ?? 'week'] ?? 'timeGridWeek';
const WEEK_STARTS_ON = params.get('weekStartsOn') === '1' ? 1 : 0;
const PAGE = params.get('surface') === 'page';
const MOVES = params.get('moves') === '1';

// A new event shows on the grid only for the signed-in viewer who made it.
if (MOVES)
  queryClient.setQueryData(authKeys.userInfo.queryKey, {
    id: VIEWER_ID,
    authenticated: true,
  });

declare global {
  interface Window {
    __moves?: string[];
    __createEvent?: (title: string, startsAt: string, endsAt: string) => void;
  }
}

const dueTask = (id: string, title: string, day: number) => ({
  id,
  title,
  due: new Date(2030, 0, day),
  timed: false,
  completed: false,
});
const TASK_DUES: CalendarGridTaskDues | undefined =
  params.get('tasks') === '1'
    ? {
        tasks: [
          dueTask('task-invoice', 'Send the invoice', 4),
          dueTask('task-venue', 'Book the venue', 4),
          dueTask('task-deposit', 'Pay the deposit', 5),
          dueTask('task-badges', 'Print the badges', 5),
        ],
        isOverdue: (taskId) => taskId === 'task-deposit',
        canComplete: () => true,
        complete: () => {},
        open: () => {},
      }
    : undefined;

/**
 * The calendar's grid over the calendar's own occurrence data: the range the
 * grid shows is the range read, as on the calendar page. `?view=` (`month`,
 * `week`, `day`, `threeDay`; the week by default) picks the view of 2 January
 * 2030, and `?weekStartsOn=1` starts weeks on Monday. `?surface=page` draws the
 * grid as the calendar page does, outside an embed, and there `?tasks=1` adds
 * four tasks due: two on Friday 4 January, two on Saturday, one of those
 * overdue, and `?moves=1` lets events be moved: each drop records the moved
 * event's id in `window.__moves` and snaps back, and `window.__createEvent`
 * creates an event on `calendar-1`.
 */
function Fixture() {
  const [range, setRange] = createSignal<CalendarOccurrenceQueryRange>();
  const data = useCalendarOccurrenceData({ range });
  const create = useCreateCalendarEventMutation();
  const creatingEventIds = useCreatingEventIds(data.visibleEvents);
  if (MOVES) {
    window.__moves = [];
    window.__createEvent = (title, startsAt, endsAt) =>
      create.mutate({
        calendarId: 'calendar-1',
        title,
        time: { kind: 'timed', startsAt, endsAt, timeZone: 'America/New_York' },
      });
  }
  const settings = {
    initialView: VIEW,
    showDayHeaders: true,
    showWeekends: true,
    weekStartsOn: WEEK_STARTS_ON,
    timeFormat: '12-hour',
  } as const;
  const onDatesSet = (info: { start: Date; end: Date }) =>
    setRange(createCalendarOccurrenceQueryRange(info.start, info.end));
  return (
    <main class="h-dvh bg-page p-4 text-ink">
      <Show
        when={PAGE}
        fallback={
          <CalendarEmbed
            initialDate={new Date(2030, 0, 2)}
            events={data.visibleEvents()}
            eventsById={data.eventsById()}
            settings={settings}
            selection={{ color: '#609fe2' }}
            onDatesSet={onDatesSet}
          />
        }
      >
        <CalendarGrid
          initialDate={new Date(2030, 0, 2)}
          events={data.visibleEvents()}
          eventsById={data.eventsById()}
          settings={{
            ...settings,
            showAllDaySlot: true,
            useNarrowDayHeaders: false,
            useNarrowEventContent: false,
          }}
          selection={{ color: '#609fe2' }}
          onDatesSet={onDatesSet}
          taskDues={TASK_DUES}
          immovableEventIds={creatingEventIds()}
          onEventTimeChange={
            MOVES
              ? (change, event) => {
                  window.__moves?.push(event?.eventId ?? 'none');
                  change.revert();
                }
              : undefined
          }
        />
      </Show>
    </main>
  );
}

const root = document.getElementById('root');
if (root)
  render(
    () => (
      <QueryClientProvider client={queryClient}>
        <Fixture />
      </QueryClientProvider>
    ),
    root
  );
