import { addDays, differenceInCalendarDays, startOfDay } from 'date-fns';
import { localDay } from './entry-days';

/** A run of whole days on this device, `[start, end)`. */
export type SessionWindow = { start: Date; end: Date };

/**
 * Days in one shared read of planned sessions or logged time. Under the
 * server's 62-day cap with a daylight-saving hour to spare, and as long as a
 * month page, so any calendar page needs at most two windows.
 */
export const SESSION_WINDOW_DAYS = 56;
/** A fixed local Monday, so every page derives the same windows. */
const SESSION_WINDOW_EPOCH = new Date(2024, 0, 1);

const windowIndex = (moment: Date) =>
  Math.floor(
    differenceInCalendarDays(moment, SESSION_WINDOW_EPOCH) / SESSION_WINDOW_DAYS
  );

function windowAt(index: number): SessionWindow {
  return {
    start: addDays(SESSION_WINDOW_EPOCH, index * SESSION_WINDOW_DAYS),
    end: addDays(SESSION_WINDOW_EPOCH, (index + 1) * SESSION_WINDOW_DAYS),
  };
}

function windowsBetween(first: Date, last: Date): SessionWindow[] {
  const windows: SessionWindow[] = [];
  for (let index = windowIndex(first); index <= windowIndex(last); index += 1) {
    windows.push(windowAt(index));
  }
  return windows;
}

/**
 * The fixed windows covering a range of days. Pages read whole windows, so
 * neighbouring weeks share one read, and a write knows which cached reads it
 * changes.
 */
export function sessionWindows(range: SessionWindow): SessionWindow[] {
  const last = new Date(range.end.getTime() - 1);
  if (last < startOfDay(range.start)) return [];
  return windowsBetween(range.start, last);
}

/** The windows whose planned-session read lists a span: those it overlaps. */
export function windowsOfSpan(span: {
  startsAt: string;
  endsAt: string;
}): SessionWindow[] {
  const start = new Date(span.startsAt);
  const end = new Date(span.endsAt);
  if (!(end > start)) return [];
  return windowsBetween(start, new Date(end.getTime() - 1));
}

/** The window whose logged-time read lists an entry of `day`, `YYYY-MM-DD`. */
export function windowOfDay(day: string): SessionWindow {
  const [year, month, date] = day.split('-').map(Number);
  return windowAt(windowIndex(new Date(year, month - 1, date)));
}

export function sameWindow(
  left: SessionWindow | undefined,
  right: SessionWindow | undefined
): boolean {
  return (
    left?.start.getTime() === right?.start.getTime() &&
    left?.end.getTime() === right?.end.getTime()
  );
}

/** A window as the planned-session read asks for it: instants, end excluded. */
export function plannedSessionsInput(window: SessionWindow) {
  return { from: window.start.toISOString(), to: window.end.toISOString() };
}

/** A window as the logged-time read asks for it: days, both included. */
export function loggedTimeInput(window: SessionWindow) {
  return {
    from: localDay(window.start),
    to: localDay(addDays(window.end, -1)),
  };
}

/** Whether a span overlaps a range, `[start, end)` against `[start, end)`. */
export function spanOverlaps(
  span: { start: Date; end: Date },
  range: SessionWindow
): boolean {
  return span.start < range.end && span.end > range.start;
}
