import { startOfDay } from 'date-fns';
import { localDay } from './entry-days';

/** What a planned session needs to be listed: its span and length. */
export type PlannedSpan = {
  id: string;
  startsAt: string;
  endsAt: string;
  minutes: number;
};

/** The sessions starting on one local day, earliest first, with their total. */
export type PlannedDay<T> = { day: string; minutes: number; sessions: T[] };

/**
 * Group sessions by the device's day they start on, earliest first: a plan
 * reads forward in time, where logged entries read back.
 */
export function groupPlannedByDay<T extends PlannedSpan>(
  sessions: readonly T[]
): PlannedDay<T>[] {
  const days: PlannedDay<T>[] = [];
  const earliestFirst = [...sessions].sort(
    (a, b) =>
      Date.parse(a.startsAt) - Date.parse(b.startsAt) ||
      a.id.localeCompare(b.id)
  );
  for (const session of earliestFirst) {
    const day = localDay(new Date(session.startsAt));
    const last = days.at(-1);
    if (last?.day === day) {
      last.sessions.push(session);
      last.minutes += session.minutes;
    } else {
      days.push({ day, minutes: session.minutes, sessions: [session] });
    }
  }
  return days;
}

/** The session still to come or under way that starts first. */
export function nextPlanned<T extends PlannedSpan>(
  sessions: readonly T[],
  now: Date
): T | undefined {
  let next: T | undefined;
  for (const session of sessions) {
    if (Date.parse(session.endsAt) <= now.getTime()) continue;
    if (!next || Date.parse(session.startsAt) < Date.parse(next.startsAt)) {
      next = session;
    }
  }
  return next;
}

/** Whether a session has started, the point from which it can be logged. */
export function hasStarted(session: PlannedSpan, now: Date): boolean {
  return Date.parse(session.startsAt) <= now.getTime();
}

/**
 * Where a task's plans start being listed: the start of the device's day, so
 * the list holds what is still to come and today's, which can still be
 * logged, however many older plans the task has.
 */
export function taskPlansFrom(now: Date): Date {
  return startOfDay(now);
}

/** Whether a task's list from `from` holds the session. */
export function listedFrom(session: { endsAt: string }, from: Date): boolean {
  return Date.parse(session.endsAt) > from.getTime();
}
