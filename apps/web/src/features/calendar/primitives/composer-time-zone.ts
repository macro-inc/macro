import type { DateTimeRangeValue } from '@app/components/date-time-range/time-range';
import { shortTimeZoneLabel } from '@app/components/timezone-select/timezone-options';
import {
  isAwayFromDevice,
  timeZonePlace,
} from '@app/features/calendar-time-zone/core/time-zone';
import { formatLocale, t } from '@app/lib/i18n';
import { parseLocalDate } from '@core/util/local-date';
import { TZDateMini } from '@date-fns/tz';
import type { EventTime } from '@service-calendar/generated/schemas/eventTime';
import { format } from 'date-fns';

export function isValidComposerTimeZone(timeZone: string): boolean {
  try {
    new Intl.DateTimeFormat(undefined, { timeZone });
    return true;
  } catch {
    return false;
  }
}

function zonedInstant(
  value: string,
  timeZone: string,
  nextDay: boolean
): string | undefined {
  const parts = /^(\d{4})-(\d{2})-(\d{2})(?:T(\d{2}):(\d{2}))?$/.exec(value);
  const localDate = parseLocalDate(value.slice(0, 10));
  if (!parts || !localDate) return undefined;
  if (nextDay) localDate.setDate(localDate.getDate() + 1);
  const hours = Number(parts[4] ?? 0);
  const minutes = Number(parts[5] ?? 0);
  const date = new TZDateMini(
    localDate.getFullYear(),
    localDate.getMonth(),
    localDate.getDate(),
    hours,
    minutes,
    0,
    0,
    timeZone
  );
  if (!Number.isFinite(date.getTime())) return undefined;

  // Reject nonexistent local dates and DST-gap times instead of silently moving the event.
  const sameDate =
    date.getFullYear() === localDate.getFullYear() &&
    date.getMonth() === localDate.getMonth() &&
    date.getDate() === localDate.getDate();
  const sameTime = date.getHours() === hours && date.getMinutes() === minutes;
  if (!sameDate || !sameTime) return undefined;
  return date.toISOString();
}

/** A clock time (`yyyy-MM-ddTHH:mm`) as the moment it names in `timeZone`, or `undefined` when it names none there. */
export function clockInstantIn(
  value: string,
  timeZone: string
): Date | undefined {
  const instant = zonedInstant(value, timeZone, false);
  return instant ? new Date(instant) : undefined;
}

/** Project the editor's wall-clock range into grid instants in its chosen zone. */
export function composerRangeInstants(
  range: DateTimeRangeValue,
  timeZone: string
): { start: Date; end: Date } | undefined {
  if (range.allDay || !isValidComposerTimeZone(timeZone)) return undefined;
  const start = zonedInstant(range.start, timeZone, false);
  const end = zonedInstant(range.end, timeZone, false);
  if (!start || !end || Date.parse(end) <= Date.parse(start)) return undefined;
  return { start: new Date(start), end: new Date(end) };
}

/** An explicit zone choice keeps the shown wall-clock fields and changes their instants. */
export function withComposerTimeZone(
  time: EventTime,
  range: DateTimeRangeValue,
  timeZone: string
): EventTime | undefined {
  if (time.kind === 'allDay') return time;
  if (!isValidComposerTimeZone(timeZone)) return undefined;
  const startsAt = zonedInstant(range.start, timeZone, false);
  const endsAt = zonedInstant(range.end, timeZone, range.allDay);
  if (!startsAt || !endsAt) return undefined;
  const duration = Date.parse(endsAt) - Date.parse(startsAt);
  const isImportedPoint = Date.parse(time.startsAt) === Date.parse(time.endsAt);
  if (duration < 0 || (duration === 0 && !isImportedPoint)) return undefined;
  return { ...time, startsAt, endsAt, timeZone };
}

/** An instant's clock time (`yyyy-MM-ddTHH:mm`) in `timeZone`. */
function clockIn(instant: Date, timeZone: string): string {
  return format(TZDateMini.tz(timeZone, instant), "yyyy-MM-dd'T'HH:mm");
}

