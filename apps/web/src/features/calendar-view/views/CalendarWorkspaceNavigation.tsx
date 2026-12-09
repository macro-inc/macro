import {
  type CalendarPagerContextValue,
  createCalendarPagerContext,
} from '@app/features/calendar/components/CalendarPagerContext';
import {
  type CalendarNavigationContext,
  CalendarNavigationProvider,
} from '@app/features/calendar/context/calendar-navigation-context';
import type {
  CalendarGridPeriodView,
  CalendarPeriodView,
  CalendarWeekStart,
} from '@app/features/calendar/types';
import { timeGridScroller } from '@app/features/calendar/utils/time-grid-scroller';
import { beginInteraction } from '@app/observability/flow';
import type { TraceContext } from '@macro-inc/observability';
import {
  type Accessor,
  createMemo,
  type JSX,
  onCleanup,
  untrack,
} from 'solid-js';
import { useCalendarFocus } from '../calendar-focus-target';
import { useCalendarViewport } from '../context/calendar-viewport-context';
import { createAgendaNavigationHost } from './agenda/AgendaNavigation';
import { createCalendarGridNavigation } from './CalendarGridNavigation';

type WorkspaceNavigationHost =
  | { kind: 'agenda'; navigation: CalendarNavigationContext }
  | {
      kind: 'grid';
      navigation: CalendarNavigationContext;
      pager: CalendarPagerContextValue;
    };

export interface CalendarWorkspaceNavigationProps {
  periodView: Accessor<CalendarPeriodView>;
  initialDate: Date;
  onDateCarry?: (date: Date) => void;
  showWeekends: Accessor<boolean>;
  weekStartsOn: Accessor<CalendarWeekStart>;
  onNavigate: () => void;
  onViewChange: (view: CalendarPeriodView) => void;
  children: (active: {
    agenda: Accessor<boolean>;
    gridPager: Accessor<CalendarPagerContextValue | undefined>;
  }) => JSX.Element;
}

/**
 * Keeps one CalendarNavigationProvider mounted across Agenda and grid switches
 * so the workspace shell and sidebar never remount when only the view area swaps.
 */
export function CalendarWorkspaceNavigation(
  props: CalendarWorkspaceNavigationProps
) {
  const viewport = useCalendarViewport();
  const focus = useCalendarFocus();

  let carriedDate = props.initialDate;
  let carriedGridScrollTop: number | undefined;
  let pendingViewTrace:
    | { view: CalendarGridPeriodView; trace: TraceContext }
    | undefined;

  const carryDate = (next: Date) => {
    carriedDate = next;
    props.onDateCarry?.(next);
  };

  const isAgenda = createMemo(() => props.periodView() === 'agenda');
  // Retain the last grid period while leaving for Agenda so disposing grid
  // computations never observe `'agenda'` as a grid view.
  const gridView = createMemo<CalendarGridPeriodView | undefined>(
    (previous) => {
      const period = props.periodView();
      return period === 'agenda' ? previous : period;
    }
  );

  const openAgenda = (currentDate: Date | undefined) => {
    const from = untrack(gridView);
    const interaction = beginInteraction('calendar.view', {
      attributes: {
        'calendar.view.from': from ?? 'agenda',
        'calendar.view.to': 'agenda',
      },
    });
    try {
      if (currentDate) carryDate(currentDate);
      props.onNavigate();
      props.onViewChange('agenda');
    } finally {
      interaction.end();
    }
  };

  const leaveAgenda = (period: CalendarPeriodView) => {
    if (period === 'agenda') return;
    const interaction = beginInteraction('calendar.view', {
      attributes: {
        'calendar.view.from': 'agenda',
        'calendar.view.to': period,
      },
    });
    try {
      pendingViewTrace = { view: period, trace: interaction.span };
      props.onViewChange(period);
    } finally {
      interaction.end();
    }
  };

  const host = createMemo<WorkspaceNavigationHost>(() => {
    const agenda = isAgenda();
    return untrack(() => {
      if (agenda) {
        const navigation = createAgendaNavigationHost({
          date: carriedDate,
          weekStartsOn: props.weekStartsOn,
          focus,
          onNavigate: props.onNavigate,
          onDateChange: carryDate,
          onViewChange: leaveAgenda,
        });
        onCleanup(() => {
          const current = navigation.navigationDate();
          if (current) carryDate(current);
        });
        return { kind: 'agenda', navigation };
      }

      const viewTrace = pendingViewTrace;
      pendingViewTrace = undefined;
      const pager = createCalendarPagerContext({
        get initialView() {
          const view = gridView();
          if (!view) throw new Error('Grid view is required outside Agenda');
          return view;
        },
        initialDate: carriedDate,
        initialScrollTop:
          carriedGridScrollTop ?? viewport.initial?.gridScrollTop,
        initialViewTrace: viewTrace,
        showWeekends: props.showWeekends,
        weekStartsOn: props.weekStartsOn,
        onNavigate: props.onNavigate,
        onViewChange: props.onViewChange,
      });
      const navigation = createCalendarGridNavigation({
        pager,
        viewport,
        focus,
        onAgendaSelect: openAgenda,
      });
      onCleanup(() => {
        carryDate(pager.navigationDate());
        const scroller = timeGridScroller(pager.activePage()?.element());
        const liveScrollTop =
          scroller && scroller.clientHeight > 0 && scroller.scrollHeight > 0
            ? scroller.scrollTop
            : undefined;
        carriedGridScrollTop = liveScrollTop ?? pager.scrollTop();
      });
      return { kind: 'grid', navigation, pager };
    });
  });

  const gridPager = createMemo(() => {
    const current = host();
    return current.kind === 'grid' ? current.pager : undefined;
  });

  const navigation: CalendarNavigationContext = {
    periodView: () => host().navigation.periodView(),
    activeDate: () => host().navigation.activeDate(),
    navigationDate: () => host().navigation.navigationDate(),
    displayRange: () => host().navigation.displayRange(),
    weekRange: () => host().navigation.weekRange(),
    visibleRange: () => host().navigation.visibleRange(),
    gotoDate: (date) => host().navigation.gotoDate(date),
    navigateToDate: (date) => host().navigation.navigateToDate(date),
    navigateToToday: () => host().navigation.navigateToToday(),
    previousPeriod: () => host().navigation.previousPeriod(),
    nextPeriod: () => host().navigation.nextPeriod(),
    changeView: (period) => host().navigation.changeView(period),
  };

  return (
    <CalendarNavigationProvider value={navigation}>
      {props.children({ agenda: isAgenda, gridPager })}
    </CalendarNavigationProvider>
  );
}
