import {
  dateTimeSeparator,
  formatClockRange,
  formatClockTime,
} from '@app/components/date-time-range/clock-format';
import {
  dayTimeOptions,
  endTimeOptions,
  type TimeOption,
} from '@app/components/date-time-range/time-options';
import type { GanttDate } from '@app/components/gantt/gantt-date';
import { toGanttInstant } from '@app/components/gantt/gantt-time';
import { useCalendarPreferences } from '@app/features/calendar/utils/preferences';
import { formatLocale } from '@app/lib/i18n';
import {
  addDays,
  addHours,
  addMinutes,
  differenceInCalendarDays,
  differenceInMinutes,
  endOfDay,
  format,
  isSameDay,
  startOfDay,
  startOfHour,
} from 'date-fns';
import { match } from 'ts-pattern';
import { SYSTEM_PROPERTY_IDS } from '../identifiers';
import type { Property } from '../types';
import { localeDateFormat } from './date-format';
import { isDateProperty } from './typeGuards';

/** Which end of a task's or project's dates the picker sets. */
export type DateField = 'start' | 'due';

/** Offer one Start control immediately before Due, even when Start is already visible. */
export function withStartDateBeforeDue<
  T extends { propertyDefinitionId: string },
>(properties: readonly T[], start: T): readonly T[] {
  const withoutStart = properties.filter(
    (property) =>
      property.propertyDefinitionId !== SYSTEM_PROPERTY_IDS.START_DATE
  );
  const due = withoutStart.findIndex(
    (property) => property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.DUE_DATE
  );
  if (due < 0) return properties;
  return [...withoutStart.slice(0, due), start, ...withoutStart.slice(due)];
}

/**
 * A task's or project's Start Date and Due Date. Without `timed` each is a
 * whole local day; with it, each end is an exact moment with its time of day.
 */
export type StartDue = {
  start: Date | null;
  due: Date | null;
  timed?: boolean;
  /** With times, an end saved as a whole day, read without a time. */
  wholeDay?: DateField;
};

const dayFormat = () =>
  localeDateFormat('day', { month: 'short', day: 'numeric' });

const dayYearFormat = () =>
  localeDateFormat('day-year', {
    month: 'short',
    day: 'numeric',
    year: 'numeric',
  });

/**
 * The range a dates cell shows when a start is set: `Nov 23 → Nov 27`, the
 * year added once when it is not the current one and on both ends when they
 * differ, `Nov 23 →` without a due date, or the one date when both fall on
 * the same day. Without a start there is no range; the cell keeps the due
 * date's own text.
 */
function formatStartDue(
  dates: Pick<StartDue, 'start' | 'due'>,
  now: Date
): string | undefined {
  const { start, due } = dates;
  if (!start) return undefined;
  if (!due) {
    const format =
      start.getFullYear() === now.getFullYear() ? dayFormat() : dayYearFormat();
    return `${format.format(start)} →`;
  }
  if (isSameDay(start, due)) {
    const format =
      due.getFullYear() === now.getFullYear() ? dayFormat() : dayYearFormat();
    return format.format(due);
  }
  if (start.getFullYear() !== due.getFullYear()) {
    return `${dayYearFormat().format(start)} → ${dayYearFormat().format(due)}`;
  }
  const end =
    due.getFullYear() === now.getFullYear()
      ? dayFormat().format(due)
      : dayYearFormat().format(due);
  return `${dayFormat().format(start)} → ${end}`;
}

/** Whether times read on a 12-hour clock, as the calendar shows them. */
export function clockIs12Hour(): boolean {
  const [preferences] = useCalendarPreferences();
  return preferences.timeFormat === '12-hour';
}

/**
 * `formatStartDue` for a narrow list cell or card: times of day are compact,
 * as on a calendar event (`Nov 26, 2–4pm`, `Nov 26, 2pm`). A range across
 * days reads as its days alone (`Nov 26 → Nov 28`), as whole days do, since
 * both times do not fit; the pill and the picker show them.
 */
