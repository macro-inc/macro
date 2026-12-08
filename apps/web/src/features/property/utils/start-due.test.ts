import { formatDuration } from '@app/components/date-time-range/time-options';
import { interfaceLanguageReady, setInterfaceLanguage } from '@app/lib/i18n';
import {
  afterAll,
  afterEach,
  beforeAll,
  describe,
  expect,
  it,
  vi,
} from 'vitest';
import { SYSTEM_PROPERTY_IDS } from '../identifiers';
import type { Property } from '../types';

const calendarPreferences = vi.hoisted(() => ({ timeFormat: '12-hour' }));
vi.mock('@app/features/calendar/utils/preferences', () => ({
  useCalendarPreferences: () => [calendarPreferences],
}));

import {
  addTime,
  changeDay,
  clearDate,
  formatStartDueCompact,
  pickDay,
  pickerTimeOptions,
  pickMoment,
  pickTime,
  removeTime,
  rescheduledStartDue,
  startDueOf,
  startsAtDue,
  timelineDates,
  withStartDateBeforeDue,
} from './start-due';

const NOW = new Date(2026, 10, 20);

describe('formatStartDueCompact for whole days', () => {
  it('reads as one date when the start and due date share a day', () => {
    expect(
      formatStartDueCompact(
        { start: new Date(2026, 10, 25), due: new Date(2026, 10, 25, 23, 59) },
        NOW
      )
    ).toBe('Nov 25');
    expect(
      formatStartDueCompact(
        { start: new Date(2027, 0, 4), due: new Date(2027, 0, 4) },
        NOW
      )
    ).toBe('Jan 4, 2027');
  });

  it('reads as a range within the current year', () => {
    expect(
      formatStartDueCompact(
        { start: new Date(2026, 10, 23), due: new Date(2026, 10, 27) },
        NOW
      )
    ).toBe('Nov 23 → Nov 27');
  });

  it('names the year once when it is not the current one', () => {
    expect(
      formatStartDueCompact(
        { start: new Date(2027, 0, 4), due: new Date(2027, 0, 8) },
        NOW
      )
    ).toBe('Jan 4 → Jan 8, 2027');
  });

  it('names both years when the range crosses one', () => {
    expect(
      formatStartDueCompact(
        { start: new Date(2026, 11, 28), due: new Date(2027, 0, 3) },
        NOW
      )
    ).toBe('Dec 28, 2026 → Jan 3, 2027');
  });

  it('leaves the end open without a due date', () => {
    expect(
      formatStartDueCompact({ start: new Date(2026, 10, 23), due: null }, NOW)
    ).toBe('Nov 23 →');
  });

  it('has no range without a start', () => {
    expect(
      formatStartDueCompact({ start: null, due: new Date(2026, 10, 27) }, NOW)
    ).toBeUndefined();
  });
});

describe('pickDay', () => {
  const range = { start: new Date(2026, 10, 23), due: new Date(2026, 10, 27) };

  it('sets the date that is picked, a start at the start of its day', () => {
    expect(pickDay(range, 'due', new Date(2026, 10, 30, 23, 59))).toEqual({
      dates: { start: range.start, due: new Date(2026, 10, 30, 23, 59) },
      changed: ['due'],
    });
    expect(pickDay(range, 'start', new Date(2026, 10, 25, 23, 59))).toEqual({
      dates: { start: new Date(2026, 10, 25), due: range.due },
      changed: ['start'],
    });
  });

  it('pulls the start back to a due day picked before it, saving the start first', () => {
    expect(pickDay(range, 'due', new Date(2026, 10, 20, 23, 59))).toEqual({
      dates: {
        start: new Date(2026, 10, 20),
        due: new Date(2026, 10, 20, 23, 59),
      },
      changed: ['start', 'due'],
    });
  });

  it('moves the due date with a start day picked after it, keeping the days between', () => {
    expect(pickDay(range, 'start', new Date(2026, 11, 1))).toEqual({
      dates: { start: new Date(2026, 11, 1), due: new Date(2026, 11, 5) },
      changed: ['start', 'due'],
    });
    expect(
      pickDay({ start: null, due: range.due }, 'start', new Date(2026, 11, 1))
    ).toEqual({
      dates: { start: new Date(2026, 11, 1), due: new Date(2026, 11, 1) },
      changed: ['start', 'due'],
    });
  });

  it('never moves the due date for a start on or before it', () => {
    expect(pickDay(range, 'start', range.due)).toEqual({
      dates: { start: range.due, due: range.due },
      changed: ['start'],
    });
  });

  it('lets either date be set alone', () => {
    expect(pickDay({ start: null, due: null }, 'start', range.start)).toEqual({
      dates: { start: range.start, due: null },
      changed: ['start'],
    });
    expect(pickDay({ start: null, due: null }, 'due', range.due)).toEqual({
      dates: { start: null, due: range.due },
      changed: ['due'],
    });
  });
});

