import '@fontsource-variable/inter';
import '../../../index.css';
import { interfaceLanguageReady } from '@app/lib/i18n';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { render } from 'solid-js/web';
import {
  MonthDaySheet,
  type PhoneMonthItem,
} from '../../calendar-view/components/month/MonthDaySheet';
import { MonthGrid } from '../../calendar-view/components/month/MonthGrid';
import { layoutPhoneMonthWeek } from '../../calendar-view/core/phone-month-layout';
import { AgendaDayHeader } from '../components/agenda/AgendaDayHeader';
import { AgendaEventRow } from '../components/agenda/AgendaEventRow';
import { AgendaSessionRow } from '../components/agenda/AgendaSessionRow';
import { AgendaTaskRow } from '../components/agenda/AgendaTaskRow';
import type { CalendarSessionBlock } from '../core/calendar-session';
import { taskDayItem } from '../core/calendar-task';
import type { CalendarTaskRowActions } from '../hooks/use-calendar-task-flags';
import type { CalendarEvent } from '../types';
import type { CalendarTaskItem } from '../utils/calendar-task-entity';

document.documentElement.dataset.touchDevice = String(isTouchDevice());

const CALENDAR = { id: 'mine', name: 'Mine', color: '#2563eb' };

function event(fields: Partial<CalendarEvent>): CalendarEvent {
  return {
    eventId: fields.id,
    occurrenceKey: 'single',
    title: '',
    attendees: [],
    calendar: CALENDAR,
    isCancelled: false,
    isReadOnly: false,
    ...fields,
  } as CalendarEvent;
}

const UNTITLED_HOLIDAY = event({
  id: 'untitled-holiday',
  start: '2030-01-02',
  end: '2030-01-03',
  allDay: true,
});
const OFFSITE = event({
  id: 'offsite',
  title: 'Offsite',
  start: '2030-01-02',
  end: '2030-01-05',
  allDay: true,
});
const UNTITLED_MEETING = event({
  id: 'untitled-meeting',
  start: '2030-01-02T15:00:00.000Z',
  end: '2030-01-02T16:00:00.000Z',
  allDay: false,
});
const UNTITLED_TASK = {
  id: 'task-1',
  title: '',
  due: new Date(2030, 0, 2),
  timed: false,
  completed: false,
  canceled: false,
} as CalendarTaskItem;
const PLANNED: CalendarSessionBlock = {
  id: 'session-1',
  taskId: UNTITLED_TASK.id,
  start: new Date(2030, 0, 2, 10),
  end: new Date(2030, 0, 2, 11),
  task: UNTITLED_TASK,
  blockId: 'task-session:session-1',
  kind: 'planned',
  movable: true,
};
const TASK_ACTIONS: CalendarTaskRowActions = {
  isOverdue: () => false,
  canComplete: () => true,
  complete: () => {},
  open: () => {},
};

// `?empty` opens the day sheet on a day with nothing in it.
const empty = new URLSearchParams(location.search).has('empty');
const dueItem = taskDayItem(UNTITLED_TASK);
const dayItems: PhoneMonthItem[] = empty
  ? []
  : [UNTITLED_MEETING, ...(dueItem ? [dueItem] : [])];

// The week of Wednesday 2 January 2030, as phone Month lays it out.
const WEEK = layoutPhoneMonthWeek(
  Array.from({ length: 7 }, (_, index) => {
    const date = new Date(2029, 11, 30 + index);
    return {
      date,
      events:
        index === 3
          ? [UNTITLED_HOLIDAY, UNTITLED_MEETING, ...(dueItem ? [dueItem] : [])]
          : [],
    };
  }),
  4
);

/**
 * Agenda's day header and rows, the phone Month grid and its day sheet, over
 * fixed items, each untitled so they show the surface's own words.
 */
function Fixture() {
  return (
    <main class="bg-page p-4 text-ink">
      <section aria-label="Agenda" class="flex flex-col">
        <AgendaDayHeader date={new Date(2030, 0, 2)} />
        <AgendaEventRow
          event={UNTITLED_HOLIDAY}
          timeFormat="12-hour"
          onSelect={() => {}}
        />
        <AgendaEventRow
          event={OFFSITE}
          timeFormat="12-hour"
          onSelect={() => {}}
        />
        <AgendaTaskRow
          task={UNTITLED_TASK}
          overdue={false}
          canComplete
          onComplete={() => {}}
          onOpen={() => {}}
        />
        <AgendaSessionRow
          block={PLANNED}
          timeFormat="12-hour"
          canComplete
          onComplete={() => {}}
          onSelect={() => {}}
        />
      </section>
      <section aria-label="Phone Month" class="relative h-96 w-[390px]">
        <MonthGrid
          weeks={[WEEK]}
          month={new Date(2030, 0, 1)}
          today={new Date(2030, 0, 2)}
          selected={undefined}
          capacity={4}
          cardRef={() => {}}
          isSupported={() => true}
          onPick={() => {}}
        />
      </section>
      <MonthDaySheet
        open
        date={new Date(2030, 0, 2)}
        events={dayItems}
        timeFormat="12-hour"
        tasks={TASK_ACTIONS}
        onOpenChange={() => {}}
        onCreate={() => {}}
        onSelect={() => {}}
        onOpenTask={() => {}}
        ref={() => {}}
      />
    </main>
  );
}

const root = document.getElementById('root');
if (root) {
  await interfaceLanguageReady(10_000);
  render(() => <Fixture />, root);
}
