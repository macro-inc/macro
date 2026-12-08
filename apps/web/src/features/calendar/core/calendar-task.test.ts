import { differenceInCalendarDays } from 'date-fns';
import { afterEach, describe, expect, it } from 'vitest';
import { layoutPhoneMonthWeek } from '../../calendar-view/core/phone-month-layout';
import { agendaEventsByDay } from '../primitives/agenda-window';
import {
  type CalendarTask,
  dueWindowState,
  isTaskDayItem,
  taskDayItem,
  taskDueDay,
  taskDueFlagId,
  taskDueGridSpan,
  taskDueLabel,
  taskDueWindows,
  taskIdOfDueFlag,
  taskSidebarDueLabel,
  tasksDueIn,
} from './calendar-task';

const task = (
  id: string,
  due: Date | undefined,
  overrides: Partial<CalendarTask> = {}
): CalendarTask => ({
  id,
  title: id,
  due,
  timed: false,
  completed: false,
  ...overrides,
});

const systemTimeZone = process.env.TZ;
afterEach(() => {
  process.env.TZ = systemTimeZone;
});

describe('due flag ids', () => {
  it('names the task a flag renders for, and no task for an occurrence', () => {
    expect(taskIdOfDueFlag(taskDueFlagId('task-1'))).toBe('task-1');
    expect(taskIdOfDueFlag('event-1:2026-12-03')).toBeUndefined();
  });
});

describe('taskDueWindows', () => {
  it('shares one window across the weeks and months inside it', () => {
    const week = taskDueWindows({
      start: new Date(2026, 11, 7),
      end: new Date(2026, 11, 14),
    });
    const nextWeek = taskDueWindows({
      start: new Date(2026, 11, 14),
      end: new Date(2026, 11, 21),
    });
    expect(week).toHaveLength(1);
    expect(nextWeek).toEqual(week);
    expect(week[0]!.start <= new Date(2026, 11, 7)).toBe(true);
    expect(week[0]!.end >= new Date(2026, 11, 14)).toBe(true);
  });

  it('covers a range across a window boundary with the two windows meeting', () => {
    const [first] = taskDueWindows({
      start: new Date(2026, 11, 7),
      end: new Date(2026, 11, 8),
    });
    const lastDay = new Date(first!.end);
    lastDay.setDate(lastDay.getDate() - 1);
    const across = taskDueWindows({
      start: lastDay,
      end: new Date(
        lastDay.getFullYear(),
        lastDay.getMonth(),
        lastDay.getDate() + 2
      ),
    });
    expect(across).toHaveLength(2);
    expect(across[0]).toEqual(first);
    expect(across[1]!.start).toEqual(first!.end);
  });

  it('needs at most two windows for a phone month or an agenda window', () => {
    for (let offset = 0; offset < 91; offset += 1) {
      const start = new Date(2026, 0, 1 + offset);
      const end = new Date(2026, 0, 1 + offset + 42);
      const windows = taskDueWindows({ start, end });
      expect(windows.length).toBeLessThanOrEqual(2);
      expect(windows[0]!.start <= start).toBe(true);
      expect(windows.at(-1)!.end >= end).toBe(true);
      for (const window of windows) {
        expect(differenceInCalendarDays(window.end, window.start)).toBe(91);
      }
    }
  });

  it('asks for nothing for an empty range', () => {
    const day = new Date(2026, 11, 7);
    expect(taskDueWindows({ start: day, end: day })).toEqual([]);
  });
});

describe('tasksDueIn', () => {
  it('keeps the tasks due on the range days, earliest moment then title first', () => {
    const range = { start: new Date(2026, 11, 7), end: new Date(2026, 11, 14) };
    const tasks = [
      task('undated', undefined),
      task('before', new Date(2026, 11, 6, 23, 59), { timed: true }),
      task('late', new Date(2026, 11, 8, 17), { timed: true }),
      task('b-whole', new Date(2026, 11, 8)),
      task('a-whole', new Date(2026, 11, 8)),
      task('last-day', new Date(2026, 11, 13, 23, 30), { timed: true }),
      task('after', new Date(2026, 11, 14)),
    ];
    expect(tasksDueIn(tasks, range).map((item) => item.id)).toEqual([
      'a-whole',
      'b-whole',
      'late',
      'last-day',
    ]);
  });
});

describe('taskDayItem', () => {
  it('sits one all-day slot on the local day its due date falls on', () => {
    const due = new Date('2026-12-04T03:30:00Z');
    process.env.TZ = 'UTC';
    expect(taskDayItem(task('t', due, { timed: true }))).toMatchObject({
      id: taskDueFlagId('t'),
      start: '2026-12-04',
      end: '2026-12-05',
      allDay: true,
    });
    process.env.TZ = 'America/New_York';
    expect(taskDayItem(task('t', due, { timed: true }))).toMatchObject({
      start: '2026-12-03',
      end: '2026-12-04',
    });
    expect(taskDueDay({ due })).toEqual(new Date(2026, 11, 3));
  });

  it('gives an undated task no slot, and tells task slots from events', () => {
    expect(taskDayItem(task('t', undefined))).toBeUndefined();
    const item = taskDayItem(task('t', new Date(2026, 11, 4)))!;
    expect(isTaskDayItem(item)).toBe(true);
    expect(isTaskDayItem({ id: 'event', start: '2026-12-04' })).toBe(false);
  });
});

