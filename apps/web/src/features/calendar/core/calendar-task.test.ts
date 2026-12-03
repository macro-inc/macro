import { differenceInCalendarDays } from 'date-fns';
import { afterEach, describe, expect, it } from 'vitest';
import {
  type CalendarTask,
  isTaskDayItem,
  taskDayItem,
  taskDueDay,
  taskDueFlagId,
  taskDueLabel,
  taskDueWindows,
  taskIdOfDueFlag,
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
