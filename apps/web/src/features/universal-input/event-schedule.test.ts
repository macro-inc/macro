import { afterAll, beforeAll, expect, it } from 'vitest';
import { draftEventSchedule } from './event-schedule';

const systemTimeZone = process.env.TZ;
beforeAll(() => {
  process.env.TZ = 'UTC';
});
afterAll(() => {
  process.env.TZ = systemTimeZone;
});

const weeklyOnMonday = JSON.stringify({
  frequency: 'WEEKLY',
  interval: 1,
  byDay: ['MO'],
  ends: { kind: 'never' },
});

it('keeps a New York account’s weekly event at 10am New York on a UTC device', () => {
  expect(
    draftEventSchedule(
      {
        start: '2026-12-07T10:00',
        end: '2026-12-07T10:30',
        recurrence: weeklyOnMonday,
      },
      'America/New_York'
    )
  ).toEqual({
    time: {
      kind: 'timed',
      startsAt: '2026-12-07T15:00:00.000Z',
      endsAt: '2026-12-07T15:30:00.000Z',
      timeZone: 'America/New_York',
    },
    recurrenceLines: ['RRULE:FREQ=WEEKLY;BYDAY=MO'],
  });
});

it('refuses a time the zone skips at the start of daylight saving', () => {
  expect(
    draftEventSchedule(
      { start: '2027-03-14T02:30', end: '2027-03-14T03:30', recurrence: '' },
      'America/New_York'
    )
  ).toBeUndefined();
});
