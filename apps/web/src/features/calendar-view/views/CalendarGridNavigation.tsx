import {
  type CalendarPagerContextValue,
  useCalendarPager,
} from '@app/features/calendar/components/CalendarPagerContext';
import {
  type CalendarNavigationContext,
  CalendarNavigationProvider,
} from '@app/features/calendar/context/calendar-navigation-context';
import { timeGridScroller } from '@app/features/calendar/utils/time-grid-scroller';
import { SnapPager } from '@ui/components/SnapPager/SnapPager';
import type { ParentProps } from 'solid-js';
import { createEffect, on, onCleanup } from 'solid-js';
import { useCalendarFocus } from '../calendar-focus-target';
import {
  type CalendarViewportContext,
  useCalendarViewport,
} from '../context/calendar-viewport-context';

export function createCalendarGridNavigation(options: {
  pager: CalendarPagerContextValue;
  viewport: CalendarViewportContext;
  focus: ReturnType<typeof useCalendarFocus>;
  onAgendaSelect: (date: Date | undefined) => void;
}): CalendarNavigationContext {
  createEffect(
    on(options.focus.pendingNavigationTarget, (target) => {
      if (target) options.pager.navigateToDate(target.date);
    })
  );
  onCleanup(
    options.viewport.register(() => ({
      date: options.pager.navigationDate().getTime(),
      gridScrollTop: timeGridScroller(options.pager.activePage()?.element())
        ?.scrollTop,
    }))
  );
  return {
    periodView: options.pager.periodView,
    activeDate: options.pager.activeDate,
    navigationDate: options.pager.navigationDate,
    displayRange: () => {
      const info = options.pager.activeDateInfo();
      return info ? { start: info.start, end: info.end } : undefined;
    },
    weekRange: () => {
      const info = options.pager.activeDateInfo();
      return info?.view.type === 'timeGridWeek'
        ? { start: info.start, end: info.end }
        : undefined;
    },
    visibleRange: () => {
      const range = options.pager.visibleRange();
      return range
        ? { start: new Date(range.start), end: new Date(range.end) }
        : undefined;
    },
    gotoDate: options.pager.gotoDate,
    navigateToDate: options.pager.navigateToDate,
    navigateToToday: options.pager.navigateToToday,
    previousPeriod: options.pager.previousPeriod,
    nextPeriod: options.pager.nextPeriod,
    changeView: (period) => {
      if (period === 'agenda') {
        options.onAgendaSelect(options.pager.navigationDate());
        return;
      }
      options.pager.changeView(period);
    },
  };
}

/** Adapts the grid pager to workspace navigation without exposing its renderer. */
export function CalendarGridNavigation(
  props: ParentProps<{
    onAgendaSelect: (date: Date | undefined) => void;
  }>
) {
  const calendarPager = useCalendarPager();
  const viewport = useCalendarViewport();
  const focus = useCalendarFocus();
  const navigation = createCalendarGridNavigation({
    pager: calendarPager,
    viewport,
    focus,
    onAgendaSelect: (date) => props.onAgendaSelect(date),
  });

  return (
    <CalendarNavigationProvider value={navigation}>
      <SnapPager.Root controller={calendarPager.pager}>
        {props.children}
      </SnapPager.Root>
    </CalendarNavigationProvider>
  );
}
