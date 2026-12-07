import { afterEach, describe, expect, it } from 'vitest';
import { propertyDateSortKey } from './sort';
import { wholeDayMidnightIn } from './stored-day';
import {
  readStoredDate,
  storedDateInstant,
  writeStoredDate,
} from './whole-day';

const systemTimeZone = process.env.TZ;
afterEach(() => {
  process.env.TZ = systemTimeZone;
});

// Each zone's daylight-saving change in 2026, as the local day it happens on.
const ZONES = [
  { zone: 'America/Los_Angeles', dstDay: [2026, 2, 8] },
  { zone: 'Europe/Berlin', dstDay: [2026, 2, 29] },
  { zone: 'Pacific/Auckland', dstDay: [2026, 3, 5] },
  { zone: 'UTC', dstDay: [2026, 2, 8] },
] as const;

function localDay(date: Date) {
  return [date.getFullYear(), date.getMonth(), date.getDate(), date.getHours()];
}

describe.each(ZONES)('whole days for a viewer in $zone', ({ zone, dstDay }) => {
  const [year, month, day] = dstDay;
  const stored = new Date(Date.UTC(year, month, day)).toISOString();

  it('reads a day held at 00:00 UTC as that local day, and every other value as its instant', () => {
    process.env.TZ = zone;
    expect(
      localDay(readStoredDate('2026-12-05T00:00:00Z', undefined, true))
    ).toEqual([2026, 11, 5, 0]);
    expect(localDay(readStoredDate(stored, false, true))).toEqual([
      year,
      month,
      day,
      0,
    ]);
    for (const value of ['2026-12-05T00:00:00Z', stored]) {
      expect(readStoredDate(value, true, true)).toEqual(new Date(value));
      expect(readStoredDate(value, undefined, false)).toEqual(new Date(value));
    }
    expect(readStoredDate('2026-12-05T08:00:00Z', undefined, true)).toEqual(
      new Date('2026-12-05T08:00:00Z')
    );
    expect(storedDateInstant('not a date', undefined, true)).toBe('not a date');
  });

  it('writes a whole day as 00:00 UTC of its local day, from its first to its last moment', () => {
    process.env.TZ = zone;
    const start = new Date(year, month, day);
    const end = new Date(year, month, day, 23, 59, 59, 999);
    for (const date of [start, end]) {
      expect(writeStoredDate(date, false, true)).toBe(stored);
      expect(
        readStoredDate(writeStoredDate(date, false, true), false, true)
      ).toEqual(start);
    }
    expect(writeStoredDate(new Date(year, month, day + 1), false, true)).toBe(
      new Date(Date.UTC(year, month, day + 1)).toISOString()
    );
    expect(writeStoredDate(end, true, true)).toBe(end.toISOString());
    expect(writeStoredDate(end, false, false)).toBe(end.toISOString());
  });

  it('compares a whole day as its midnight in the zone a list sent, as the server does', () => {
    const expected = wholeDayMidnightIn(stored, false, zone);
    expect(expected).toBeDefined();
    expect(
      new Intl.DateTimeFormat('sv-SE', {
        timeZone: zone,
        dateStyle: 'short',
        timeStyle: 'short',
      }).format(expected)
    ).toBe(`${stored.slice(0, 10)} 00:00`);
    expect(
      propertyDateSortKey(stored, { hasTime: false, timeZone: zone })
    ).toBe((expected ?? 0) * 1000);
    expect(wholeDayMidnightIn(stored, true, zone)).toBeUndefined();
    expect(wholeDayMidnightIn(stored, false, undefined)).toBeUndefined();
    expect(
      wholeDayMidnightIn('2026-12-05T08:00:00Z', false, zone)
    ).toBeUndefined();
  });
});

describe('whole-day sort keys', () => {
  it('order a whole day after a timed value earlier that day only west of UTC', () => {
    const day = '2026-12-05T00:00:00Z';
    const morning = '2026-12-05T03:00:00Z';
    const key = (value: string, hasTime: boolean, timeZone?: string) =>
      propertyDateSortKey(value, { hasTime, timeZone }) ?? 0;

    expect(key(day, false) < key(morning, true)).toBe(true);
    expect(key(day, false, 'America/Los_Angeles')).toBe(
      Date.UTC(2026, 11, 5, 8) * 1000
    );
    expect(key(day, false, 'America/Los_Angeles') > key(morning, true)).toBe(
      true
    );
    expect(key(day, false, 'Pacific/Auckland')).toBe(
      Date.UTC(2026, 11, 4, 11) * 1000
    );
  });
});
