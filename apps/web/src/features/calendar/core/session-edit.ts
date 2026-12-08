import {
  endValueFor,
  parseTimeValue,
  splitLocalDateTime,
  type TimeOption,
} from '@app/components/date-time-range/time-options';
import { formatLocalDate, parseLocalDate } from '@core/util/local-date';
import { addMinutes, differenceInMinutes, format } from 'date-fns';
import { minutesInHour } from 'date-fns/constants';

/** Quick duration presets in the desktop planned-session editor. */
export const SESSION_DURATION_PRESETS = [15, 30, 45, 60, 90, 120] as const;

/** Quick duration presets in the phone planned-session sheet. */
export const PHONE_SESSION_DURATION_PRESETS = [30, 60, 90, 120] as const;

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

function buildLocalDateTime(
  dateStr: string,
  timeStr: string
): Date | undefined {
  const day = parseLocalDate(dateStr);
  const minutes = parseTimeValue(timeStr);
  if (!day || minutes === undefined) return undefined;
  return new Date(
    day.getFullYear(),
    day.getMonth(),
    day.getDate(),
    Math.floor(minutes / minutesInHour),
    minutes % minutesInHour,
    0,
    0
  );
}

/** Move a session to another local day, keeping its start clock time and length. */
export function changeSessionDay(
  start: Date,
  end: Date,
  nextDay: Date
): SessionTimeSpan {
  const minutes = sessionDurationMinutes(start, end);
  const nextStart = new Date(
    nextDay.getFullYear(),
    nextDay.getMonth(),
    nextDay.getDate(),
    start.getHours(),
    start.getMinutes(),
    0,
    0
  );
  return { start: nextStart, end: addMinutes(nextStart, minutes) };
}

/** Move a session's start time on its current day, keeping its length. */
export function changeSessionStart(
  start: Date,
  end: Date,
  nextStartTime: string
): SessionTimeSpan | undefined {
  const nextStart = buildLocalDateTime(sessionLocalDate(start), nextStartTime);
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
  const nextEnd = buildLocalDateTime(date, time);
  if (!nextEnd || nextEnd.getTime() <= start.getTime()) return undefined;
  return { start: new Date(start.getTime()), end: nextEnd };
}

/** Set a session's length in minutes from its current start time. */
export function changeSessionDuration(
  start: Date,
  minutes: number
): SessionTimeSpan | undefined {
  if (!Number.isFinite(minutes) || minutes <= 0) return undefined;
  return {
    start: new Date(start.getTime()),
    end: addMinutes(start, Math.round(minutes)),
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
