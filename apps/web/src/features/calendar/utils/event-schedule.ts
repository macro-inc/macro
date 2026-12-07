import {
  formatClockRange,
  formatClockTime,
} from '@app/components/date-time-range/clock-format';
import { formatLocale, inEnglish, t } from '@app/lib/i18n';
import { parseLocalDate } from '@core/util/local-date';
import type { CalendarEvent, CalendarTimeFormat } from '../types';
import { isSameLocalDate, isTimedPointEvent } from './calendar-date';

const DATE_OPTIONS: Intl.DateTimeFormatOptions = {
  weekday: 'short',
  month: 'short',
  day: 'numeric',
};
const SHORT_DATE_OPTIONS: Intl.DateTimeFormatOptions = {
  month: 'short',
  day: 'numeric',
};

export function parseCalendarDate(value: string) {
  return parseLocalDate(value) ?? new Date(value);
}

type ScheduleEvent = Pick<CalendarEvent, 'start' | 'end' | 'allDay'>;

function scheduleLine(
  event: ScheduleEvent,
  timeFormat: CalendarTimeFormat,
  locale: string | undefined
) {
  const start = parseCalendarDate(event.start);
  const end = parseCalendarDate(event.end);
  const date = (value: Date) => value.toLocaleDateString(locale, DATE_OPTIONS);
  const shortDate = (value: Date) =>
    value.toLocaleDateString(locale, SHORT_DATE_OPTIONS);
  const clock = (value: Date) =>
    formatClockTime(value, timeFormat, { compact: true, locale });
  const at = (value: Date, time: string) =>
    t('calendar.scheduleAt', { date: date(value), time });

  if (event.allDay) {
    const inclusiveEnd = new Date(end);
    inclusiveEnd.setDate(inclusiveEnd.getDate() - 1);
    return t('calendar.scheduleAllDay', {
      date: isSameLocalDate(start, inclusiveEnd)
        ? date(start)
        : t('calendar.scheduleRange', {
            start: shortDate(start),
            end: shortDate(inclusiveEnd),
          }),
    });
  }

  if (isTimedPointEvent(event)) {
    return t('calendar.scheduleNoDuration', {
      date: date(start),
      time: clock(start),
    });
  }

  return isSameLocalDate(start, end)
    ? at(start, formatClockRange(start, end, timeFormat, { locale }))
    : t('calendar.scheduleRange', {
        start: at(start, clock(start)),
        end: at(end, clock(end)),
      });
}

/**
 * When an event happens, in one line, in the interface language. Its clock
 * times keep the calendar's clock format, like the grid's.
 */
export function formatEventSchedule(
  event: ScheduleEvent,
  timeFormat: CalendarTimeFormat
) {
  return scheduleLine(event, timeFormat, formatLocale());
}

/**
 * The same line in English, with the browser's date format: for surfaces not
 * translated yet, which must not mix languages, and for emails sent to other
 * people, which are written in English.
 */
export function formatEventScheduleInEnglish(
  event: ScheduleEvent,
  timeFormat: CalendarTimeFormat
) {
  return inEnglish(() => scheduleLine(event, timeFormat, undefined));
}