export function formatStartDueCompact(
  dates: StartDue,
  now = new Date()
): string | undefined {
  const { start, due, wholeDay } = dates;
  if (!dates.timed || (start && due && !isSameDay(start, due))) {
    return formatStartDue({ start, due }, now);
  }
  const clock = clockIs12Hour() ? '12-hour' : '24-hour';
  const locale = formatLocale();
  const withYear =
    (start && start.getFullYear() !== now.getFullYear()) ||
    (due && due.getFullYear() !== now.getFullYear());
  const day = (date: Date) =>
    (withYear ? dayYearFormat() : dayFormat()).format(date);
  const at = (end: DateField, date: Date) =>
    wholeDay === end
      ? day(date)
      : `${day(date)}${dateTimeSeparator(locale)}${formatClockTime(date, clock, { compact: true, locale })}`;
  if (!start) return due ? at('due', due) : undefined;
  if (!due) return `${at('start', start)} →`;
  if (wholeDay === 'start') return at('due', due);
  if (wholeDay === 'due') return `${at('start', start)} → ${day(due)}`;
  if (start.getTime() === due.getTime()) return at('due', due);
  return `${day(start)}${dateTimeSeparator(locale)}${formatClockRange(start, due, clock, { separator: '–', locale })}`;
}

/** `day` at the local clock time `minutes` past its midnight, whatever DST does that day. */
function atClock(day: Date, minutes: number): Date {
  const at = new Date(day);
  at.setHours(0, minutes, 0, 0);
  return at;
}

/** The dates after a pick, and the ends it changed in the order to save them. */
export type PickedDates = { dates: StartDue; changed: DateField[] };

const ENDS: readonly DateField[] = ['start', 'due'];

// The last time of day the time lists offer.
const LAST_CLOCK_MINUTES = 23 * 60 + 45;

/** Whether `field` of `dates` holds a time of day. */
export function hasTimeAt(dates: StartDue, field: DateField): boolean {
  return !!dates.timed && dates[field] != null && dates.wholeDay !== field;
}

/**
 * The clock times `field`'s picker lists. Due times on a timed start's day
 * count on from the start with the length each gives, as an event's end
 * times do.
 */
export function pickerTimeOptions(
  dates: StartDue,
  field: DateField,
  hour12: boolean
): TimeOption[] {
  const { start, due, wholeDay } = dates;
  if (field === 'due' && start && (!due || isSameDay(start, due))) {
    const ends = endTimeOptions(format(start, 'HH:mm'), hour12);
    // Beside a date without a time there is no length to label times with.
    return wholeDay
      ? ends.map((option) => ({ ...option, detail: undefined }))
      : ends;
  }
  return dayTimeOptions(hour12);
}

function timedEndsOf(dates: StartDue): DateField[] {
  return ENDS.filter((end) => hasTimeAt(dates, end));
}

/** `start` and `due`, with a time of day on each set end in `timedEnds`. */
function withTimedEnds(
  start: Date | null,
  due: Date | null,
  timedEnds: readonly DateField[]
): StartDue {
  const dates = { start, due };
  const timed = ENDS.filter(
    (end) => dates[end] != null && timedEnds.includes(end)
  );
  if (timed.length === 0) return dates;
  const wholeDay = ENDS.find(
    (end) => dates[end] != null && !timed.includes(end)
  );
  return { ...dates, timed: true, ...(wholeDay ? { wholeDay } : {}) };
}

/**
 * The dates once `field` is set to `value`, by the rules between them. A
 * start on a day after the due date moves the due date with it, keeping the
 * days between, as a calendar event's end follows its start. A due date on a
 * day before the start pulls the start back to that day, as the server does
 * for every other writer. An end that moves keeps its time of day, and a
 * start without one stays at the start of its day. On one day, a due date
 * without a time is held at the end of that day rather than before a start
 * with one; between two times, the end that was set takes the other with it.
 */
