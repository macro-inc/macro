const CALENDAR_HISTORY_MS = 365 * 86_400_000;
/** Room for a device clock behind the server's and a request still in flight. */
const CALENDAR_HISTORY_MARGIN_MS = 15 * 60_000;
const CALENDAR_FUTURE_DAYS = 729;

interface CalendarSupportedRange {
  start: Date;
  end: Date;
}

/**
 * Returns the local days inside the backend's rolling materialized range. The
 * server serves nothing before 365 days ago by its own clock, so the first day
 * is the first local midnight after that (a daylight-saving change moves local
 * midnights an hour against it).
 */
export function getCalendarSupportedRange(
  now = new Date()
): CalendarSupportedRange {
  const earliest = new Date(
    now.getTime() - CALENDAR_HISTORY_MS + CALENDAR_HISTORY_MARGIN_MS
  );
  const start = new Date(earliest);
  start.setHours(0, 0, 0, 0);
  if (start < earliest) {
    start.setDate(start.getDate() + 1);
    // A day without a local midnight starts at 01:00; the next one has one.
    start.setHours(0, 0, 0, 0);
  }

  const end = new Date(now);
  end.setDate(end.getDate() + CALENDAR_FUTURE_DAYS);
  end.setHours(0, 0, 0, 0);

  return { start, end };
}

/** Clip a larger display window while retaining the supported dates it contains. */
export function clipCalendarDisplayRange(
  start: Date,
  end: Date,
  now = new Date()
) {
  const supported = getCalendarSupportedRange(now);
  const first = start < supported.start ? supported.start : start;
  const last = end > supported.end ? supported.end : end;
  return first < last ? { start: first, end: last } : undefined;
}

/** Returns whether the complete viewport can be served by the backend. */
export function isCalendarRangeSupported(
  range: { start: string | Date; end: string | Date },
  now = new Date()
) {
  const supportedRange = getCalendarSupportedRange(now);
  const start = new Date(range.start);
  const end = new Date(range.end);

  return (
    !Number.isNaN(start.getTime()) &&
    !Number.isNaN(end.getTime()) &&
    start >= supportedRange.start &&
    end <= supportedRange.end
  );
}
