import { describe, expect, it } from 'vitest';
import type { CalendarPeriodView, CalendarWeekStart } from '../types';
import { calendarMonthTarget, calendarTitleDate } from './page-range';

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