const at = (day: number, hours: number, minutes = 0) =>
  new Date(2026, 10, day, hours, minutes);

describe('dates with times', () => {
  it('mark the end without a time when only one end has one', () => {
    const date = (value: Date, hasTime?: boolean) =>
      ({
        valueType: 'DATE',
        value,
        ...(hasTime ? { hasTime } : {}),
      }) as Property;
    expect(startDueOf(date(at(20, 19)), date(at(30, 15), true))).toEqual({
      start: at(20, 19),
      due: at(30, 15),
      timed: true,
      wholeDay: 'start',
    });
    expect(startDueOf(undefined, date(at(30, 15), true))).toEqual({
      start: null,
      due: at(30, 15),
      timed: true,
    });
    expect(startDueOf(date(at(26, 14), true), date(at(30, 15), true))).toEqual({
      start: at(26, 14),
      due: at(30, 15),
      timed: true,
    });
  });

  it('follow the calendar clock setting', () => {
    calendarPreferences.timeFormat = '24-hour';
    try {
      expect(
        formatStartDueCompact(
          { start: null, due: at(26, 16), timed: true },
          NOW
        )
      ).toBe('Nov 26, 16:00');
    } finally {
      calendarPreferences.timeFormat = '12-hour';
    }
  });

  it('move the due date with a new start time, keeping the length', () => {
    expect(
      pickTime(
        { start: at(26, 14), due: at(26, 16), timed: true },
        'start',
        at(26, 0),
        15 * 60
      )
    ).toEqual({
      dates: { start: at(26, 15), due: at(26, 17), timed: true },
      changed: ['start', 'due'],
    });
  });

  it('move the start back to a due time picked before it', () => {
    expect(
      pickTime(
        { start: at(26, 14), due: at(26, 16), timed: true },
        'due',
        at(26, 0),
        13 * 60
      )
    ).toEqual({
      dates: { start: at(26, 13), due: at(26, 13), timed: true },
      changed: ['start', 'due'],
    });
    expect(
      pickTime(
        { start: at(26, 14), due: at(26, 16), timed: true },
        'due',
        at(27, 0),
        9 * 60
      )
    ).toEqual({
      dates: { start: at(26, 14), due: at(27, 9), timed: true },
      changed: ['due'],
    });
  });

  it('move the due date to a start time picked past it when there is no length to keep', () => {
    expect(
      pickTime(
        { start: null, due: at(26, 2), timed: true },
        'start',
        at(26, 0),
        13 * 60
      )
    ).toEqual({
      dates: { start: at(26, 13), due: at(26, 13), timed: true },
      changed: ['start', 'due'],
    });
    expect(
      pickTime(
        { start: at(26, 16), due: at(26, 14), timed: true },
        'start',
        at(26, 0),
        15 * 60
      )
    ).toEqual({
      dates: { start: at(26, 15), due: at(26, 15), timed: true },
      changed: ['start', 'due'],
    });
  });

  it('leave the due date for a start time before it when there is no length to keep', () => {
    expect(
      pickTime(
        { start: null, due: at(26, 16), timed: true },
        'start',
        at(26, 0),
        13 * 60
      )
    ).toEqual({
      dates: { start: at(26, 13), due: at(26, 16), timed: true },
      changed: ['start'],
    });
    expect(
      pickTime(
        { start: at(26, 16), due: at(26, 14), timed: true },
        'start',
        at(26, 0),
        9 * 60
      )
    ).toEqual({
      dates: { start: at(26, 9), due: at(26, 14), timed: true },
      changed: ['start'],
    });
  });

  it('leave a timed due date for a start time on a whole-day start, unless the start passes it', () => {
    const dates = {
      start: at(24, 0),
      due: at(27, 20),
      timed: true,
      wholeDay: 'start' as const,
    };
    // The start has a time now, so neither end is a whole day.
    expect(pickTime(dates, 'start', at(24, 0), 9 * 60)).toEqual({
      dates: { ...dates, start: at(24, 9), wholeDay: undefined },
      changed: ['start'],
    });
    const sameDay = { ...dates, start: at(27, 0) };
    expect(pickTime(sameDay, 'start', at(27, 0), 9 * 60)).toEqual({
      dates: { ...sameDay, start: at(27, 9), wholeDay: undefined },
      changed: ['start'],
    });
    expect(pickTime(sameDay, 'start', at(27, 0), 21 * 60)).toEqual({
      dates: {
        ...sameDay,
        start: at(27, 21),
        due: at(27, 21),
        wholeDay: undefined,
      },
      changed: ['start', 'due'],
    });
  });

  it('keep a whole-day due date a whole day, at the end of its day once a start time passes it', () => {
    const endOfDay = new Date(2026, 10, 26, 23, 59, 59, 999);
    const dates = {
      start: at(26, 9),
      due: endOfDay,
      timed: true,
      wholeDay: 'due' as const,
    };
    expect(pickTime(dates, 'start', at(26, 0), 14 * 60)).toEqual({
      dates: { ...dates, start: at(26, 14) },
      changed: ['start'],
    });
    const midnight = { ...dates, start: at(26, 0), due: at(26, 0) };
    expect(pickTime(midnight, 'start', at(26, 0), 14 * 60)).toEqual({
      dates: { ...midnight, start: at(26, 14), due: endOfDay },
      changed: ['start', 'due'],
    });
  });
});

