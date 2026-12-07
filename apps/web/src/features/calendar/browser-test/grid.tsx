import '@fontsource-variable/inter';
import '../../../index.css';
import { ToastRegion } from '@core/component/Toast/ToastRegion';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import {
  type CalendarOccurrenceQueryRange,
  createCalendarOccurrenceQueryRange,
} from '@queries/calendar/occurrences';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { createSignal, For, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { CalendarEmbed } from '../components/CalendarEmbed';
import {
  CalendarGrid,
  type CalendarGridTaskDues,
} from '../components/CalendarGrid';
import { useCalendarOccurrenceData } from '../hooks/use-calendar-occurrence-data';
import type { CalendarGridPeriodView, CalendarSource } from '../types';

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
 * overdue.
 */
// `?drag=1` lets events move as on the calendar page, listing the events
// opened and the moves the grid asked to save instead of saving them.
const DRAG = params.get('drag') === '1';

// The events' calendar, with the inbox address meetings are read against, as
// the calendar page passes it. Only for `?drag=1`, so other views keep the
// default calendar.
const DRAG_SOURCES = new Map<string, CalendarSource>([
  [
    'calendar-1',
    {
      id: 'calendar-1',
      name: 'Calendar',
      color: 'blue',
      emailAddress: 'viewer@example.com',
      isPrimary: true,
    },
  ],
]);

function Fixture() {
  const [range, setRange] = createSignal<CalendarOccurrenceQueryRange>();
  const [opened, setOpened] = createSignal<string[]>([]);
  const [moved, setMoved] = createSignal<string[]>([]);
  const data = useCalendarOccurrenceData({
    range,
    sourceById: DRAG ? () => DRAG_SOURCES : undefined,
  });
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
            selection={{
              color: '#609fe2',
              onEventSelect: DRAG
                ? (event) => setOpened((list) => [...list, event.title])
                : undefined,
            }}
            onDatesSet={onDatesSet}
            onEventTimeChange={
              DRAG
                ? (change, event) => {
                    change.revert();
                    setMoved((list) => [...list, event?.title ?? '']);
                  }
                : undefined
            }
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
        />
      </Show>
      <Show when={DRAG}>
        <ul aria-label="Opened events" class="sr-only">
          <For each={opened()}>{(title) => <li>{title}</li>}</For>
        </ul>
        <ul aria-label="Moved events" class="sr-only">
          <For each={moved()}>{(title) => <li>{title}</li>}</For>
        </ul>
        <ToastRegion />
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
