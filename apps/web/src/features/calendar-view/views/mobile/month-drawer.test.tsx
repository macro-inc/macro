/**
 * @vitest-environment jsdom
 */

import {
  type CalendarNavigationContext,
  CalendarNavigationProvider,
} from '@app/features/calendar/context/calendar-navigation-context';
import type { CalendarPeriodView } from '@app/features/calendar/types';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { addDays, startOfWeek } from 'date-fns';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { MonthDrawer } from './month-drawer';

beforeEach(() => {
  vi.stubGlobal('scrollTo', vi.fn());
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

function renderDrawer(
  view: CalendarPeriodView,
  initialDate: Date,
  showWeekends = true
) {
  const [date, setDate] = createSignal(initialDate);
  const weekStart = () => startOfWeek(date());
  const navigation: CalendarNavigationContext = {
    periodView: () => view,
    activeDate: date,
    navigationDate: date,
    displayRange: () => ({ start: weekStart(), end: addDays(weekStart(), 7) }),
    weekRange: () =>
      view === 'timeGridWeek'
        ? { start: weekStart(), end: addDays(weekStart(), 7) }
        : undefined,
    visibleRange: () => undefined,
    gotoDate: setDate,
    navigateToDate: setDate,
    navigateToToday: vi.fn(),
    previousPeriod: () => setDate((current) => addDays(current, -7)),
    nextPeriod: () => setDate((current) => addDays(current, 7)),
    changeView: vi.fn(),
  };
  render(() => (
    <CalendarNavigationProvider value={navigation}>
      <MonthDrawer
        month={date()}
        pageOptions={{ weekStartsOn: 0, showWeekends }}
      />
    </CalendarNavigationProvider>
  ));
  return { navigation, date };
}

const trigger = () => screen.getByRole('button', { name: 'Choose month' });

describe('phone month title', () => {
  it('names the month of the shown date, not the first day of a week spanning two months', () => {
    const { navigation } = renderDrawer('timeGridWeek', new Date(2026, 11, 9));
    expect(trigger().textContent).toBe('December 2026');

    navigation.previousPeriod();
    expect(trigger().textContent).toBe('December 2026');
    navigation.previousPeriod();
    expect(trigger().textContent).toBe('November 2026');
    navigation.nextPeriod();
    expect(trigger().textContent).toBe('December 2026');
  });

  it('opens its wheel at the titled month', async () => {
    renderDrawer('timeGridWeek', new Date(2026, 11, 2));
    fireEvent.click(trigger());
    const month = await screen.findByRole('spinbutton', { name: 'Month' });
    expect(month.getAttribute('aria-valuetext')).toBe('December');
  });

  it('lands a chosen month whose 1st is a hidden Saturday on its first weekday', async () => {
    const { date } = renderDrawer('timeGridWeek', new Date(2026, 6, 1), false);
    fireEvent.click(trigger());
    const month = await screen.findByRole('spinbutton', { name: 'Month' });
    fireEvent.keyDown(month, { key: 'ArrowUp' });
    expect(month.getAttribute('aria-valuetext')).toBe('August');
    expect(date()).toEqual(new Date(2026, 7, 3));
  });
});