describe('a date without a time beside one with a time', () => {
  const endOfDay = (day: number) => new Date(2026, 10, day, 23, 59, 59, 999);

  it('stays a whole day when its day is picked', () => {
    expect(
      pickDay(
        { start: at(26, 14), due: null, timed: true },
        'due',
        endOfDay(28)
      )
    ).toEqual({
      dates: {
        start: at(26, 14),
        due: endOfDay(28),
        timed: true,
        wholeDay: 'due',
      },
      changed: ['due'],
    });
  });

  it("is held at the end of a timed start's day when picked on it", () => {
    expect(
      pickDay(
        { start: at(26, 14), due: at(28, 0), timed: true, wholeDay: 'due' },
        'due',
        at(26, 0)
      )
    ).toEqual({
      dates: {
        start: at(26, 14),
        due: endOfDay(26),
        timed: true,
        wholeDay: 'due',
      },
      changed: ['due'],
    });
  });

  it('pulls a timed start back to its day, keeping the start time', () => {
    expect(
      pickDay(
        { start: at(26, 14), due: at(28, 0), timed: true, wholeDay: 'due' },
        'due',
        at(24, 0)
      )
    ).toEqual({
      dates: {
        start: at(24, 14),
        due: endOfDay(24),
        timed: true,
        wholeDay: 'due',
      },
      changed: ['start', 'due'],
    });
  });

  it('takes a timed due date along, keeping its time and the days between', () => {
    expect(
      pickDay(
        { start: at(24, 0), due: at(26, 16), timed: true, wholeDay: 'start' },
        'start',
        at(30, 0)
      )
    ).toEqual({
      dates: {
        start: at(30, 0),
        due: new Date(2026, 11, 2, 16),
        timed: true,
        wholeDay: 'start',
      },
      changed: ['start', 'due'],
    });
  });
});

