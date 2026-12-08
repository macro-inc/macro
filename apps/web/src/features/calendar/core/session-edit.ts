import {
  endTimeOptions,
  endValueFor,
  formatDuration,
  parseTimeValue,
  splitLocalDateTime,
  type TimeOption,
} from '@app/components/date-time-range/time-options';
import { formatLocalDate, parseLocalDate } from '@core/util/local-date';
import { addMinutes, differenceInMinutes, format } from 'date-fns';
import { minutesInHour } from 'date-fns/constants';
import type { CalendarTimeFormat } from '../types';

/** Quick duration presets in the desktop planned-session editor. */
export const SESSION_DURATION_PRESETS = [15, 30, 45, 60, 90, 120] as const;

/** Quick duration presets in the phone planned-session sheet. */
export const PHONE_SESSION_DURATION_PRESETS = [30, 60, 90, 120] as const;

/** Server maximum duration for a single planned session (24 hours). */
export const MAX_SESSION_MINUTES = 24 * minutesInHour;

/** Which field a manual planned-session edit changed, recorded on its trace. */
export type SessionEditField = 'day' | 'start' | 'end' | 'duration';

export interface SessionTimeSpan {
  start: Date;
  end: Date;
}

/** Local `yyyy-MM-dd` date string for a session endpoint. */
export function sessionLocalDate(date: Date): string {
  return formatLocalDate(date);
}

/** Local `HH:mm` clock string for a session endpoint. */
export function sessionLocalTime(date: Date): string {
  return format(date, 'HH:mm');
}

/** Local `yyyy-MM-ddTHH:mm` wall-clock string for time-picker math. */
export function sessionLocalDateTime(date: Date): string {
  return `${sessionLocalDate(date)}T${sessionLocalTime(date)}`;
}

/** Span length in whole minutes, clamped to at least one minute. */
export function sessionDurationMinutes(start: Date, end: Date): number {
  return Math.max(1, differenceInMinutes(end, start));
}

/**
 * Construct a local `Date` for the requested wall-clock date and time,
 * rejecting nonexistent DST gap times where the JS runtime would otherwise
 * roll the clock forward into a different hour or day.
 */
export function buildCheckedLocalDateTime(
  dateStr: string,
  timeStr: string,
  makeDate: (
    year: number,
    month: number,
    day: number,
    hour: number,
    minute: number
  ) => Date = (year, month, day, hour, minute) =>
    new Date(year, month, day, hour, minute, 0, 0)
): Date | undefined {
  const day = parseLocalDate(dateStr);
  const minutes = parseTimeValue(timeStr);
  if (!day || minutes === undefined) return undefined;
  const year = day.getFullYear();
  const month = day.getMonth();
  const date = day.getDate();
  const hour = Math.floor(minutes / minutesInHour);
  const minute = minutes % minutesInHour;
  const built = makeDate(year, month, date, hour, minute);
  if (
    Number.isNaN(built.getTime()) ||
    built.getFullYear() !== year ||
    built.getMonth() !== month ||
    built.getDate() !== date ||
    built.getHours() !== hour ||
    built.getMinutes() !== minute
  ) {
    return undefined;
  }
  return built;
}

/** Move a session to another local day, keeping its start clock time and length. */
export function changeSessionDay(
  start: Date,
  end: Date,
  nextDay: Date
): SessionTimeSpan | undefined {
  const minutes = sessionDurationMinutes(start, end);
  const nextStart = buildCheckedLocalDateTime(
    sessionLocalDate(nextDay),
    sessionLocalTime(start)
  );
  if (!nextStart) return undefined;
  return { start: nextStart, end: addMinutes(nextStart, minutes) };
}

/** Move a session's start time on its current day, keeping its length. */
export function changeSessionStart(
  start: Date,
  end: Date,
  nextStartTime: string
): SessionTimeSpan | undefined {
  const nextStart = buildCheckedLocalDateTime(
    sessionLocalDate(start),
    nextStartTime
  );
  if (!nextStart) return undefined;
  const minutes = sessionDurationMinutes(start, end);
  return { start: nextStart, end: addMinutes(nextStart, minutes) };
}

/** Change a session's end time relative to its start, rolling past midnight if needed. */
export function changeSessionEnd(
  start: Date,
  option: Pick<TimeOption, 'value' | 'dayOffset'>
): SessionTimeSpan | undefined {
  const nextEndValue = endValueFor(sessionLocalDateTime(start), option);
  const { date, time } = splitLocalDateTime(nextEndValue);
  const nextEnd = buildCheckedLocalDateTime(date, time);
  if (!nextEnd) return undefined;
  const elapsed = differenceInMinutes(nextEnd, start);
  if (elapsed <= 0 || elapsed > MAX_SESSION_MINUTES) return undefined;
  return { start: new Date(start.getTime()), end: nextEnd };
}

/**
 * End-time picker choices computed from actual endpoint instants across DST
 * transitions, omitting nonexistent clock times and spans longer than the
 * server's 24-hour maximum.
 */
export function sessionEndTimeOptions(
  start: Date,
  timeFormat?: CalendarTimeFormat
): TimeOption[] {
  const startTime = sessionLocalTime(start);
  const options: TimeOption[] = [];
  for (const option of endTimeOptions(startTime, timeFormat)) {
    const resolved = changeSessionEnd(start, option);
    if (!resolved) continue;
    const elapsed = differenceInMinutes(resolved.end, start);
    options.push({
      ...option,
      detail: formatDuration(elapsed),
    });
  }
  return options;
}

/** Set a session's length in minutes from its current start time. */
export function changeSessionDuration(
  start: Date,
  minutes: number
): SessionTimeSpan | undefined {
  if (!Number.isFinite(minutes)) return undefined;
  const rounded = Math.round(minutes);
  if (rounded <= 0 || rounded > MAX_SESSION_MINUTES) return undefined;
  return {
    start: new Date(start.getTime()),
    end: addMinutes(start, rounded),
  };
}

const toMinuteKey = (date: Date) => Math.floor(date.getTime() / 60_000);

/** Whether two spans resolve to the same minute-aligned start and end. */
export function sameSessionSpan(
  left: SessionTimeSpan,
  right: SessionTimeSpan
): boolean {
  return (
    toMinuteKey(left.start) === toMinuteKey(right.start) &&
    toMinuteKey(left.end) === toMinuteKey(right.end)
  );
}
