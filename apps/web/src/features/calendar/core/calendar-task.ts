import type { TaskStatus } from '@property/utils/task-status';
import {
  addDays,
  addMinutes,
  differenceInCalendarDays,
  format,
  startOfDay,
} from 'date-fns';

/** A task as the calendar shows it, in the side panel and on its due day. */
export interface CalendarTask {
  id: string;
  title: string;
  /**
   * The due date as its pill reads it: the exact moment when it has a time,
   * otherwise the local day it falls on.
   */
  due?: Date;
  /** Whether the due date has its time of day. */
  timed: boolean;
  completed: boolean;
  /** The task's Status option. */
  status?: TaskStatus;
}

/** A local-day range, end exclusive. */
export interface CalendarTaskRange {
  start: Date;
  end: Date;
}

const DUE_FLAG_PREFIX = 'task-due:';

/** The id a task's due flag renders under, never an occurrence id. */
export function taskDueFlagId(taskId: string) {
  return `${DUE_FLAG_PREFIX}${taskId}`;
}

/** The task a rendered id flags, or none for every other chip. */
export function taskIdOfDueFlag(id: string): string | undefined {
  return id.startsWith(DUE_FLAG_PREFIX)
    ? id.slice(DUE_FLAG_PREFIX.length)
    : undefined;
}

/** Footprint a timed due marker takes on the time grid. */
export const TIMED_DUE_MARKER_MINUTES = 15;

/** The local day a task's due flag sits on: a timed due date's day too. */
export function taskDueDay(task: Pick<CalendarTask, 'due'>): Date | undefined {
  return task.due ? startOfDay(task.due) : undefined;
}

/**
 * Where a task's due date lands on a FullCalendar grid: whole-day due dates
 * sit in the all-day lane, while timed due dates pin to that hour on the
 * time grid.
 */
export function taskDueGridSpan(
  task: Pick<CalendarTask, 'due' | 'timed'>
): { start: Date; end?: Date; allDay: boolean } | undefined {
  if (!task.due) return undefined;
  if (task.timed) {
    const nextDay = startOfDay(addDays(task.due, 1));
    const end = new Date(
      Math.min(
        addMinutes(task.due, TIMED_DUE_MARKER_MINUTES).getTime(),
        nextDay.getTime()
      )
    );
    return {
      start: task.due,
      end,
      allDay: false,
    };
  }
  return { start: startOfDay(task.due), allDay: true };
}

/**
 * A task's flag as a one-day all-day item, for the lists that lay events out
 * by day (phone Month, Agenda): it sits where an all-day event would.
 */
export interface CalendarTaskDayItem<T extends CalendarTask = CalendarTask> {
  id: string;
  /** The due day, `yyyy-MM-dd`; all-day ends are exclusive. */
  start: string;
  end: string;
  allDay: true;
  isCancelled: false;
  title: string;
  task: T;
}

export function taskDayItem<T extends CalendarTask>(
  task: T
): CalendarTaskDayItem<T> | undefined {
  const day = taskDueDay(task);
  if (!day) return undefined;
  return {
    id: taskDueFlagId(task.id),
    start: format(day, 'yyyy-MM-dd'),
    end: format(addDays(day, 1), 'yyyy-MM-dd'),
    allDay: true,
    isCancelled: false,
    title: task.title,
    task,
  };
}

export function isTaskDayItem<T extends CalendarTask>(
  item: object
): item is CalendarTaskDayItem<T> {
  return 'task' in item;
}

/** The earliest moment first (whole days at their midnight), then by title. */
const compareByDue = (left: CalendarTask, right: CalendarTask) =>
  (left.due?.getTime() ?? 0) - (right.due?.getTime() ?? 0) ||
  left.title.localeCompare(right.title) ||
  left.id.localeCompare(right.id);

/**
 * Where a day's due flags go among its other items, as the grid's all-day
 * row orders them: after every event, and among themselves by due. Zero for
 * two events, so the caller's own order decides those.
 */
