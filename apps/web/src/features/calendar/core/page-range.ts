import {
  addDays,
  clamp,
  endOfMonth,
  isSameMonth,
  isWeekend,
  startOfDay,
  startOfMonth,
  startOfWeek,
} from 'date-fns';
import type {
  CalendarGridPeriodView,
  CalendarPeriodView,
  CalendarWeekStart,
} from '../types';

/** Logical display metadata remains available before an interactive grid mounts. */
export interface CalendarPageDateInfo {
  start: Date;
  end: Date;
  view: { type: string; currentStart: Date; currentEnd: Date };
}

/** The phone face uses five or six complete weeks beginning on the chosen day. */
export function phoneMonthRange(month: Date, weekStartsOn: 0 | 1) {
  const first = startOfMonth(month);
  const last = endOfMonth(month);
  const start = startOfWeek(first, { weekStartsOn });
  const dayCount = Math.max(
    35,
    Math.ceil(
      (last.getDate() + ((first.getDay() - weekStartsOn + 7) % 7)) / 7
    ) * 7
  );
  return {
    start,
    end: addDays(start, dayCount),
    dayCount,
    weekCount: dayCount / 7,
  };
}

/** Plan the displayed range without mounting a calendar renderer. */
export function calendarPageRange(
  date: Date,
  view: CalendarGridPeriodView,
  options: {
    weekStartsOn: 0 | 1;
    showWeekends: boolean;
    phone: boolean;
  }
) {
  if (view === 'dayGridMonth' && options.phone)
    return phoneMonthRange(date, options.weekStartsOn);
  let start = startOfDay(date);
  let end: Date;
  if (view === 'dayGridMonth') {
    start = startOfWeek(startOfMonth(date), {
      weekStartsOn: options.weekStartsOn,
    });
    end = addDays(
      startOfWeek(endOfMonth(date), { weekStartsOn: options.weekStartsOn }),
      7
    );
  } else if (view === 'timeGridWeek') {
    start = startOfWeek(date, { weekStartsOn: options.weekStartsOn });
    end = addDays(start, 7);
  } else {
    if (view === 'timeGridDay' && !options.showWeekends)
      while (isWeekend(start)) start = addDays(start, 1);
    end = addDays(start, view === 'timeGridThreeDay' ? 3 : 1);
  }
  if (!options.showWeekends) {
    while (isWeekend(start)) start = addDays(start, 1);
    while (isWeekend(addDays(end, -1))) end = addDays(end, -1);
  }
  return { start, end };
}

/** The day a period's title names: the shown date, or the nearest day its page shows when that date is a hidden weekend. */
export function calendarTitleDate(
  date: Date,
  view: CalendarPeriodView,
  options: { weekStartsOn: CalendarWeekStart; showWeekends: boolean }
) {
  if (view === 'dayGridMonth' || view === 'agenda') return date;
  const { start, end } = calendarPageRange(date, view, {
    ...options,
    phone: false,
  });
  return clamp(date, { start, end: addDays(end, -1) });
}

/** A chosen month's day moved off a hidden weekend onto a weekday of that month, so a time grid lands on a page that shows the month. */
export function calendarMonthTarget(
  date: Date,
  view: CalendarPeriodView,
  showWeekends: boolean
) {
  if (showWeekends || view === 'dayGridMonth' || view === 'agenda') return date;
  let target = date;
  while (isWeekend(target)) target = addDays(target, 1);
  if (isSameMonth(target, date)) return target;
  target = date;
  while (isWeekend(target)) target = addDays(target, -1);
  return target;
}

export function calendarPageDateInfo(
  date: Date,
  view: CalendarGridPeriodView,
  options: Parameters<typeof calendarPageRange>[2]
): CalendarPageDateInfo {
  const range = calendarPageRange(date, view, options);
  const currentStart =
    view === 'dayGridMonth' ? startOfMonth(date) : range.start;
  return {
    ...range,
    view: {
      type: view,
      currentStart,
      currentEnd:
        view === 'dayGridMonth'
          ? startOfDay(addDays(endOfMonth(date), 1))
          : range.end,
    },
  };
}
