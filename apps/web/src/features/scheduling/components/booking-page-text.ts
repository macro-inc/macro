import { formatLocale, t } from '@app/lib/i18n';
import { match } from 'ts-pattern';
import { meetingPlace } from '../core/types';

/** Where the meeting happens, as a guest reads it. */
export function guestMeetingPlace(
  event: Parameters<typeof meetingPlace>[0]
): string {
  return match(meetingPlace(event))
    .with({ kind: 'macro-call' }, () => t('bookingPage.macroCall'))
    .with({ kind: 'video' }, () => t('bookingPage.videoMeeting'))
    .with({ kind: 'location' }, (place) => place.location)
    .with({ kind: 'unnamed' }, () => t('bookingPage.meeting'))
    .exhaustive();
}

/** A meeting's start, e.g. "Tuesday, October 20, 2026 at 9:00 AM". */
export function formatGuestDateTime(iso: string, timeZone: string): string {
  return new Date(iso).toLocaleString(formatLocale(), {
    timeZone,
    dateStyle: 'full',
    timeStyle: 'short',
  });
}

/** A bookable time on its day, e.g. "9:00 AM". */
export function formatGuestTime(iso: string, timeZone: string): string {
  return new Date(iso).toLocaleTimeString(formatLocale(), {
    timeZone,
    hour: 'numeric',
    minute: '2-digit',
  });
}

/** A UTC midnight date, written whole: "Tuesday, October 20, 2026". */
export function formatGuestDay(day: Date): string {
  return day.toLocaleDateString(formatLocale(), {
    timeZone: 'UTC',
    dateStyle: 'full',
  });
}

/** A UTC month, e.g. "October 2026". */
export function formatGuestMonth(month: Date): string {
  return month.toLocaleDateString(formatLocale(), {
    timeZone: 'UTC',
    month: 'long',
    year: 'numeric',
  });
}

/** Sunday-first weekdays for a month grid's heading row: one letter, and the full name. */
export function guestWeekdays(): { initial: string; name: string }[] {
  const initial = new Intl.DateTimeFormat(formatLocale(), {
    timeZone: 'UTC',
    weekday: 'narrow',
  });
  const name = new Intl.DateTimeFormat(formatLocale(), {
    timeZone: 'UTC',
    weekday: 'long',
  });
  // 2023-01-01 was a Sunday.
  return Array.from({ length: 7 }, (_, day) => {
    const date = new Date(Date.UTC(2023, 0, 1 + day));
    return { initial: initial.format(date), name: name.format(date) };
  });
}
