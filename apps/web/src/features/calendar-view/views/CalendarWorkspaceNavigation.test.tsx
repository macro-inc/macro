/**
 * @vitest-environment jsdom
 */

import {
  CalendarPagerValueProvider,
  useCalendarPager,
} from '@app/features/calendar/components/CalendarPagerContext';
import { useCalendarNavigation } from '@app/features/calendar/context/calendar-navigation-context';
import type { CalendarPeriodView } from '@app/features/calendar/types';
import { cleanup, render, screen } from '@solidjs/testing-library';
import { createMemo, createSignal, onCleanup, onMount, Show } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { CalendarFocusContextProvider } from '../calendar-focus-target';
import {
  CalendarViewportProvider,
  type CalendarViewportSnapshot,
} from '../context/calendar-viewport-context';
import { CalendarWorkspaceNavigation } from './CalendarWorkspaceNavigation';

afterEach(() => {
  cleanup();
});

function mountWorkspace(
  initialPeriod: CalendarPeriodView,
  initialDate = new Date(2026, 11, 15),
  initialSnapshot?: CalendarViewportSnapshot
) {
  const [period, setPeriod] = createSignal<CalendarPeriodView>(initialPeriod);
  const onNavigate = vi.fn();
  let sidebarMounts = 0;
  let sidebarCleanups = 0;
  let gridMounts = 0;
  let agendaMounts = 0;
  let agendaDateEvaluations = 0;
  let navigation!: ReturnType<typeof useCalendarNavigation>;
  let pager: ReturnType<typeof useCalendarPager> | undefined;
  let capture: (() => CalendarViewportSnapshot) | undefined;
  let restoring = true;

  function SidebarProbe() {
    navigation = useCalendarNavigation();
    onMount(() => {
      sidebarMounts++;
    });
    onCleanup(() => {
      sidebarCleanups++;
    });
    return (
      <aside data-testid="sidebar-probe">
        <span data-testid="sidebar-period">{navigation.periodView()}</span>
        <span data-testid="sidebar-date">
          {navigation.navigationDate()?.toDateString() ?? ''}
        </span>
        <span data-testid="sidebar-week">
          {navigation.weekRange() ? 'week' : 'none'}
        </span>
      </aside>
    );
  }

  function GridProbe() {
    const activePager = useCalendarPager();
    pager = activePager;
    onMount(() => {
      gridMounts++;
    });
    onCleanup(() => {
      if (pager === activePager) pager = undefined;
    });
    return <div data-testid="grid-view">{activePager.periodView()}</div>;
  }

  function AgendaProbe() {
    const nav = useCalendarNavigation();
    const date = createMemo(() => {
      agendaDateEvaluations++;
      return nav.navigationDate()?.toDateString() ?? '';
    });
    onMount(() => {
      agendaMounts++;
    });
    return <div data-testid="agenda-view">{date()}</div>;
  }

  render(() => (
    <CalendarFocusContextProvider>
      <CalendarViewportProvider
        value={{
          get initial() {
            return restoring ? initialSnapshot : undefined;
          },
          register(read) {
            restoring = false;
            capture = read;
            return () => {
              if (capture === read) capture = undefined;
            };
          },
        }}
      >
        <CalendarWorkspaceNavigation
          periodView={period}
          initialDate={initialDate}
          showWeekends={() => true}
          weekStartsOn={() => 0}
          onNavigate={onNavigate}
          onViewChange={setPeriod}
        >
          {(active) => (
            <div>
              <SidebarProbe />
              <Show when={active.gridPager()} fallback={<AgendaProbe />}>
                {(activePager) => (
                  <CalendarPagerValueProvider value={activePager()}>
                    <GridProbe />
                  </CalendarPagerValueProvider>
                )}
              </Show>
            </div>
          )}
        </CalendarWorkspaceNavigation>
      </CalendarViewportProvider>
    </CalendarFocusContextProvider>
  ));

  return {
    period,
    setPeriod,
    onNavigate,
    navigation,
    sidebarMounts: () => sidebarMounts,
    sidebarCleanups: () => sidebarCleanups,
    gridMounts: () => gridMounts,
    agendaMounts: () => agendaMounts,
    agendaDateEvaluations: () => agendaDateEvaluations,
    pager: () => pager,
    capture: () => capture?.(),
  };
}

