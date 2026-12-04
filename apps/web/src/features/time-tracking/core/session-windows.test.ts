import { differenceInCalendarDays } from 'date-fns';
import { describe, expect, it } from 'vitest';
import {
  loggedTimeInput,
  SESSION_WINDOW_DAYS,
  sessionWindows,
  windowOfDay,
  windowsOfSpan,
} from './session-windows';

const day = (year: number, month: number, date: number, hour = 0) =>
  new Date(year, month - 1, date, hour);

describe('sessionWindows', () => {
  it('reads a week inside one window once', () => {
    const windows = sessionWindows({
      start: day(2026, 12, 6),
      end: day(2026, 12, 13),
    });
    expect(windows).toEqual([
      { start: day(2026, 11, 30), end: day(2027, 1, 25) },
    ]);
  });

  it('reads a week across a window edge from both, and neighbouring weeks share them', () => {
    const across = sessionWindows({
      start: day(2026, 11, 29),
      end: day(2026, 12, 6),
    });
    expect(across.map((window) => window.start)).toEqual([
      day(2026, 10, 5),
      day(2026, 11, 30),
    ]);
    const next = sessionWindows({
      start: day(2026, 12, 6),
      end: day(2026, 12, 13),
    });
    expect(next[0]).toEqual(across[1]);
  });

  it('needs at most two windows for a six-week month page', () => {
    for (let offset = 0; offset < SESSION_WINDOW_DAYS; offset += 1) {
      const start = day(2026, 1, 1 + offset);
      const end = day(2026, 1, 43 + offset);
      expect(sessionWindows({ start, end }).length).toBeLessThanOrEqual(2);
    }
  });

  it('keeps every window under the server limit of 62 days', () => {
    for (const window of sessionWindows({
      start: day(2026, 1, 1),
      end: day(2027, 1, 1),
    })) {
      expect(
        (window.end.getTime() - window.start.getTime()) / 86_400_000
      ).toBeLessThan(62);
    }
  });

  it('reads nothing for an empty range', () => {
    expect(
      sessionWindows({ start: day(2026, 12, 6), end: day(2026, 12, 6) })
    ).toEqual([]);
  });
});

describe('windowsOfSpan', () => {
  it('lists a session in each window it overlaps', () => {
    expect(
      windowsOfSpan({
        startsAt: day(2026, 11, 29, 23).toISOString(),
        endsAt: day(2026, 11, 30, 1).toISOString(),
      }).map((window) => window.start)
    ).toEqual([day(2026, 10, 5), day(2026, 11, 30)]);
  });

  it('keeps a session ending at a window edge out of the next window', () => {
    expect(
      windowsOfSpan({
        startsAt: day(2026, 11, 29, 23).toISOString(),
        endsAt: day(2026, 11, 30).toISOString(),
      }).map((window) => window.start)
    ).toEqual([day(2026, 10, 5)]);
  });
});

describe('loggedTimeInput', () => {
  it('asks for the window by days, the last one included', () => {
    const window = windowOfDay('2026-12-08');
    expect(loggedTimeInput(window)).toEqual({
      from: '2026-11-30',
      to: '2027-01-24',
    });
    expect(differenceInCalendarDays(window.end, window.start)).toBe(
      SESSION_WINDOW_DAYS
    );
  });
});