function moveTo(
  dates: StartDue,
  field: DateField,
  value: Date,
  timedEnds: readonly DateField[]
): PickedDates {
  const timedAt = (end: DateField) => timedEnds.includes(end);
  const changed: DateField[] = [field];
  // A start that moves is saved before a due date, and a due date before a
  // start that moves past the saved one; the editor reorders the second case.
  const alsoChanged = (end: DateField) => {
    if (changed.includes(end)) return;
    if (field === 'due') changed.unshift(end);
    else changed.push(end);
  };

  let { start, due } = dates;
  if (field === 'start') start = timedAt('start') ? value : startOfDay(value);
  else due = value;

  if (
    field === 'start' &&
    start &&
    dates.due &&
    differenceInCalendarDays(start, dates.due) > 0
  ) {
    const between = dates.start
      ? Math.max(0, differenceInCalendarDays(dates.due, dates.start))
      : 0;
    due = addDays(
      dates.due,
      differenceInCalendarDays(start, dates.due) + between
    );
    alsoChanged('due');
  }

  if (
    field === 'due' &&
    due &&
    dates.start &&
    differenceInCalendarDays(due, dates.start) < 0
  ) {
    const moved = addDays(
      dates.start,
      differenceInCalendarDays(due, dates.start)
    );
    start = timedAt('start') ? moved : startOfDay(moved);
    alsoChanged('start');
  }

  if (start && due && start > due) {
    if (!timedAt('due')) {
      due = endOfDay(due);
      alsoChanged('due');
    } else if (field === 'due') {
      start = due;
      alsoChanged('start');
    } else {
      due = start;
      alsoChanged('due');
    }
  }

  return { dates: withTimedEnds(start, due, timedEnds), changed };
}

/**
 * A day picked for `field` from its suggestions or calendar: the date stays
 * without a time, a start at the start of its day and a due date at the
 * moment the suggestion gives it. The other date follows the rules between
 * them (`moveTo`).
 */
export function pickDay(
  dates: StartDue,
  field: DateField,
  date: Date
): PickedDates {
  return moveTo(
    dates,
    field,
    date,
    timedEndsOf(dates).filter((end) => end !== field)
  );
}

/** `field`, which has a time, moved to `day` at the same time of day. */
export function changeDay(
  dates: StartDue,
  field: DateField,
  day: Date
): PickedDates {
  const value = dates[field];
  const at = value
    ? addDays(value, differenceInCalendarDays(day, value))
    : startOfDay(day);
  return moveTo(dates, field, at, timedEndsOf(dates));
}

/**
 * Add time on `field`: the next full hour after `now`, on the date's own day
 * (or the other date's), or that very hour when neither date is set. On the
 * day of the other date's time, it keeps to its side of it, as a calendar
 * event's end does: a due date gets the hour after the start, and a start
 * no later than an hour before the due date. The other date keeps its own
 * time, or stays without one.
 */
export function addTime(
  dates: StartDue,
  field: DateField,
  now = new Date()
): PickedDates {
  const other: DateField = field === 'start' ? 'due' : 'start';
  const timedEnds = [...timedEndsOf(dates), field];
  const set = dates[field] ?? dates[other];
  if (!set) {
    return moveTo(dates, field, addHours(startOfHour(now), 1), timedEnds);
  }

  const day = startOfDay(set);
  const nextHour = ((now.getHours() + 1) % 24) * 60;
  const otherAt = dates[other];
  const otherClock =
    otherAt && hasTimeAt(dates, other) && isSameDay(day, otherAt)
      ? otherAt.getHours() * 60 + otherAt.getMinutes()
      : undefined;
  const minutes = match(field)
    .with('due', () =>
      otherClock === undefined
        ? nextHour
        : Math.max(otherClock, Math.min(otherClock + 60, LAST_CLOCK_MINUTES))
    )
    .with('start', () =>
      otherClock === undefined
        ? nextHour
        : Math.min(nextHour, Math.max(0, otherClock - 60))
    )
    .exhaustive();
  const at = atClock(day, minutes);
  // A due date never lands before the start's exact moment, seconds and all.
  const value =
    field === 'due' && otherClock !== undefined && otherAt && at < otherAt
      ? otherAt
      : at;
  return moveTo(dates, field, value, timedEnds);
}