describe('CalendarWorkspaceNavigation', () => {
  it('keeps the workspace and sidebar mounted across Agenda and grid switches', () => {
    const harness = mountWorkspace('timeGridWeek', new Date(2026, 11, 15));
    const sidebarNode = screen.getByTestId('sidebar-probe');
    const capturedNext = harness.navigation.nextPeriod;
    const capturedChangeView = harness.navigation.changeView;

    expect(harness.sidebarMounts()).toBe(1);
    expect(harness.sidebarCleanups()).toBe(0);
    expect(harness.gridMounts()).toBe(1);
    expect(harness.agendaMounts()).toBe(0);
    expect(screen.getByTestId('sidebar-period').textContent).toBe(
      'timeGridWeek'
    );
    expect(screen.getByTestId('sidebar-week').textContent).toBe('week');
    const initialPager = harness.pager();
    expect(initialPager).toBeDefined();

    // Grid -> Grid keeps both the sidebar and the grid pager mounted.
    capturedChangeView('dayGridMonth');
    expect(screen.getByTestId('sidebar-probe')).toBe(sidebarNode);
    expect(harness.sidebarMounts()).toBe(1);
    expect(harness.gridMounts()).toBe(1);
    expect(harness.pager()).toBe(initialPager);
    expect(screen.getByTestId('sidebar-week').textContent).toBe('none');

    // Grid -> Agenda swaps only the view area and carries the current date.
    harness.navigation.gotoDate(new Date(2026, 11, 20));
    capturedChangeView('agenda');
    expect(screen.getByTestId('sidebar-probe')).toBe(sidebarNode);
    expect(harness.sidebarMounts()).toBe(1);
    expect(harness.sidebarCleanups()).toBe(0);
    expect(harness.agendaMounts()).toBe(1);
    expect(harness.pager()).toBeUndefined();
    expect(screen.getByTestId('sidebar-period').textContent).toBe('agenda');
    expect(screen.getByTestId('sidebar-week').textContent).toBe('week');
    expect(screen.getByTestId('agenda-view').textContent).toBe(
      new Date(2026, 11, 20).toDateString()
    );

    // Controls captured before the switch drive the newly active Agenda host.
    capturedNext();
    expect(screen.getByTestId('agenda-view').textContent).toBe(
      new Date(2026, 11, 27).toDateString()
    );

    // Agenda -> Grid swaps back to the grid without remounting the sidebar,
    // carrying Agenda's date and attaching the view-change trace.
    const agendaReadsBeforeLeave = harness.agendaDateEvaluations();
    capturedChangeView('timeGridDay');
    expect(harness.agendaDateEvaluations()).toBe(agendaReadsBeforeLeave);
    expect(screen.getByTestId('sidebar-probe')).toBe(sidebarNode);
    expect(harness.sidebarMounts()).toBe(1);
    expect(harness.sidebarCleanups()).toBe(0);
    expect(harness.gridMounts()).toBe(2);
    expect(screen.getByTestId('grid-view').textContent).toBe('timeGridDay');
    expect(screen.getByTestId('sidebar-date').textContent).toBe(
      new Date(2026, 11, 27).toDateString()
    );
    expect(harness.pager()?.viewTrace()).toBeDefined();

    // Controls captured before the switches still drive the new grid host.
    capturedNext();
    expect(screen.getByTestId('sidebar-date').textContent).toBe(
      new Date(2026, 11, 28).toDateString()
    );
  });

  it('starts on Agenda and preserves the carried date across route-driven switches', () => {
    const harness = mountWorkspace('agenda', new Date(2026, 11, 15));
    const sidebarNode = screen.getByTestId('sidebar-probe');

    expect(harness.sidebarMounts()).toBe(1);
    expect(harness.agendaMounts()).toBe(1);
    expect(harness.gridMounts()).toBe(0);

    harness.navigation.gotoDate(new Date(2027, 0, 5));
    // External route updates (such as Back/Forward) carry the date via cleanup.
    harness.setPeriod('timeGridWeek');
    expect(screen.getByTestId('sidebar-probe')).toBe(sidebarNode);
    expect(harness.sidebarMounts()).toBe(1);
    expect(harness.gridMounts()).toBe(1);
    expect(screen.getByTestId('sidebar-date').textContent).toBe(
      new Date(2027, 0, 5).toDateString()
    );

    harness.navigation.gotoDate(new Date(2027, 0, 12));
    harness.setPeriod('agenda');
    expect(screen.getByTestId('sidebar-probe')).toBe(sidebarNode);
    expect(harness.sidebarMounts()).toBe(1);
    expect(harness.agendaMounts()).toBe(2);
    expect(screen.getByTestId('agenda-view').textContent).toBe(
      new Date(2027, 0, 12).toDateString()
    );
  });

  it('carries the grid scroll position across a round trip through Agenda', () => {
    const harness = mountWorkspace('timeGridDay', new Date(2026, 11, 15), {
      date: new Date(2026, 11, 15).getTime(),
      gridScrollTop: 480,
    });

    expect(harness.pager()?.scrollTop()).toBe(480);

    harness.navigation.changeView('agenda');
    expect(harness.pager()).toBeUndefined();

    harness.navigation.changeView('timeGridWeek');
    expect(harness.pager()?.scrollTop()).toBe(480);
  });
});
