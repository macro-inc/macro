import { useCalendarView } from '@app/features/calendar/components/CalendarViewContext';
import {
  type CalendarNavigationContext,
  CalendarNavigationProvider,
} from '@app/features/calendar/context/calendar-navigation-context';
import { createAgendaNavigation } from '@app/features/calendar/primitives/create-agenda-navigation';
import type {
  CalendarPeriodView,
  CalendarWeekStart,
} from '@app/features/calendar/types';
import { type Accessor, createEffect, on, type ParentProps } from 'solid-js';
import { useCalendarFocus } from '../../calendar-focus-target';

export function createAgendaNavigationHost(options: {
  date: Date;
  weekStartsOn: Accessor<CalendarWeekStart>;
  focus: ReturnType<typeof useCalendarFocus>;
  onNavigate: () => void;
  onDateChange: (date: Date) => void;
  onViewChange: (period: CalendarPeriodView) => void;
}): CalendarNavigationContext {
  const navigation = createAgendaNavigation({
    initialDate: options.date,
    weekStartsOn: options.weekStartsOn,
    onNavigate: options.onNavigate,
    onDateChange: options.onDateChange,
    onViewChange: options.onViewChange,
  });
  // A wide locator only provides an initial date. Once the occurrence resolves,
  // bring its actual day into the mounted Agenda windows before selecting it.
  const target = () => {
    const occurrence = options.focus.pendingTarget();
    if (occurrence?.inPlace) return undefined;
    return occurrence ?? options.focus.pendingNavigationTarget();
  };
  createEffect(
    on(target, (target) => {
      if (target) navigation.navigateToDate(target.date);
    })
  );
  return navigation;
}

/** Supplies the same navigation capabilities as the grid, without a grid instance. */
export function AgendaNavigation(
  props: ParentProps<{
    date: Date;
    onDateChange: (date: Date) => void;
  }>
) {
  const view = useCalendarView();
  const focus = useCalendarFocus();
  const navigation = createAgendaNavigationHost({
    date: props.date,
    weekStartsOn: () => view.displaySettings.weekStartsOn,
    focus,
    onNavigate: view.closeEventDetails,
    onDateChange: (date) => props.onDateChange(date),
    onViewChange: view.setPeriodView,
  });
  return (
    <CalendarNavigationProvider value={navigation}>
      {props.children}
    </CalendarNavigationProvider>
  );
}
