import {
  CLOCK_FORMAT_OPTIONS,
  formatClockRange,
  formatClockTime,
} from '@app/components/date-time-range/clock-format';
import { formatLocale } from '@app/lib/i18n';
import type { CalendarTimeFormat } from '../types';

/** FullCalendar and Intl options for the supported calendar time formats. */
export const CALENDAR_TIME_FORMAT_OPTIONS = CLOCK_FORMAT_OPTIONS;

/** Returns the time format that matches the user's current locale. */
export function getDefaultCalendarTimeFormat(): CalendarTimeFormat {
  return new Intl.DateTimeFormat(undefined, {
    hour: 'numeric',
  }).resolvedOptions().hour12 === false
    ? '24-hour'
    : '12-hour';
}

/**
 * Formats a time using the calendar's selected 12/24-hour preference, in the
 * interface language. Text sent elsewhere (copied availability) and surfaces
 * not translated yet use `formatClockTime` and keep the browser's.
 */
export function formatCalendarTime(
  date: Date,
  timeFormat: CalendarTimeFormat,
  timeZone?: string
) {
  return formatClockTime(date, timeFormat, {
    locale: formatLocale(),
    timeZone,
  });
}

/** Formats event-card times compactly while preserving the selected clock. */
export function formatCompactCalendarTime(
  date: Date,
  timeFormat: CalendarTimeFormat,
  showDayPeriod = true,
  timeZone?: string
) {
  return formatClockTime(date, timeFormat, {
    compact: true,
    showDayPeriod,
    locale: formatLocale(),
    timeZone,
  });
}

/** Formats an event-card range without repeating a shared AM/PM marker. */
export function formatCompactCalendarTimeRange(
  start: Date,
  end: Date,
  timeFormat: CalendarTimeFormat,
  separator = ' – ',
  timeZone?: string
) {
  return formatClockRange(start, end, timeFormat, {
    separator,
    locale: formatLocale(),
    timeZone,
  });
}
