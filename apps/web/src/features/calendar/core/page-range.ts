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

/** Week settings that decide which days a time-grid page shows. */
export interface CalendarPageOptions {
  weekStartsOn: CalendarWeekStart;
  showWeekends: boolean;
}

/** The day a period's title names: the shown date, or the nearest day its page shows when that date is a hidden weekend. */
export function calendarTitleDate(
  date: Date,
  view: CalendarPeriodView,
  options: CalendarPageOptions
) {
  if (view === 'dayGridMonth' || view === 'agenda') return date;
  const { start, end } = calendarPageRange(date, view, {
    ...options,
    phone: false,
  });
  return clamp(date, { start, end: addDays(end, -1) });
}

/** A chosen month's day, moved off a hidden weekend only when its page would show none of that month. */
export function calendarMonthTarget(
  date: Date,
  view: CalendarPeriodView,
  options: CalendarPageOptions
) {
  const shown = calendarTitleDate(date, view, options);
  if (isSameMonth(shown, date)) return date;
  const step = shown < date ? 1 : -1;
  let target = date;
  while (isWeekend(target)) target = addDays(target, step);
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