describe('changeDay', () => {
  const endOfDay = (day: number) => new Date(2026, 10, day, 23, 59, 59, 999);

  it('keeps the time of day on the new day', () => {
    expect(
      changeDay(
        { start: at(26, 14), due: at(26, 16), timed: true },
        'due',
        at(28, 0)
      )
    ).toEqual({
      dates: { start: at(26, 14), due: at(28, 16), timed: true },
      changed: ['due'],
    });
  });

  it('pulls the start back to a due day before it, each keeping its time', () => {
    expect(
      changeDay(
        { start: at(26, 14), due: at(27, 16), timed: true },
        'due',
        at(24, 0)
      )
    ).toEqual({
      dates: { start: at(24, 14), due: at(24, 16), timed: true },
      changed: ['start', 'due'],
    });
  });

  it("takes the start along when the due time falls before it on the start's day", () => {
    expect(
      changeDay(
        { start: at(26, 14), due: at(27, 9), timed: true },
        'due',
        at(26, 0)
      )
    ).toEqual({
      dates: { start: at(26, 9), due: at(26, 9), timed: true },
      changed: ['start', 'due'],
    });
  });

  it('moves the due date with a start day after it, keeping the days between', () => {
    expect(
      changeDay(
        { start: at(26, 14), due: at(27, 16), timed: true },
        'start',
        at(30, 0)
      )
    ).toEqual({
      dates: {
        start: at(30, 14),
        due: new Date(2026, 11, 1, 16),
        timed: true,
      },
      changed: ['start', 'due'],
    });
    expect(
      changeDay(
        { start: at(25, 9), due: endOfDay(26), timed: true, wholeDay: 'due' },
        'start',
        at(28, 0)
      )
    ).toEqual({
      dates: {
        start: at(28, 9),
        due: endOfDay(29),
        timed: true,
        wholeDay: 'due',
      },
      changed: ['start', 'due'],
    });
  });

  it('holds a midnight whole-day due at the end of its day when the start moves onto it', () => {
    expect(
      changeDay(
        { start: at(25, 9), due: at(28, 0), timed: true, wholeDay: 'due' },
        'start',
        at(28, 0)
      )
    ).toEqual({
      dates: {
        start: at(28, 9),
        due: endOfDay(28),
        timed: true,
        wholeDay: 'due',
      },
      changed: ['start', 'due'],
    });
  });
});