/** A device-zone clock time (`yyyy-MM-ddTHH:mm`) as the same instant's clock in `timeZone`. */
function wallClockIn(value: string, timeZone: string): string {
  if (!value.includes('T')) return value;
  const instant = new Date(value);
  if (Number.isNaN(instant.getTime())) return value;
  return clockIn(instant, timeZone);
}

/**
 * Write a draft's clock times, which read in the device's zone, as the same
 * instants in `timeZone`: a slot picked on the grid (always the device's zone)
 * keeps its moment when the event's zone is another. All-day drafts have no
 * instants and stay as they are.
 */
export function withWallClockIn<
  T extends { allDay?: boolean; start?: string; end?: string },
>(values: T, timeZone: string): T {
  if (values.allDay || !isValidComposerTimeZone(timeZone)) return values;
  return {
    ...values,
    ...(values.start ? { start: wallClockIn(values.start, timeZone) } : {}),
    ...(values.end ? { end: wallClockIn(values.end, timeZone) } : {}),
  };
}

/**
 * `values` written in `timeZone` when that keeps both picked moments, else
 * `undefined`: in a repeated daylight-saving hour two moments share one clock
 * time there, and the draft then stays in the device's zone. A caller holding
 * the moments themselves passes them as `moments`, since a device clock time
 * in the device's own repeated hour reads as the earlier of its two.
 */
export function inTimeZoneKeepingMoments<
  T extends { allDay?: boolean; start?: string; end?: string },
>(
  values: T,
  timeZone: string,
  moments?: { start: Date; end: Date }
): T | undefined {
  if (values.allDay || !values.start?.includes('T') || !values.end) {
    return withWallClockIn(values, timeZone);
  }
  const start = moments?.start ?? new Date(values.start);
  const end = moments?.end ?? new Date(values.end);
  if (
    !isValidComposerTimeZone(timeZone) ||
    Number.isNaN(start.getTime()) ||
    Number.isNaN(end.getTime())
  )
    return undefined;
  const converted = {
    ...values,
    start: clockIn(start, timeZone),
    end: clockIn(end, timeZone),
  };
  const kept = composerRangeInstants(
    { allDay: false, start: converted.start, end: converted.end },
    timeZone
  );
  const sameStart = kept?.start.getTime() === start.getTime();
  const sameEnd = kept?.end.getTime() === end.getTime();
  return sameStart && sameEnd ? converted : undefined;
}

/**
 * A draft written in `from` as the same moments in `to`, or `undefined` when
 * `to` cannot hold both (a repeated daylight-saving hour). The moments are
 * read in `from`, never the device's zone, which may already be `to`.
 */
export function rezonedComposerDraft<
  T extends { allDay: boolean; start: string; end: string },
>(values: T, from: string, to: string): T | undefined {
  if (values.allDay) return values;
  const moments = composerRangeInstants(values, from);
  return moments ? inTimeZoneKeepingMoments(values, to, moments) : undefined;
}

/**
 * A zone's abbreviation (`short`, such as EST) with its place named beside it
 * once the zone is not the device's (`deviceZone`) and `namesPlace` is on:
 * away from the device's zone, times no longer match the grid. An
 * abbreviation that is the place already (UTC) stands alone.
 */
export function namedTimeZoneLabel(
  short: string,
  timeZone: string,
  deviceZone: string | undefined,
  namesPlace: boolean
): string {
  if (!namesPlace || !isAwayFromDevice(timeZone, deviceZone)) return short;
  const place = timeZonePlace(timeZone);
  if (place === short) return short;
  return t('calendar.timeZoneAway', { place, zone: short });
}

/** The composer's zone as its control shows it. */
export function composerTimeZoneLabel(
  timeZone: string,
  deviceZone: string | undefined,
  namesPlace: boolean,
  start?: string
): string {
  const instant = start ? clockInstantIn(start, timeZone) : undefined;
  const short = instant
    ? new Intl.DateTimeFormat(formatLocale(), {
        timeZone,
        timeZoneName: 'short',
      })
        .formatToParts(instant)
        .find((part) => part.type === 'timeZoneName')?.value
    : undefined;
  return namedTimeZoneLabel(
    short ?? shortTimeZoneLabel(timeZone, formatLocale()),
    timeZone,
    deviceZone,
    namesPlace
  );
}