/** A moment with its time of day picked for `field`, as a typed `3pm` gives it. */
export function pickMoment(
  dates: StartDue,
  field: DateField,
  at: Date
): PickedDates {
  return moveTo(dates, field, at, [...timedEndsOf(dates), field]);
}

/** Remove time on `field`: it reads as a whole day again. */
export function removeTime(dates: StartDue, field: DateField): PickedDates {
  const value = dates[field];
  if (!value) return { dates, changed: [] };
  return moveTo(
    dates,
    field,
    startOfDay(value),
    timedEndsOf(dates).filter((end) => end !== field)
  );
}

/** Clear `field`; the other date keeps its value and time. */
export function clearDate(dates: StartDue, field: DateField): PickedDates {
  const next = { ...dates, [field]: null };
  return {
    dates: withTimedEnds(next.start, next.due, timedEndsOf(dates)),
    changed: [field],
  };
}

/**
 * The dates after a clock time is picked for `field`, as minutes past the
 * midnight of `day`. A new start time moves the due date with it, keeping
 * the length, as a calendar event's end follows its start. With no length to
 * keep (no start yet, a start after the due date, or an end saved without a
 * time), a start time past the due date moves the due date to it, and one
 * before it leaves the due date as it is. A due time before the start moves
 * the start back to it.
 */
export function pickTime(
  dates: StartDue,
  field: DateField,
  day: Date,
  minutes: number
): PickedDates {
  const at = atClock(day, minutes);
  // An end a pick gives a time no longer stands for a whole day.
  const timed = (next: StartDue, changed: DateField[]) => ({
    dates:
      next.wholeDay && changed.includes(next.wholeDay)
        ? { ...next, wholeDay: undefined }
        : next,
    changed,
  });
  if (field === 'start') {
    const { start, due, wholeDay } = dates;
    if (start && due && due >= start && !wholeDay) {
      return timed(
        {
          ...dates,
          start: at,
          due: addMinutes(at, differenceInMinutes(due, start)),
        },
        ['start', 'due']
      );
    }
    if (due && at > due) {
      // A due date without a time on the start's day is held at the end of
      // that day rather than given the start's time.
      if (wholeDay === 'due' && isSameDay(at, due)) {
        return {
          dates: { ...dates, start: at, due: endOfDay(due) },
          changed: ['start', 'due'],
        };
      }
      return timed({ ...dates, start: at, due: at }, ['start', 'due']);
    }
    return timed({ ...dates, start: at }, ['start']);
  }
  if (dates.start && at < dates.start) {
    return timed({ ...dates, start: at, due: at }, ['start', 'due']);
  }
  return timed({ ...dates, due: at }, ['due']);
}

/** One end a timeline drag saves: its new moment and whether it keeps a time. */
export type RescheduledEnd = {
  field: DateField;
  value: Date;
  hasTime: boolean;
};

/** A task's or project's Start Date, Due Date and created date. */
export type TimelineEnds = {
  start: GanttDate;
  due: GanttDate;
  /** Whether the due date has its time of day set. */
  dueHasTime?: boolean;
  created: GanttDate;
};

/**
 * Whether a task or project without a Start Date starts on a timeline at its
 * due date: one that came before its creation, or before the day it was
 * created for a due date without a time, which covers its whole day.
 */
export function startsAtDue(ends: TimelineEnds): boolean {
  if (ends.start != null) return false;
  const due = toGanttInstant(ends.due);
  const created = toGanttInstant(ends.created);
  if (!due || !created) return false;
  return ends.dueHasTime
    ? due < created
    : differenceInCalendarDays(due, created) < 0;
}

/**
 * A task's or project's timeline bar: from its Start Date, or without one
 * from its created date, or from its due date when that came first, as if it
 * had been created then.
 */
export function timelineDates(ends: TimelineEnds) {
  return {
    start: ends.start ?? (startsAtDue(ends) ? ends.due : ends.created),
    end: ends.due,
  };
}