describe('addTime', () => {
  const endOfDay = (day: number) => new Date(2026, 10, day, 23, 59, 59, 999);

  it("gives the date the next full hour on its own day, or the other date's", () => {
    expect(
      addTime({ start: null, due: at(27, 0) }, 'due', at(20, 9, 41))
    ).toEqual({
      dates: { start: null, due: at(27, 10), timed: true },
      changed: ['due'],
    });
    expect(
      addTime({ start: null, due: at(27, 0) }, 'start', at(20, 9, 41))
    ).toEqual({
      dates: {
        start: at(27, 10),
        due: endOfDay(27),
        timed: true,
        wholeDay: 'due',
      },
      changed: ['start', 'due'],
    });
  });

  it('gives a date set on neither side the next full hour, tomorrow late in the evening', () => {
    expect(addTime({ start: null, due: null }, 'due', at(20, 9, 41))).toEqual({
      dates: { start: null, due: at(20, 10), timed: true },
      changed: ['due'],
    });
    expect(addTime({ start: null, due: null }, 'due', at(20, 23, 41))).toEqual({
      dates: { start: null, due: at(21, 0), timed: true },
      changed: ['due'],
    });
  });

  it("gives a due date on a timed start's day the hour after the start", () => {
    expect(
      addTime(
        { start: at(26, 14), due: endOfDay(26), timed: true, wholeDay: 'due' },
        'due',
        at(20, 9, 41)
      )
    ).toEqual({
      dates: { start: at(26, 14), due: at(26, 15), timed: true },
      changed: ['due'],
    });
    expect(
      addTime({ start: at(26, 14), due: null, timed: true }, 'due', at(20, 9))
    ).toEqual({
      dates: { start: at(26, 14), due: at(26, 15), timed: true },
      changed: ['due'],
    });
  });

  it("keeps a start an hour before a timed due date on its day, leaving the due date's time", () => {
    expect(
      addTime(
        { start: null, due: at(27, 9), timed: true },
        'start',
        at(20, 17, 20)
      )
    ).toEqual({
      dates: {
        start: at(27, 8),
        due: at(27, 9),
        timed: true,
      },
      changed: ['start'],
    });
  });

  it("never puts a due date before a timed start's exact moment", () => {
    const start = new Date(2026, 10, 26, 23, 50, 30);
    expect(
      addTime({ start, due: null, timed: true }, 'due', at(20, 9))
    ).toEqual({
      dates: { start, due: start, timed: true },
      changed: ['due'],
    });
  });

  it('keeps a due date on or after a late timed start', () => {
    expect(
      addTime(
        { start: at(26, 23, 50), due: null, timed: true },
        'due',
        at(20, 9)
      )
    ).toEqual({
      dates: { start: at(26, 23, 50), due: at(26, 23, 50), timed: true },
      changed: ['due'],
    });
  });

  it('leaves the other date without a time', () => {
    expect(
      addTime({ start: at(23, 0), due: at(27, 0) }, 'start', at(20, 9, 41))
    ).toEqual({
      dates: {
        start: at(23, 10),
        due: at(27, 0),
        timed: true,
        wholeDay: 'due',
      },
      changed: ['start'],
    });
  });
});

describe('pickMoment', () => {
  it('gives the date the time typed with it, beside a date without one', () => {
    expect(
      pickMoment({ start: at(23, 0), due: at(27, 0) }, 'due', at(27, 15))
    ).toEqual({
      dates: {
        start: at(23, 0),
        due: at(27, 15),
        timed: true,
        wholeDay: 'start',
      },
      changed: ['due'],
    });
  });
});

describe('removeTime', () => {
  it('makes the date a whole day again and leaves the other its time', () => {
    expect(
      removeTime({ start: at(26, 14), due: at(27, 16), timed: true }, 'start')
    ).toEqual({
      dates: {
        start: at(26, 0),
        due: at(27, 16),
        timed: true,
        wholeDay: 'start',
      },
      changed: ['start'],
    });
    expect(
      removeTime(
        { start: at(26, 0), due: at(27, 16), timed: true, wholeDay: 'start' },
        'due'
      )
    ).toEqual({
      dates: { start: at(26, 0), due: at(27, 0) },
      changed: ['due'],
    });
  });

  it("holds a due date on a timed start's day at the end of that day", () => {
    expect(
      removeTime({ start: at(26, 14), due: at(26, 16), timed: true }, 'due')
    ).toEqual({
      dates: {
        start: at(26, 14),
        due: new Date(2026, 10, 26, 23, 59, 59, 999),
        timed: true,
        wholeDay: 'due',
      },
      changed: ['due'],
    });
  });
});

describe('clearDate', () => {
  it('clears only that date, the other keeping its time', () => {
    expect(
      clearDate({ start: at(26, 14), due: at(27, 16), timed: true }, 'start')
    ).toEqual({
      dates: { start: null, due: at(27, 16), timed: true },
      changed: ['start'],
    });
    expect(clearDate({ start: at(26, 0), due: at(27, 0) }, 'due')).toEqual({
      dates: { start: at(26, 0), due: null },
      changed: ['due'],
    });
  });
});

