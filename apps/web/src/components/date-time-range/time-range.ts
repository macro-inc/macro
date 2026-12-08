import { formatLocalDate, parseLocalDate } from '@core/util/local-date';
import { TZDateMini } from '@date-fns/tz';
import {
  addDays,
  addMinutes,
  differenceInCalendarDays,
  differenceInMinutes,
  format,
  isValid,
  parseISO,
} from 'date-fns';

/** `<input type="datetime-local">` value. */
const DATETIME_VALUE = "yyyy-MM-dd'T'HH:mm";

/**
 * A range as `DateTimeRangeFields` edits it: each end a `YYYY-MM-DD` day when
 * all day, the end day included, otherwise a local `YYYY-MM-DDTHH:mm`. An
 * unset end is empty.
 */
export interface DateTimeRangeValue {
  allDay: boolean;
  start: string;
  end: string;
}

/**
 * A time range held as dates. An all-day range spans the local days `start`
 * to `end`, both included, each at local midnight; a timed range runs from
 * the instant `start` to the instant `end`.
 */
export interface TimeRange {
  allDay: boolean;
  start: Date;
  end: Date;
}

/** No range yet: an all-day range with neither end picked. */
export const EMPTY_DATE_TIME_RANGE: DateTimeRangeValue = {
  allDay: true,
  start: '',
  end: '',
};

/** The fields' value for `range`. */
export function dateTimeRangeValue(range: TimeRange): DateTimeRangeValue {
  if (range.allDay)
    return {
      allDay: true,
      start: formatLocalDate(range.start),
      end: formatLocalDate(range.end),
    };
  return {
    allDay: false,
    start: format(range.start, DATETIME_VALUE),
    end: format(range.end, DATETIME_VALUE),
  };
}

function parseLocalDateTime(value: string): Date | undefined {
  if (!/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}$/.test(value)) return undefined;
  const date = new Date(value);
  return isValid(date) ? date : undefined;
}

/**
 * The range the fields hold once both ends are set, in whatever order they
 * were picked: a caller checks that it does not end before it starts.
 */
export function timeRangeFromValue(
  value: DateTimeRangeValue
): TimeRange | undefined {
  const parse = value.allDay ? parseLocalDate : parseLocalDateTime;
  const start = parse(value.start);
  const end = parse(value.end);
  return start && end ? { allDay: value.allDay, start, end } : undefined;
}

/**
 * Moves an all-day range's end with its start, keeping its number of days. A
 * range with no end yet becomes the start's day alone.
 */
export function moveAllDayRange<Range extends { start: string; end: string }>(
  range: Range,
  nextStart: string
): Range {
  if (nextStart === '') return { ...range, start: '', end: '' };
  const duration = differenceInCalendarDays(
    parseISO(range.end),
    parseISO(range.start)
  );
  const durationDays = Number.isFinite(duration) ? Math.max(0, duration) : 0;
  return {
    ...range,
    start: nextStart,
    end: format(addDays(parseISO(nextStart), durationDays), 'yyyy-MM-dd'),
  };
}

/** A `YYYY-MM-DDTHH:mm` value as a moment in `timeZone`, the device's when omitted. */
function clockMoment(value: string, timeZone: string | undefined): Date {
  if (!timeZone) return parseISO(value);
  const [year, month, day, hours, minutes] = (
    /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})$/.exec(value) ?? []
  )
    .slice(1)
    .map(Number);
  if (
    year === undefined ||
    month === undefined ||
    day === undefined ||
    hours === undefined ||
    minutes === undefined
  )
    return new Date(Number.NaN);
  return new TZDateMini(year, month - 1, day, hours, minutes, 0, 0, timeZone);
}

/**
 * The `YYYY-MM-DDTHH:mm` value `minutes` after `value`, counted in `timeZone`
 * (the device's when omitted), or `undefined` when `value` doesn't parse.
 */
export function addClockMinutes(
  value: string,
  minutes: number,
  timeZone?: string
): string | undefined {
  const moment = clockMoment(value, timeZone);
  if (!isValid(moment)) return undefined;
  const next = addMinutes(moment, minutes);
  const written = format(
    timeZone ? TZDateMini.tz(timeZone, next) : next,
    DATETIME_VALUE
  );
  if (clockMoment(written, timeZone).getTime() === next.getTime())
    return written;
  // In the hour a zone repeats when its clocks go back, a clock time reads as
  // its first pass, so a moment in the second pass would read back an hour
  // early. Count on the clock face instead, which keeps the result's order.
  return format(
    TZDateMini.tz('UTC', addMinutes(clockMoment(value, 'UTC'), minutes)),
    DATETIME_VALUE
  );
}

/**
 * Moves a timed range's end with its start, keeping the duration, as Google
 * Calendar does. A range with no positive duration (incomplete, or already
 * ending before it starts) keeps its end, since there is nothing to keep.
 * The duration is measured in `timeZone`, the zone the values are written in
 * (the device's when omitted), so a daylight-saving change only another zone
 * has never stretches or shrinks the range.
 */
export function moveTimedRange<Range extends { start: string; end: string }>(
  range: Range,
  nextStart: string,
  timeZone?: string
): Range {
  const duration = differenceInMinutes(
    clockMoment(range.end, timeZone),
    clockMoment(range.start, timeZone)
  );
  const end =
    Number.isFinite(duration) && duration > 0
      ? addClockMinutes(nextStart, duration, timeZone)
      : undefined;
  return end === undefined
    ? { ...range, start: nextStart }
    : { ...range, start: nextStart, end };
}

/**
 * The fields once All day turns on or off. Turning it on keeps each end's
 * day. Turning it off gives the start the next full hour after `now`, as a
 * new calendar event gets, and the end an hour later on the end's own day; a
 * range with no days yet starts on `now`'s.
 */
export function withAllDay(
  value: DateTimeRangeValue,
  allDay: boolean,
  now = new Date()
): DateTimeRangeValue {
  if (allDay === value.allDay) return value;
  if (allDay)
    return {
      allDay,
      start: value.start.slice(0, 10),
      end: value.end.slice(0, 10),
    };
  const startDay = parseLocalDate(value.start) ?? now;
  const endDay = parseLocalDate(value.end) ?? startDay;
  const hour = (now.getHours() + 1) % 24;
  const at = (day: Date, hours: number) =>
    format(
      new Date(day.getFullYear(), day.getMonth(), day.getDate(), hours),
      DATETIME_VALUE
    );
  return { allDay, start: at(startDay, hour), end: at(endDay, hour + 1) };
}
