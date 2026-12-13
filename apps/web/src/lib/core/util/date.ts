import { tz } from '@date-fns/tz';
import {
  compareAsc,
  compareDesc,
  differenceInCalendarDays,
  isToday,
  isYesterday,
  toDate,
} from 'date-fns';

/** Represents a Date or an Api RFC3339 string response that can be parsed into a Date object. */
export type DateValue = Date | string;

const EPOCH_ZERO = new Date(0);

interface FormatDateOptions {
  /** IANA timezone string (e.g., 'America/New_York', 'UTC'). Defaults to system timezone. */
  timeZone?: string;
  /** If true, always include time in the output (e.g., 'Thursday at 4:53 PM' instead of 'Thursday'). */
  showTime?: boolean;
  /** If true, use short weekday names (e.g., 'Wed' instead of 'Wednesday'). */
  shortWeekday?: boolean;
}

/**
 * Formats a date to just the time, e.g. '4:53 PM'.
 * @param date - Date object or RFC3339 string
 * @param timeZone - IANA timezone string. Defaults to system timezone.
 */
export const formatTime = (
  date: DateValue | null | undefined,
  timeZone?: string
): string => {
  if (!date) return '';
  const d = date instanceof Date ? date : toDate(date);
  return d.toLocaleTimeString('en-US', {
    hour: 'numeric',
    minute: '2-digit',
    hour12: true,
    timeZone,
  });
};

/**
 * The short timezone name in effect at `date`, e.g. 'EDT' in summer and 'EST'
 * in winter for New York. Zones without an English abbreviation get an
 * offset such as 'GMT+1'.
 * @param timeZone - IANA timezone string. Defaults to system timezone.
 */
export const formatTimeZoneAbbreviation = (
  date: Date,
  timeZone?: string
): string | undefined =>
  new Intl.DateTimeFormat('en-US', { timeZoneName: 'short', timeZone })
    .formatToParts(date)
    .find((part) => part.type === 'timeZoneName')?.value;

/**
 * Formats a date to a human readable string.
 * @param date - Date object or Unix timestamp in seconds
 * @param options - Optional formatting options.
 * @returns Formatted date string. Like '4:53 PM' for same local day or, 'Yesterday at 8:10 AM' for
 *     single day offsets, 'Thursday' for a day within the week and '01/23/2025' for dates outside the week.
 */
export const formatDate = (
  date: DateValue | null | undefined,
  options?: FormatDateOptions
) => {
  if (!date) return '';
  const d = date instanceof Date ? date : toDate(date);
  const { timeZone, showTime, shortWeekday } = options ?? {};
  const timeZoneOpts = timeZone ? { in: tz(timeZone) } : {};
  const now = new Date();

  const time = formatTime(date, timeZone);

  if (isToday(date, timeZoneOpts)) {
    return time;
  }

  if (isYesterday(date, timeZoneOpts)) {
    return `${shortWeekday ? 'Yest' : 'Yesterday'} at ${time}`;
  }

  if (differenceInCalendarDays(now, d, timeZoneOpts) < 7) {
    const weekday = d.toLocaleDateString(undefined, {
      weekday: shortWeekday ? 'short' : 'long',
      timeZone,
    });
    return showTime ? `${weekday} at ${time}` : weekday;
  }

  const displayDate = d.toLocaleDateString(undefined, {
    month: '2-digit',
    day: '2-digit',
    year: '2-digit',
    timeZone,
  });
  return showTime ? `${displayDate} at ${time}` : displayDate;
};

/**
 * When a message was sent: '2:33 PM' today, 'Yesterday at 11:47 PM' the day
 * before and '11/6/26, 2:33 PM' earlier, so a time alone always means today.
 * The date order and the 12- or 24-hour clock follow the browser's locale.
 * @param date - Date object or RFC3339 string
 * @param today - Any moment of the local day the message is read on
 */
export const formatMessageTime = (
  date: DateValue,
  today: Date = new Date()
): string => {
  const d = toDate(date);
  const daysAgo = differenceInCalendarDays(today, d);
  const time = d.toLocaleTimeString(undefined, { timeStyle: 'short' });

  // A message from just after midnight can arrive before our clock gets there.
  if (daysAgo <= 0) return time;
  if (daysAgo === 1) return `Yesterday at ${time}`;

  return d.toLocaleString(undefined, {
    dateStyle: 'short',
    timeStyle: 'short',
  });
};

/**
 * A message time for a narrow card: '2:33 PM' today, 'Nov 6' earlier this year
 * and 'Nov 6, 2025' before that. Pair it with `formatFullDateTime` on hover.
 * @param date - Date object or RFC3339 string
 * @param today - Any moment of the local day the message is read on
 */
export const formatCompactMessageTime = (
  date: DateValue,
  today: Date = new Date()
): string => {
  const d = toDate(date);
  // A message from just after midnight can arrive before our clock gets there.
  if (differenceInCalendarDays(today, d) <= 0)
    return d.toLocaleTimeString(undefined, { timeStyle: 'short' });
  return d.toLocaleDateString(undefined, {
    month: 'short',
    day: 'numeric',
    year: localYear(d) === localYear(today) ? undefined : 'numeric',
  });
};

/** The year in the reader's own calendar, which may not be Gregorian. */
const localYear = (date: Date): string =>
  date.toLocaleDateString(undefined, { year: 'numeric' });

/** The whole date, e.g. 'Friday, November 6, 2026 at 2:33 PM'. */
export const formatFullDateTime = (date: DateValue): string =>
  toDate(date).toLocaleString(undefined, {
    dateStyle: 'full',
    timeStyle: 'short',
  });

/**
 * Formats a date in the format "Fri, Jul 4, 2025 at 12:20 AM"
 * @param date - Date object or Unix timestamp in seconds
 * @returns Formatted date string
 */
export const formatEmailDate = (date: DateValue) => {
  const d = toDate(date);
  const weekday = d.toLocaleDateString('en-US', { weekday: 'short' });
  const month = d.toLocaleDateString('en-US', { month: 'short' });
  const day = d.getDate();
  const year = d.getFullYear();
  const time = d.toLocaleTimeString('en-US', {
    hour: 'numeric',
    minute: '2-digit',
    hour12: true,
  });

  return `${weekday}, ${month} ${day}, ${year} at ${time}`;
};

/**
 * Compares two dates in descending order (most recent first).
 * Handles undefined/null dates by treating them as epoch zero.
 * @returns Positive if a > b, negative if a < b, zero if equal
 */
export const compareDateDesc = (
  a: DateValue | null | undefined,
  b: DateValue | null | undefined
): number => {
  const dateA = a ?? EPOCH_ZERO;
  const dateB = b ?? EPOCH_ZERO;
  return compareDesc(dateA, dateB);
};

/**
 * Compares two dates in ascending order (oldest first).
 * Handles undefined/null dates by treating them as epoch zero.
 * @returns Positive if a > b, negative if a < b, zero if equal
 */
export const compareDateAsc = (
  a: DateValue | null | undefined,
  b: DateValue | null | undefined
): number => {
  const dateA = a ?? EPOCH_ZERO;
  const dateB = b ?? EPOCH_ZERO;
  return compareAsc(dateA, dateB);
};

const ISO_DATE_REGEX = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d+)?Z?$/;

export const convertIsoString = (isoString: string): Date | undefined => {
  if (ISO_DATE_REGEX.test(isoString)) {
    return new Date(isoString);
  }
  return undefined;
};
