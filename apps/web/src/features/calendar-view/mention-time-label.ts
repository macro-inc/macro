import { CLOCK_FORMAT_OPTIONS } from '@app/components/date-time-range/clock-format';
import type { CalendarTimeFormat } from '@app/features/calendar/types';
import { formatLocale, t } from '@app/lib/i18n';
import { parseLocalDate } from '@core/util/local-date';
import type { PreviewCalendarEventAccess } from '@queries/preview/types';
import { differenceInCalendarDays } from 'date-fns';

type MentionEventTime = PreviewCalendarEventAccess['event']['time'];

// A weekday alone names a day only while that weekday hasn't come round
// again: seven days ahead is today's weekday.
const LAST_DAY_NAMED_BY_WEEKDAY = 6;

/** A time on the person's calendar clock, in the interface language. */
export function mentionClockTime(
  date: Date,
  timeFormat: CalendarTimeFormat
): string {
  return date.toLocaleTimeString(
    formatLocale(),
    CLOCK_FORMAT_OPTIONS[timeFormat]
  );
}

function mentionDay(date: Date, daysAhead: number, today: Date): string {
  const locale = formatLocale();
  if (daysAhead >= 1 && daysAhead <= LAST_DAY_NAMED_BY_WEEKDAY) {
    return date.toLocaleDateString(locale, { weekday: 'long' });
  }
  return date.toLocaleDateString(locale, {
    month: 'short',
    day: 'numeric',
    ...(date.getFullYear() === today.getFullYear() ? {} : { year: 'numeric' }),
  });
}

/**
 * When a mentioned event starts, as its chip says it, in the interface
 * language: the time for an event today, its weekday within the coming week,
 * and its date otherwise, so a day a week or more away, or one already past,
 * never reads as a day of this week.
 * @param today - Any moment of the local day the chip is read on
 */
export function calendarMentionTimeLabel(
  time: MentionEventTime,
  timeFormat: CalendarTimeFormat,
  today: Date
): string | undefined {
  if (time.kind === 'allDay') {
    const start = parseLocalDate(time.startDate);
    if (!start) return undefined;
    const daysAhead = differenceInCalendarDays(start, today);
    return daysAhead === 0
      ? t('calendar.today')
      : mentionDay(start, daysAhead, today);
  }
  const start = new Date(time.startsAt);
  if (!Number.isFinite(start.getTime())) return undefined;
  const clock = mentionClockTime(start, timeFormat);
  const daysAhead = differenceInCalendarDays(start, today);
  if (daysAhead === 0) return clock;
  return t('calendar.previewDayTime', {
    date: mentionDay(start, daysAhead, today),
    time: clock,
  });
}
