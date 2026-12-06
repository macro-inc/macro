import { formatLocalDate } from '@core/util/local-date';
import { afterEach, describe, expect, it } from 'vitest';
import { agendaWindow } from '../primitives/agenda-window';
import type { CalendarPeriodView, CalendarWeekStart } from '../types';
import {
  calendarMonthTarget,
  calendarPageRange,
  calendarTitleDate,
  phoneMonthRange,
} from './page-range';

function titleDay(
  date: Date,
  view: CalendarPeriodView,
  weekStartsOn: CalendarWeekStart,
  showWeekends: boolean
) {
  return calendarTitleDate(date, view, {
    weekStartsOn,
    showWeekends,
  }).toDateString();
}

describe('calendar title date', () => {
  it('names a week by the shown Monday when weekends are hidden and the week starts on a Sunday of the month before', () => {
    expect(titleDay(new Date(2025, 10, 30), 'timeGridWeek', 0, false)).toBe(
      new Date(2025, 11, 1).toDateString()
    );
  });

  it('names a week by the shown Friday when its hidden Saturday begins the next month', () => {
    expect(titleDay(new Date(2026, 7, 1), 'timeGridWeek', 0, false)).toBe(
      new Date(2026, 6, 31).toDateString()
    );
    expect(titleDay(new Date(2026, 7, 2), 'timeGridWeek', 1, false)).toBe(
      new Date(2026, 6, 31).toDateString()
    );
  });

  it('names Day and 3 days by the first shown day when they open on a hidden weekend', () => {
    expect(titleDay(new Date(2025, 10, 30), 'timeGridDay', 0, false)).toBe(
      new Date(2025, 11, 1).toDateString()
    );
    expect(titleDay(new Date(2025, 10, 29), 'timeGridThreeDay', 0, false)).toBe(
      new Date(2025, 11, 1).toDateString()
    );
  });

  it('keeps the shown date when it is visible, in Month, and in Agenda', () => {
    const sunday = new Date(2025, 10, 30);
    expect(titleDay(sunday, 'timeGridWeek', 0, true)).toBe(
      sunday.toDateString()
    );
    expect(titleDay(new Date(2026, 11, 2), 'timeGridWeek', 0, false)).toBe(
      new Date(2026, 11, 2).toDateString()
    );
    expect(titleDay(sunday, 'dayGridMonth', 0, false)).toBe(
      sunday.toDateString()
    );
    expect(titleDay(sunday, 'agenda', 0, false)).toBe(sunday.toDateString());
  });
});

describe('calendar month target', () => {
  const hidden = (weekStartsOn: CalendarWeekStart) => ({
    weekStartsOn,
    showWeekends: false,
  });

  it('steps a chosen month off a hidden weekend whose week shows only the month next to it', () => {
    expect(
      calendarMonthTarget(new Date(2026, 7, 1), 'timeGridWeek', hidden(0))
    ).toEqual(new Date(2026, 7, 3));
    expect(
      calendarMonthTarget(new Date(2026, 2, 1), 'timeGridWeek', hidden(1))
    ).toEqual(new Date(2026, 2, 2));
    expect(
      calendarMonthTarget(new Date(2026, 4, 31), 'timeGridWeek', hidden(0))
    ).toEqual(new Date(2026, 4, 29));
  });

  it('keeps a hidden weekend whose week still shows the chosen month', () => {
    const saturday = new Date(2026, 7, 8);
    expect(calendarMonthTarget(saturday, 'timeGridWeek', hidden(0))).toBe(
      saturday
    );
    const lastSaturday = new Date(2026, 1, 28);
    expect(calendarMonthTarget(lastSaturday, 'timeGridWeek', hidden(0))).toBe(
      lastSaturday
    );
  });

  it('keeps the day when weekends are shown, in Month, and in Agenda', () => {
    const saturday = new Date(2026, 7, 1);
    expect(
      calendarMonthTarget(saturday, 'timeGridWeek', {
        weekStartsOn: 0,
        showWeekends: true,
      })
    ).toBe(saturday);
    expect(calendarMonthTarget(saturday, 'dayGridMonth', hidden(0))).toBe(
      saturday
    );
    expect(calendarMonthTarget(saturday, 'agenda', hidden(0))).toBe(saturday);
  });
});

describe('local week boundaries', () => {
  const originalTimeZone = process.env.TZ;
  afterEach(() => {
    if (originalTimeZone === undefined) delete process.env.TZ;
    else process.env.TZ = originalTimeZone;
  });

  it.each([0, 1] as const)(
    'keeps week start %s at local midnight through DST',
    (weekStartsOn) => {
      process.env.TZ = 'America/Los_Angeles';
      for (const [date, start, end, hours] of [
        [
          new Date(2026, 11, 3),
          ['2026-11-29', '2026-11-30'],
          ['2026-12-06', '2026-12-07'],
          168,
        ],
        [
          new Date(2026, 2, 8),
          ['2026-03-08', '2026-03-02'],
          ['2026-03-15', '2026-03-09'],
          167,
        ],
        [
          new Date(2026, 10, 1),
          ['2026-11-01', '2026-10-26'],
          ['2026-11-08', '2026-11-02'],
          169,
        ],
      ] as const) {
        const range = calendarPageRange(date, 'timeGridWeek', {
          weekStartsOn,
          showWeekends: true,
          phone: false,
        });
        expect(formatLocalDate(range.start)).toBe(start[weekStartsOn]);
        expect(formatLocalDate(range.end)).toBe(end[weekStartsOn]);
        expect(range.start.getHours()).toBe(0);
        expect(range.end.getHours()).toBe(0);
        expect((range.end.getTime() - range.start.getTime()) / 3_600_000).toBe(
          hours
        );
        expect(agendaWindow(date, 0, weekStartsOn).start).toEqual(range.start);
        const month = calendarPageRange(date, 'dayGridMonth', {
          weekStartsOn,
          showWeekends: true,
          phone: false,
        });
        expect(phoneMonthRange(date, weekStartsOn).start).toEqual(month.start);
        expect(month.start.getDay()).toBe(weekStartsOn);
      }
    }
  );
});