export function compareDueFlags(left: object, right: object): number {
  const leftFlag = isTaskDayItem(left);
  const rightFlag = isTaskDayItem(right);
  if (leftFlag && rightFlag) return compareByDue(left.task, right.task);
  return Number(leftFlag) - Number(rightFlag);
}

/** Tasks due on a day in `range`, ordered as one day's flags read. */
export function tasksDueIn<T extends CalendarTask>(
  tasks: readonly T[],
  range: CalendarTaskRange
): T[] {
  return tasks
    .filter((task) => {
      const day = taskDueDay(task);
      return day !== undefined && day >= range.start && day < range.end;
    })
    .sort(compareByDue);
}

/** Where one due window's read stands, as its paged query reports it. */
export interface DueWindowRead {
  isPending: boolean;
  isPlaceholderData: boolean;
  hasNextPage: boolean;
  hasPageData: boolean;
  isFetchNextPageError: boolean;
  error: unknown;
}

/**
 * What a due window can show. A window reads page after page until it has
 * every row (`more` asks for the next), and shows its flags only then: a
 * window cut short, by its first read failing or a later page failing, shows
 * none rather than some.
 */
export function dueWindowState(
  read: DueWindowRead
): 'loading' | 'more' | 'failed' | 'ready' {
  if (
    read.isFetchNextPageError ||
    (read.error !== null && read.error !== undefined && !read.hasPageData)
  )
    return 'failed';
  if (read.isPending || read.isPlaceholderData) return 'loading';
  if (read.hasNextPage) return 'more';
  return 'ready';
}

/** Days in one shared due-date request window. */
const TASK_WINDOW_DAYS = 91;
/** A fixed local Monday, so every page derives the same windows. */
const TASK_WINDOW_EPOCH = new Date(2024, 0, 1);

const windowIndex = (date: Date) =>
  Math.floor(
    differenceInCalendarDays(date, TASK_WINDOW_EPOCH) / TASK_WINDOW_DAYS
  );

const windowAt = (index: number): CalendarTaskRange => ({
  start: addDays(TASK_WINDOW_EPOCH, index * TASK_WINDOW_DAYS),
  end: addDays(TASK_WINDOW_EPOCH, (index + 1) * TASK_WINDOW_DAYS),
});

/**
 * The fixed windows covering a range's days. Pages request whole windows, so
 * neighbouring weeks and months share one read instead of each asking for its
 * own. A range up to a window long (a month page, an agenda window) needs at
 * most two.
 */
export function taskDueWindows(range: CalendarTaskRange): CalendarTaskRange[] {
  const lastDay = startOfDay(new Date(range.end.getTime() - 1));
  if (lastDay < startOfDay(range.start)) return [];
  const windows: CalendarTaskRange[] = [];
  for (
    let index = windowIndex(range.start);
    index <= windowIndex(lastDay);
    index += 1
  ) {
    windows.push(windowAt(index));
  }
  return windows;
}

/**
 * The bare due day a side-panel row ends with: its weekday within the coming
 * week (`Fri`), otherwise its date (`Dec 14`), with the year when it is not
 * this year's.
 */
export function taskDueLabel(due: Date, now: Date, locale: string): string {
  const days = differenceInCalendarDays(due, now);
  if (days >= 0 && days < 7) {
    return new Intl.DateTimeFormat(locale, { weekday: 'short' }).format(due);
  }
  return new Intl.DateTimeFormat(locale, {
    month: 'short',
    day: 'numeric',
    ...(due.getFullYear() === now.getFullYear() ? {} : { year: 'numeric' }),
  }).format(due);
}

/** Sidebar due label, appending the clock time when the due date is timed. */
export function taskSidebarDueLabel(
  task: Pick<CalendarTask, 'due' | 'timed'>,
  now: Date,
  locale: string,
  formatTime: (date: Date) => string
): string | undefined {
  if (!task.due) return undefined;
  const day = taskDueLabel(task.due, now, locale);
  return task.timed ? `${day} ${formatTime(task.due)}` : day;
}