describe('formatStartDueCompact', () => {
  it('writes times compactly, as on a calendar event', () => {
    expect(
      formatStartDueCompact(
        { start: at(26, 14), due: at(26, 16), timed: true },
        NOW
      )
    ).toBe('Nov 26, 2–4pm');
    expect(
      formatStartDueCompact(
        { start: at(26, 14), due: at(28, 16, 30), timed: true },
        NOW
      )
    ).toBe('Nov 26 → Nov 28');
    expect(
      formatStartDueCompact({ start: null, due: at(26, 9), timed: true }, NOW)
    ).toBe('Nov 26, 9am');
  });

  it('writes one time when the start and due date are the same moment', () => {
    expect(
      formatStartDueCompact(
        { start: at(26, 13), due: at(26, 13), timed: true },
        NOW
      )
    ).toBe('Nov 26, 1pm');
  });

  it('reads an end saved as a whole day without a time', () => {
    expect(
      formatStartDueCompact(
        { start: at(26, 0), due: at(26, 15), timed: true, wholeDay: 'start' },
        NOW
      )
    ).toBe('Nov 26, 3pm');
    expect(
      formatStartDueCompact(
        { start: at(26, 14), due: at(26, 0), timed: true, wholeDay: 'due' },
        NOW
      )
    ).toBe('Nov 26, 2pm → Nov 26');
  });

  it('reads whole days as the full form does', () => {
    expect(
      formatStartDueCompact({ start: at(23, 0), due: at(27, 0) }, NOW)
    ).toBe('Nov 23 → Nov 27');
  });
});

describe('dates with times, at the edges', () => {
  describe('on a daylight saving day', () => {
    const systemTimeZone = process.env.TZ;
    beforeAll(() => {
      process.env.TZ = 'America/New_York';
    });
    afterAll(() => {
      process.env.TZ = systemTimeZone;
    });

    it('keeps the clock time picked and the clock time carried to another day', () => {
      expect(new Date(2026, 2, 9).getTimezoneOffset()).toBe(240);
      const springForward = new Date(2026, 2, 8);
      expect(
        pickTime(
          { start: null, due: null, timed: true },
          'due',
          springForward,
          14 * 60
        ).dates.due?.getHours()
      ).toBe(14);
      expect(
        addTime(
          { start: null, due: springForward },
          'due',
          new Date(2026, 2, 8, 13, 41)
        ).dates.due?.getHours()
      ).toBe(14);
      const moved = changeDay(
        { start: null, due: new Date(2026, 10, 1, 14), timed: true },
        'due',
        new Date(2026, 10, 2)
      ).dates.due;
      expect([moved?.getDate(), moved?.getHours()]).toEqual([2, 14]);
    });
  });
});