describe("due flags among a day's events", () => {
  const day = new Date(2026, 11, 8);
  const flag = (id: string, due: Date) =>
    taskDayItem(task(id, due, { timed: true }))!;
  const event = (id: string, start: string, end: string, allDay = false) => ({
    id,
    start,
    end,
    allDay,
    isCancelled: false,
  });

  it('lists flags after the all-day events in Agenda, by due time', () => {
    const [agendaDay] = agendaEventsByDay(
      [
        flag('a-evening', new Date(2026, 11, 8, 17)),
        event('timed', '2026-12-08T08:00:00', '2026-12-08T09:00:00'),
        flag('z-morning', new Date(2026, 11, 8, 9)),
        event('z-offsite', '2026-12-08', '2026-12-09', true),
      ],
      day,
      1
    );
    expect(agendaDay!.events.map((item) => item.id)).toEqual([
      'z-offsite',
      taskDueFlagId('z-morning'),
      taskDueFlagId('a-evening'),
      'timed',
    ]);
  });

  it('keeps phone Month bars for events when a day overflows', () => {
    const items = [
      flag('due', new Date(2026, 11, 8, 9)),
      event('early', '2026-12-08T08:00:00', '2026-12-08T09:00:00'),
      event('late', '2026-12-08T10:00:00', '2026-12-08T11:00:00'),
    ];
    const layout = layoutPhoneMonthWeek([{ date: day, events: items }], 2);
    expect(layout.bars.map((bar) => bar.event.id)).toEqual(['early']);
    expect(layout.hidden).toEqual([2]);
  });
});

describe('dueWindowState', () => {
  const answered = {
    isPending: false,
    isPlaceholderData: false,
    hasNextPage: false,
    hasPageData: true,
    isFetchNextPageError: false,
    error: null,
  };

  it('reads on while the window has another page, and shows it only then', () => {
    expect(dueWindowState({ ...answered, hasNextPage: true })).toBe('more');
    expect(dueWindowState(answered)).toBe('ready');
  });

  it('shows nothing for a window cut short', () => {
    expect(
      dueWindowState({
        ...answered,
        hasNextPage: true,
        isFetchNextPageError: true,
        error: new Error('page'),
      })
    ).toBe('failed');
    expect(
      dueWindowState({
        ...answered,
        hasPageData: false,
        error: new Error('first read'),
      })
    ).toBe('failed');
  });

  it('keeps a window it has through a failed refresh, and waits for one it has not', () => {
    expect(dueWindowState({ ...answered, error: new Error('refresh') })).toBe(
      'ready'
    );
    expect(
      dueWindowState({ ...answered, isPending: true, hasPageData: false })
    ).toBe('loading');
  });
});

describe('taskDueLabel', () => {
  const now = new Date(2026, 11, 3, 15);

  it('names the weekday within the coming week', () => {
    expect(taskDueLabel(new Date(2026, 11, 3), now, 'en-US')).toBe('Thu');
    expect(taskDueLabel(new Date(2026, 11, 9, 18), now, 'en-US')).toBe('Wed');
  });

  it('names the date from a week out, and for overdue tasks', () => {
    expect(taskDueLabel(new Date(2026, 11, 10), now, 'en-US')).toBe('Dec 10');
    expect(taskDueLabel(new Date(2026, 11, 2), now, 'en-US')).toBe('Dec 2');
  });

  it('adds the year when it is not this one', () => {
    expect(taskDueLabel(new Date(2027, 0, 14), now, 'en-US')).toBe(
      'Jan 14, 2027'
    );
    expect(taskDueLabel(new Date(2025, 11, 1), now, 'en-US')).toBe(
      'Dec 1, 2025'
    );
  });
});

describe('taskDueGridSpan', () => {
  it('places whole-day due dates in the all-day lane and timed due dates on the time grid', () => {
    expect(taskDueGridSpan({ due: undefined, timed: false })).toBeUndefined();
    expect(
      taskDueGridSpan({ due: new Date(2026, 11, 8, 0, 0), timed: false })
    ).toEqual({
      start: new Date(2026, 11, 8, 0, 0),
      allDay: true,
    });
    expect(
      taskDueGridSpan({ due: new Date(2026, 11, 9, 16, 0), timed: true })
    ).toEqual({
      start: new Date(2026, 11, 9, 16, 0),
      end: new Date(2026, 11, 9, 16, 15),
      allDay: false,
    });
    expect(
      taskDueGridSpan({ due: new Date(2026, 11, 9, 23, 50), timed: true })
    ).toEqual({
      start: new Date(2026, 11, 9, 23, 50),
      end: new Date(2026, 11, 10, 0, 0),
      allDay: false,
    });
  });
});

describe('taskSidebarDueLabel', () => {
  const now = new Date(2026, 11, 8, 11);
  const formatTime = (date: Date) => `${date.getHours()}h`;

  it('appends the clock time only when the due date has a time', () => {
    expect(
      taskSidebarDueLabel(
        { due: undefined, timed: false },
        now,
        'en-US',
        formatTime
      )
    ).toBeUndefined();
    expect(
      taskSidebarDueLabel(
        { due: new Date(2026, 11, 10), timed: false },
        now,
        'en-US',
        formatTime
      )
    ).toBe('Thu');
    expect(
      taskSidebarDueLabel(
        { due: new Date(2026, 11, 9, 16, 0), timed: true },
        now,
        'en-US',
        formatTime
      )
    ).toBe('Wed 16h');
  });
});
