import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { getCalendarSupportedRange } from './calendar-supported-range';

const systemTimeZone = process.env.TZ;
beforeAll(() => {
  process.env.TZ = 'America/New_York';
});
afterAll(() => {
  if (systemTimeZone === undefined) delete process.env.TZ;
  else process.env.TZ = systemTimeZone;
});

const YEAR_MS = 365 * 86_400_000;

const localDate = (date: Date) =>
  `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}`;

describe('getCalendarSupportedRange', () => {
  it('starts after the server’s first served instant across a daylight-saving change', () => {
    // An hour before midnight on the day clocks went back; a year earlier the
    // same date was still on daylight time.
    const now = new Date('2026-11-02T04:30:00Z');
    const { start } = getCalendarSupportedRange(now);

    expect(start.getTime()).toBeGreaterThan(now.getTime() - YEAR_MS);
    expect(localDate(start)).toBe('2025-11-03');
  });

  it('gives up the oldest day in the last minutes before midnight', () => {
    expect(
      localDate(getCalendarSupportedRange(new Date(2026, 11, 4, 23, 40)).start)
    ).toBe('2025-12-05');
    expect(
      localDate(getCalendarSupportedRange(new Date(2026, 11, 4, 23, 50)).start)
    ).toBe('2025-12-06');
  });
});
