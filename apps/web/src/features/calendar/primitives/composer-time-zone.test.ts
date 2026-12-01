import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { composerRangeInstants, withWallClockIn } from './composer-time-zone';

describe('withWallClockIn', () => {
  const systemTimeZone = process.env.TZ;
  beforeAll(() => {
    process.env.TZ = 'Europe/London';
  });
  afterAll(() => {
    process.env.TZ = systemTimeZone;
  });

  it('keeps the picked slot when a new event starts in another zone', () => {
    // 3 PM in London on a December day is 10 AM in New York.
    const slot = {
      allDay: false,
      start: '2026-12-03T15:00',
      end: '2026-12-03T16:00',
    };

    const inNewYork = withWallClockIn(slot, 'America/New_York');

    expect(inNewYork).toEqual({
      allDay: false,
      start: '2026-12-03T10:00',
      end: '2026-12-03T11:00',
    });
    expect(composerRangeInstants(inNewYork, 'America/New_York')).toEqual({
      start: new Date('2026-12-03T15:00:00Z'),
      end: new Date('2026-12-03T16:00:00Z'),
    });
  });

  it('changes nothing in the device zone', () => {
    const slot = {
      allDay: false,
      start: '2026-12-03T15:00',
      end: '2026-12-03T16:00',
    };

    expect(withWallClockIn(slot, 'Europe/London')).toEqual(slot);
  });

  it('leaves all-day drafts and dates without a time as they are', () => {
    const day = { allDay: true, start: '2026-12-03', end: '2026-12-03' };

    expect(withWallClockIn(day, 'America/New_York')).toEqual(day);
  });
});
