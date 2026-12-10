import { formatLocalDate } from '@core/util/local-date';

/** The exclusive local-date range used to render a multi-day timed span. */
export interface MultiDayDisplayRange {
  start: string;
  end: string;
}

export interface ZonedDateTimeParts {
  year: number;
  month: number;
  day: number;
  hour: number;
  minute: number;
  second: number;
}

const ZONE_FORMATTERS = new Map<string, Intl.DateTimeFormat>();
const THREE_HOURS_MS = 3 * 60 * 60 * 1000;

function zoneFormatter(timeZone: string): Intl.DateTimeFormat {
  let formatter = ZONE_FORMATTERS.get(timeZone);
  if (!formatter) {
    try {
      formatter = new Intl.DateTimeFormat('en-US-u-ca-gregory-nu-latn', {
        timeZone,
        year: 'numeric',
        month: '2-digit',
        day: '2-digit',
        hour: '2-digit',
        minute: '2-digit',
        second: '2-digit',
        hourCycle: 'h23',
      });
    } catch {
      formatter = new Intl.DateTimeFormat('en-US-u-ca-gregory-nu-latn', {
        timeZone: 'UTC',
        year: 'numeric',
        month: '2-digit',
        day: '2-digit',
        hour: '2-digit',
        minute: '2-digit',
        second: '2-digit',
        hourCycle: 'h23',
      });
    }
    ZONE_FORMATTERS.set(timeZone, formatter);
  }
  return formatter;
}

/** Wall-clock Gregorian date and time fields for an epoch timestamp in `timeZone`. */
export function zonedDateTimeParts(
  instantMs: number,
  timeZone: string
): ZonedDateTimeParts {
  const subMs = ((instantMs % 1000) + 1000) % 1000;
  const parts = zoneFormatter(timeZone).formatToParts(
    new Date(instantMs - subMs)
  );
  let year = 1970;
  let month = 0;
  let day = 1;
  let hour = 0;
  let minute = 0;
  let second = 0;
  for (const part of parts) {
    if (part.type === 'year') year = Number(part.value);
    else if (part.type === 'month') month = Number(part.value) - 1;
    else if (part.type === 'day') day = Number(part.value);
    else if (part.type === 'hour') hour = Number(part.value) % 24;
    else if (part.type === 'minute') minute = Number(part.value);
    else if (part.type === 'second') second = Number(part.value);
  }
  return { year, month, day, hour, minute, second };
}

/** Converts an epoch millisecond timestamp to FullCalendar's `[y, m, d, h, min, s, ms]` tuple. */
export function zonedTimestampToArray(ms: number, timeZone: string): number[] {
  const subMs = ((ms % 1000) + 1000) % 1000;
  const parts = zonedDateTimeParts(ms, timeZone);
  return [
    parts.year,
    parts.month,
    parts.day,
    parts.hour,
    parts.minute,
    parts.second,
    subMs,
  ];
}

function offsetMinutesAtInstant(timeZone: string, instantMs: number): number {
  const subMs = ((instantMs % 1000) + 1000) % 1000;
  const parts = zonedDateTimeParts(instantMs, timeZone);
  const wallAsUtc = Date.UTC(
    parts.year,
    parts.month,
    parts.day,
    parts.hour,
    parts.minute,
    parts.second,
    subMs
  );
  return (wallAsUtc - instantMs) / 60_000;
}

/** UTC offset in minutes for a wall-clock `[y, m, d, h, min, s, ms]` tuple in `timeZone`. */
export function zonedOffsetMinutesForArray(
  a: number[],
  timeZone: string
): number {
  const wallUtcMs = Date.UTC(
    a[0] ?? 1970,
    a[1] ?? 0,
    a[2] ?? 1,
    a[3] ?? 0,
    a[4] ?? 0,
    a[5] ?? 0,
    a[6] ?? 0
  );
  const firstGuess = offsetMinutesAtInstant(timeZone, wallUtcMs);
  const firstInstant = wallUtcMs - firstGuess * 60_000;
  const secondGuess = offsetMinutesAtInstant(timeZone, firstInstant);
  if (firstGuess === secondGuess) return firstGuess;

  const before = offsetMinutesAtInstant(
    timeZone,
    firstInstant - THREE_HOURS_MS
  );
  if (
    offsetMinutesAtInstant(timeZone, wallUtcMs - before * 60_000) === before
  ) {
    return before;
  }

  const after = offsetMinutesAtInstant(timeZone, firstInstant + THREE_HOURS_MS);
  if (offsetMinutesAtInstant(timeZone, wallUtcMs - after * 60_000) === after) {
    return after;
  }

  return before;
}

function formatDateParts(year: number, month: number, day: number): string {
  return `${String(year).padStart(4, '0')}-${String(month + 1).padStart(2, '0')}-${String(day).padStart(2, '0')}`;
}

/** Whether two dates fall on the same local calendar day. */
export function isSameLocalDate(
  first: Date,
  second: Date,
  timeZone?: string
): boolean {
  if (timeZone !== undefined) {
    const firstParts = zonedDateTimeParts(first.getTime(), timeZone);
    const secondParts = zonedDateTimeParts(second.getTime(), timeZone);
    return (
      firstParts.year === secondParts.year &&
      firstParts.month === secondParts.month &&
      firstParts.day === secondParts.day
    );
  }
  return (
    first.getFullYear() === second.getFullYear() &&
    first.getMonth() === second.getMonth() &&
    first.getDate() === second.getDate()
  );
}

/** An imported timed instant has no duration; all-day dates remain intervals. */
export function isTimedPointEvent(event: {
  allDay: boolean;
  start: string;
  end: string;
}): boolean {
  if (event.allDay) return false;
  const start = Date.parse(event.start);
  return Number.isFinite(start) && start === Date.parse(event.end);
}

/**
 * Projects a timed span that occupies multiple local dates into date-only
 * bounds suitable for FullCalendar's all-day row.
 */
export function multiDayTimedDisplayRange(
  start: Date,
  end: Date,
  timeZone?: string
): MultiDayDisplayRange | undefined {
  if (
    Number.isNaN(start.getTime()) ||
    Number.isNaN(end.getTime()) ||
    end <= start
  ) {
    return undefined;
  }

  // Event ends are exclusive. Looking at the final occupied instant avoids
  // adding an extra day when a span ends exactly at local midnight.
  const finalOccupiedInstant = new Date(end.getTime() - 1);
  if (isSameLocalDate(start, finalOccupiedInstant, timeZone)) return undefined;

  if (timeZone !== undefined) {
    const startParts = zonedDateTimeParts(start.getTime(), timeZone);
    const endParts = zonedDateTimeParts(
      finalOccupiedInstant.getTime(),
      timeZone
    );
    const exclusiveEndUtc = new Date(
      Date.UTC(endParts.year, endParts.month, endParts.day + 1)
    );
    return {
      start: formatDateParts(startParts.year, startParts.month, startParts.day),
      end: formatDateParts(
        exclusiveEndUtc.getUTCFullYear(),
        exclusiveEndUtc.getUTCMonth(),
        exclusiveEndUtc.getUTCDate()
      ),
    };
  }

  const exclusiveEnd = new Date(
    finalOccupiedInstant.getFullYear(),
    finalOccupiedInstant.getMonth(),
    finalOccupiedInstant.getDate() + 1
  );

  return {
    start: formatLocalDate(start),
    end: formatLocalDate(exclusiveEnd),
  };
}
