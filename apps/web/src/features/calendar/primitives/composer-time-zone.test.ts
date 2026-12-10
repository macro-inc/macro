import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import {
  composerRangeInstants,
  inTimeZoneKeepingMoments,
  namedTimeZoneLabel,
  rezonedComposerDraft,
  withWallClockIn,
} from './composer-time-zone';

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

describe('inTimeZoneKeepingMoments', () => {
  const systemTimeZone = process.env.TZ;
  beforeAll(() => {
    process.env.TZ = 'Europe/London';
  });
  afterAll(() => {
    process.env.TZ = systemTimeZone;
  });

  it('writes a slot in the person’s zone when both moments survive', () => {
    expect(
      inTimeZoneKeepingMoments(
        { allDay: false, start: '2026-12-03T15:00', end: '2026-12-03T16:00' },
        'America/New_York'
      )
    ).toEqual({
      allDay: false,
      start: '2026-12-03T10:00',
      end: '2026-12-03T11:00',
    });
  });

  it('keeps a slot in the repeated daylight-saving hour in the device zone', () => {
    // 05:30 and 06:30 UTC on 1 November 2026 are both 1:30 AM in New York.
    expect(
      inTimeZoneKeepingMoments(
        { allDay: false, start: '2026-11-01T05:30', end: '2026-11-01T06:30' },
        'America/New_York'
      )
    ).toBeUndefined();
  });

  it('keeps given moments from the device’s own repeated hour', () => {
    // 01:15 and 01:45 UTC on 25 October 2026 are the second 1:15 and 1:45 AM
    // in London; the device clock alone reads as the first, an hour earlier.
    expect(
      inTimeZoneKeepingMoments(
        { allDay: false, start: '2026-10-25T01:15', end: '2026-10-25T01:45' },
        'America/New_York',
        {
          start: new Date('2026-10-25T01:15:00Z'),
          end: new Date('2026-10-25T01:45:00Z'),
        }
      )
    ).toEqual({
      allDay: false,
      start: '2026-10-24T21:15',
      end: '2026-10-24T21:45',
    });
  });
});

describe('rezonedComposerDraft', () => {
  const systemTimeZone = process.env.TZ;
  beforeAll(() => {
    // The device has already moved to Los Angeles.
    process.env.TZ = 'America/Los_Angeles';
  });
  afterAll(() => {
    process.env.TZ = systemTimeZone;
  });

  it('writes a draft opened in UTC as the same moments in the new zone', () => {
    expect(
      rezonedComposerDraft(
        { allDay: false, start: '2026-12-10T10:00', end: '2026-12-10T10:15' },
        'UTC',
        'America/Los_Angeles'
      )
    ).toEqual({
      allDay: false,
      start: '2026-12-10T02:00',
      end: '2026-12-10T02:15',
    });
  });

  it('leaves an all-day draft as it is', () => {
    const day = { allDay: true, start: '2026-12-10', end: '2026-12-10' };
    expect(rezonedComposerDraft(day, 'UTC', 'America/Los_Angeles')).toBe(day);
  });
});

describe('namedTimeZoneLabel', () => {
  it('names the place of a zone away from the device', () => {
    const short = 'EST';
    expect(
      namedTimeZoneLabel(short, 'America/New_York', 'America/Los_Angeles', true)
    ).not.toBe(short);
    expect(
      namedTimeZoneLabel(short, 'America/New_York', 'America/New_York', true)
    ).toBe(short);
  });

  it('keeps an abbreviation that already names the place', () => {
    const short = 'UTC';
    expect(namedTimeZoneLabel(short, 'UTC', 'America/Los_Angeles', true)).toBe(
      short
    );
  });
});