describe('rescheduledStartDue', () => {
  it('saves only the end a whole-day edge drag moved, compared by day', () => {
    expect(
      rescheduledStartDue(
        { start: at(23, 0), due: at(27, 23, 59) },
        { start: at(23, 0), end: at(29, 0), allDay: true }
      )
    ).toEqual([{ field: 'due', value: at(29, 0), hasTime: false }]);
  });

  it('saves the due date first when a moved bar starts after the saved due date', () => {
    expect(
      rescheduledStartDue(
        { start: at(23, 0), due: at(25, 0) },
        { start: at(26, 0), end: at(28, 0), allDay: true }
      )
    ).toEqual([
      { field: 'due', value: at(28, 0), hasTime: false },
      { field: 'start', value: at(26, 0), hasTime: false },
    ]);
    expect(
      rescheduledStartDue(
        { start: at(23, 0), due: at(27, 0) },
        { start: at(22, 0), end: at(26, 0), allDay: true }
      ).map((end) => end.field)
    ).toEqual(['start', 'due']);
  });

  it('keeps the times of a timed bar and compares them by moment', () => {
    expect(
      rescheduledStartDue(
        { start: at(26, 14), due: at(26, 16) },
        { start: at(26, 15), end: at(26, 16), allDay: false }
      )
    ).toEqual([{ field: 'start', value: at(26, 15), hasTime: true }]);
  });

  it('keeps an end saved as a whole day whole on a timed bar', () => {
    expect(
      rescheduledStartDue(
        { start: at(23, 0), due: at(27, 15), wholeDay: 'start' },
        { start: at(24, 0), end: at(28, 15), allDay: false }
      )
    ).toEqual([
      { field: 'start', value: at(24, 0), hasTime: false },
      { field: 'due', value: at(28, 15), hasTime: true },
    ]);
  });

  it('compares an end saved as a whole day by its day on a timed bar, and saves it at the time of day it was held at', () => {
    expect(
      rescheduledStartDue(
        { start: at(23, 0), due: at(27, 15), wholeDay: 'start' },
        { start: at(23, 1), end: at(27, 15), allDay: false }
      )
    ).toEqual([]);
    expect(
      rescheduledStartDue(
        { start: at(23, 0), due: at(27, 15), wholeDay: 'start' },
        { start: at(24, 1), end: at(27, 15), allDay: false }
      )
    ).toEqual([{ field: 'start', value: at(24, 0), hasTime: false }]);
  });

  it('keeps a whole-day due held at the end of its day there, so it stays after the start', () => {
    const endOfDay = (day: number) => new Date(2026, 9, day, 23, 59, 59, 999);
    expect(
      rescheduledStartDue(
        {
          start: new Date(2026, 9, 9, 9),
          due: endOfDay(9),
          wholeDay: 'due',
        },
        { start: new Date(2026, 9, 10, 9), end: endOfDay(10), allDay: false }
      )
    ).toEqual([
      { field: 'due', value: endOfDay(10), hasTime: false },
      { field: 'start', value: new Date(2026, 9, 10, 9), hasTime: true },
    ]);
  });

  it('holds a midnight whole-day due at the end of its day when the start is dragged onto it', () => {
    const endOfDay = new Date(2026, 10, 27, 23, 59, 59, 999);
    expect(
      rescheduledStartDue(
        { start: at(25, 9), due: at(27, 0), wholeDay: 'due' },
        { start: at(27, 9), end: endOfDay, allDay: false }
      )
    ).toEqual([
      { field: 'due', value: endOfDay, hasTime: false },
      { field: 'start', value: at(27, 9), hasTime: true },
    ]);
  });

  it('saves a whole-day start at the start of its new day, before a timed due date on it', () => {
    expect(
      rescheduledStartDue(
        {
          start: new Date(2026, 10, 27, 23, 59, 59, 999),
          due: at(29, 10),
          wholeDay: 'start',
        },
        {
          start: at(29, 0),
          end: new Date(2026, 11, 1, 10),
          allDay: false,
        }
      )
    ).toEqual([
      { field: 'start', value: at(29, 0), hasTime: false },
      { field: 'due', value: new Date(2026, 11, 1, 10), hasTime: true },
    ]);
  });

  it('gives a task drawn from its created date a start only when the start moved', () => {
    const created = new Date(2026, 10, 20, 9, 12);
    expect(
      rescheduledStartDue(
        { start: created, due: at(27, 0) },
        { start: at(20, 0), end: at(28, 0), allDay: true }
      )
    ).toEqual([{ field: 'due', value: at(28, 0), hasTime: false }]);
    expect(
      rescheduledStartDue(
        { start: created, due: at(27, 0) },
        { start: at(21, 0), end: at(28, 0), allDay: true }
      ).map((end) => end.field)
    ).toEqual(['start', 'due']);
  });

  it('saves the start of a bar drawn from its due date when only its due date moves', () => {
    expect(
      rescheduledStartDue(
        { start: at(18, 0), due: at(18, 0), startsAtDue: true },
        { start: at(18, 0), end: at(21, 0), allDay: true }
      )
    ).toEqual([
      { field: 'start', value: at(18, 0), hasTime: false },
      { field: 'due', value: at(21, 0), hasTime: false },
    ]);
    expect(
      rescheduledStartDue(
        { start: at(18, 15), due: at(18, 15), startsAtDue: true },
        { start: at(18, 15), end: at(18, 17), allDay: false }
      )
    ).toEqual([
      { field: 'start', value: at(18, 15), hasTime: true },
      { field: 'due', value: at(18, 17), hasTime: true },
    ]);
    expect(
      rescheduledStartDue(
        { start: at(18, 0), due: at(18, 0), startsAtDue: true },
        { start: at(18, 0), end: at(18, 0), allDay: true }
      )
    ).toEqual([]);
  });
});