/**
 * The saves a timeline drag makes from the range the bar was dropped at:
 * each end that changed (by day for whole days, by moment for times), the
 * due date first when the new start passes the saved due date, as the
 * server keeps a start on or before it. A bar without a start gains one only
 * when its start moved, or, drawn from its due date (`startsAtDue`), when its
 * due date moved, so its start stays where the bar showed it. A timed
 * bar's `wholeDay` end, saved without a time, stays a whole day, held at the
 * same time of its new day (midnight, or the end of a day a suggestion picked)
 * so it never lands before a start on that day.
 */
export function rescheduledStartDue(
  previous: {
    start: Date;
    due: Date | null;
    wholeDay?: DateField;
    startsAtDue?: boolean;
  },
  range: { start: Date; end: Date; allDay: boolean }
): RescheduledEnd[] {
  const wholeDay = (field: DateField) =>
    range.allDay || previous.wholeDay === field;
  const moved = (field: DateField, before: Date | null, after: Date) =>
    !before ||
    (wholeDay(field)
      ? !isSameDay(before, after)
      : before.getTime() !== after.getTime());
  const onDayOf = (before: Date | null, after: Date) =>
    before
      ? addDays(before, differenceInCalendarDays(after, before))
      : startOfDay(after);
  // A start without a time is held at the start of its new day, never after
  // a due date on it; a due date at the time of day it was held at.
  const heldOn = (field: DateField, before: Date | null, value: Date) =>
    field === 'start' ? startOfDay(value) : onDayOf(before, value);
  const end = (
    field: DateField,
    before: Date | null,
    value: Date
  ): RescheduledEnd => ({
    field,
    value:
      wholeDay(field) && !range.allDay ? heldOn(field, before, value) : value,
    hasTime: !wholeDay(field),
  });
  const ends: RescheduledEnd[] = [];
  const dueMoved = moved('due', previous.due, range.end);
  if (
    moved('start', previous.start, range.start) ||
    (previous.startsAtDue && dueMoved)
  ) {
    ends.push(end('start', previous.start, range.start));
  }
  if (dueMoved) {
    ends.push(end('due', previous.due, range.end));
  }
  // A due date without a time that the start lands after on its own day is
  // held at the end of that day, so the server never pulls the start back.
  const start =
    ends.find((saved) => saved.field === 'start')?.value ?? previous.start;
  const dueIndex = ends.findIndex((saved) => saved.field === 'due');
  const due =
    ends.find((saved) => saved.field === 'due')?.value ?? previous.due;
  if (
    !range.allDay &&
    previous.wholeDay === 'due' &&
    due &&
    start > due &&
    isSameDay(start, due)
  ) {
    const held: RescheduledEnd = {
      field: 'due',
      value: endOfDay(due),
      hasTime: false,
    };
    if (dueIndex >= 0) ends[dueIndex] = held;
    else ends.push(held);
  }
  if (ends.length === 2 && previous.due && start > previous.due) {
    ends.reverse();
  }
  return ends;
}

function dayOf(property: Property | undefined): Date | null {
  if (!property || !isDateProperty(property) || property.value == null) {
    return null;
  }
  return new Date(property.value);
}

/** The ends a Start Date and a Due Date property hold. */
export function startDueOf(
  start: Property | undefined,
  due: Property | undefined
): StartDue {
  const hasTime = (end: Property | undefined) =>
    !!end && isDateProperty(end) && end.hasTime === true;
  const dates = { start: dayOf(start), due: dayOf(due) };
  if (!hasTime(start) && !hasTime(due)) return dates;
  const wholeDay: DateField | undefined =
    dates.start && dates.due && hasTime(start) !== hasTime(due)
      ? hasTime(start)
        ? 'due'
        : 'start'
      : undefined;
  return { ...dates, timed: true, ...(wholeDay ? { wholeDay } : {}) };
}

/** The end a Start Date or Due Date definition holds, or none for others. */
export function dateFieldOf(definitionId: string): DateField | undefined {
  if (definitionId === SYSTEM_PROPERTY_IDS.START_DATE) return 'start';
  if (definitionId === SYSTEM_PROPERTY_IDS.DUE_DATE) return 'due';
  return undefined;
}