describe('timelineDates', () => {
  const created = at(20, 9);

  it('starts a bar without a Start Date at its creation, or at a due date that came first', () => {
    expect(
      timelineDates({ start: undefined, due: at(27, 0), created })
    ).toEqual({ start: created, end: at(27, 0) });
    expect(
      timelineDates({ start: undefined, due: at(19, 0), created })
    ).toEqual({ start: at(19, 0), end: at(19, 0) });
    expect(
      timelineDates({
        start: undefined,
        due: at(20, 8),
        dueHasTime: true,
        created,
      })
    ).toEqual({ start: at(20, 8), end: at(20, 8) });
    expect(timelineDates({ start: undefined, due: null, created })).toEqual({
      start: created,
      end: null,
    });
  });

  it('compares a due date without a time to the created date by day', () => {
    expect(startsAtDue({ start: undefined, due: at(20, 0), created })).toBe(
      false
    );
    expect(startsAtDue({ start: undefined, due: at(19, 0), created })).toBe(
      true
    );
    expect(
      startsAtDue({
        start: undefined,
        due: at(20, 8),
        dueHasTime: true,
        created,
      })
    ).toBe(true);
    expect(
      startsAtDue({
        start: undefined,
        due: at(20, 9),
        dueHasTime: true,
        created,
      })
    ).toBe(false);
  });

  it('keeps a Start Date, even after the due date', () => {
    expect(
      timelineDates({ start: at(23, 0), due: at(18, 0), created })
    ).toEqual({ start: at(23, 0), end: at(18, 0) });
    expect(startsAtDue({ start: at(23, 0), due: at(18, 0), created })).toBe(
      false
    );
  });
});

it('offers exactly one Start before Due when the selected controls already include Start', () => {
  const start = { propertyDefinitionId: SYSTEM_PROPERTY_IDS.START_DATE };
  const due = { propertyDefinitionId: SYSTEM_PROPERTY_IDS.DUE_DATE };
  const other = { propertyDefinitionId: 'other' };
  expect(withStartDateBeforeDue([start, other, due], start)).toEqual([
    other,
    start,
    due,
  ]);
  expect(withStartDateBeforeDue([other, start, due, start], start)).toEqual([
    other,
    start,
    due,
  ]);
  expect(withStartDateBeforeDue([other, due], start)).toEqual([
    other,
    start,
    due,
  ]);
  expect(withStartDateBeforeDue([other], start)).toEqual([other]);
});

describe('pickerTimeOptions', () => {
  afterEach(() => {
    setInterfaceLanguage('en');
  });

  // The picker isn't translated yet: German lengths ("2 Std.") beside its
  // English labels would mix two languages in one list.
  it("keeps due times' lengths English in another interface language", async () => {
    setInterfaceLanguage('de');
    await interfaceLanguageReady(10_000);
    expect(formatDuration(120)).toBe('2 Std.');

    const options = pickerTimeOptions(
      {
        start: new Date(2026, 10, 26, 14),
        due: new Date(2026, 10, 26, 16),
        timed: true,
      },
      'due',
      true
    );

    expect(options.find((option) => option.value === '16:00')?.detail).toBe(
      '2h'
    );
  });
});
