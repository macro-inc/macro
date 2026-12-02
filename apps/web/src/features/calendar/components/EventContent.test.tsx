/**
 * @vitest-environment jsdom
 */

import 'fake-indexeddb/auto';
import type {
  CalendarEvent,
  CalendarGridPeriodView,
  CalendarPeriodView,
} from '@app/features/calendar/types';
import { CalendarFocusContextProvider } from '@app/features/calendar-view/calendar-focus-target';
import { Page } from '@app/features/calendar-view/components/Page';
import { CalendarViewportProvider } from '@app/features/calendar-view/context/calendar-viewport-context';
import {
  layoutPhoneMonthWeek,
  phoneMonthBarCapacity,
} from '@app/features/calendar-view/core/phone-month-layout';
import { CalendarGridNavigation } from '@app/features/calendar-view/views/CalendarGridNavigation';
import { useHotKeyRoot } from '@core/hotkey/hotkeys';
import { setActiveScope, setPressedKeys } from '@core/hotkey/state';
import { Calendar } from '@fullcalendar/core';
import { cleanup, render, screen } from '@solidjs/testing-library';
import { createSignal, For, onCleanup, onMount, Show } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useCalendarHotkeys } from '../hooks/use-calendar-hotkeys';
import { attachCalendarMacroCall } from '../utils/macro-call-link';
import {
  CalendarPagerContextProvider,
  useCalendarPager,
} from './CalendarPagerContext';
import { EventContent } from './EventContent';

vi.mock('@core/context/user', () => ({ useUserId: () => () => 'viewer' }));
vi.mock('@queries/calendar/occurrences', () => ({
  useCalendarOccurrencesQuery: () => ({}),
  createCalendarOccurrenceQueryRange: (start: Date, end: Date) => ({
    start: start.toISOString(),
    end: end.toISOString(),
    startDate: start.toISOString().slice(0, 10),
    endDate: end.toISOString().slice(0, 10),
  }),
}));
const workspace = vi.hoisted(() => ({
  mobile: false,
  period: (): CalendarPeriodView => 'dayGridMonth',
}));
vi.mock('@core/mobile/isMobile', () => ({ isMobile: () => workspace.mobile }));
vi.mock('@app/features/calendar/components/CalendarViewContext', () => ({
  useCalendarView: () => ({
    displaySettings: {
      get periodView() {
        return workspace.period();
      },
      showWeekends: true,
      weekStartsOn: 1,
      timeFormat: '24-hour',
    },
    hiddenSourceIds: () => new Set<string>(),
    teamOooMemberIds: () => new Set<string>(),
    sourceById: () => new Map(),
    sourcesReady: () => true,
    selectedEvent: () => undefined,
    closeEventDetails: () => {},
    selectEvent: () => {},
    reanchorSelectedEvent: () => {},
    refreshSelectedEventFromPage: () => {},
  }),
}));
vi.mock('@queries/calendar/calendars', () => ({
  useVisibleCalendarsQuery: () => ({ isSuccess: true, data: [] }),
}));
vi.mock('@queries/calendar/mutations', () => ({
  useUpdateCalendarEventMutation: () => ({ isPending: false }),
  isGuestEditRefused: () => false,
}));
vi.mock('@app/features/calendar/hooks/use-team-ooo', () => ({
  useTeamOooEvents: () => ({
    events: () => [],
    eventsById: () => new Map(),
    isPending: () => false,
    isError: () => false,
  }),
}));
vi.mock(
  '@app/features/calendar-view/components/use-open-event-composer',
  () => ({ useOpenEventComposer: () => () => undefined })
);

const CALL_URL =
  'https://macro.com/app/meet/join/8m8mGwzHqxzYjeIN5-nJRquRbzyTEhGF';

beforeEach(() =>
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  )
);
afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

function event(overrides: Partial<CalendarEvent> = {}): CalendarEvent {
  return {
    id: '["event-1","2026-10-22T14:00:00Z"]',
    eventId: 'event-1',
    occurrenceKey: '2026-10-22T14:00:00Z',
    isCancelled: false,
    isReadOnly: false,
    guestPolicy: {
      canModify: false,
      canInviteOthers: true,
      canSeeOtherGuests: true,
    },
    viewerCan: {
      editDetails: false,
      inviteGuests: false,
      removeGuests: false,
      setGuestPolicy: false,
      rsvp: true,
      organize: false,
    },
    attendees: [],
    recurrenceLines: [],
    sourceCalendarIds: ['calendar-1'],
    calendarId: 'calendar-1',
    title: 'Planning',
    start: '2026-10-22T14:00:00Z',
    end: '2026-10-22T15:00:00Z',
    allDay: false,
    calendar: { id: 'calendar-1', name: 'Calendar', color: 'orange' },
    visibleCalendars: [],
    ...overrides,
  };
}

/** A Macro call as the editor saves it, next to whatever location was typed. */
function macroCallEvent(typedLocation: string) {
  return event(
    attachCalendarMacroCall(
      { description: '<p>Agenda</p>', location: typedLocation },
      CALL_URL
    )
  );
}

function renderDayChip(calendarEvent: CalendarEvent) {
  const renderProps = {
    event: { allDay: false },
    view: { type: 'timeGridDay' },
    timeText: '',
  };
  return render(() => (
    <EventContent
      event={calendarEvent}
      renderProps={renderProps}
      isSelected={false}
      timeFormat="12-hour"
    />
  ));
}

describe('the location on a day view event chip', () => {
  it('leaves out a Macro call link saved as the only location', () => {
    const { container } = renderDayChip(macroCallEvent(''));

    expect(screen.getByText('Planning')).toBeTruthy();
    expect(container.textContent).not.toContain('/meet/');
  });

  it('shows the location typed next to a Macro call', () => {
    const { container } = renderDayChip(macroCallEvent('Room 4B'));

    expect(screen.getByText('Room 4B')).toBeTruthy();
    expect(container.textContent).not.toContain('/meet/');
  });

  it('shows a provider meeting link or a place as written', () => {
    for (const location of [
      'https://meet.google.com/abc-defg-hij',
      'https://zoom.us/j/123456789',
      'Conference room 4B, third floor',
    ]) {
      renderDayChip(event({ location }));

      expect(screen.getByText(location)).toBeTruthy();
      cleanup();
    }
  });
});

describe('phone Month row density', () => {
  it('fits one more complete row at five and six week heights', () => {
    expect(phoneMonthBarCapacity(500, 5)).toBe(3);
    expect(phoneMonthBarCapacity(600, 6)).toBe(3);
    expect(phoneMonthBarCapacity(800, 6)).toBe(4);
  });

  it('keeps per-day overflow independent of a busy neighboring day', () => {
    const shared = event({
      id: 'shared',
      allDay: true,
      start: '2026-11-02',
      end: '2026-11-04',
    });
    const monday = new Date(2026, 10, 2);
    const tuesday = new Date(2026, 10, 3);
    const capacity = phoneMonthBarCapacity(500, 5);
    const layout = layoutPhoneMonthWeek(
      [
        {
          date: monday,
          events: [
            shared,
            ...Array.from({ length: 3 }, (_, index) =>
              event({
                id: `monday-${index}`,
                allDay: true,
                start: '2026-11-02',
                end: '2026-11-03',
              })
            ),
          ],
        },
        {
          date: tuesday,
          events: [
            shared,
            event({
              id: 'tuesday',
              allDay: true,
              start: '2026-11-03',
              end: '2026-11-04',
            }),
          ],
        },
      ],
      capacity
    );

    expect(layout.hidden).toEqual([2, 0]);
    expect(
      layout.bars
        .filter((bar) => bar.startColumn === 1)
        .map((bar) => bar.event.id)
    ).toContain('tuesday');
  });
});

describe('persistent calendar event rendering', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => {
    workspace.mobile = false;
  });

  it.each([false, true])(
    'switches every view without duplicate visible headers or reentrant view updates (phone=%s)',
    async (phone) => {
      const warnings = vi
        .spyOn(console, 'warn')
        .mockImplementation((...args) => {
          if (
            args.some(
              (value) =>
                typeof value === 'string' &&
                value.includes('outside a `createRoot`')
            )
          )
            throw new Error('Orphan computation');
        });
      workspace.mobile = phone;
      const [period, setPeriod] =
        createSignal<CalendarPeriodView>('dayGridMonth');
      workspace.period = period;
      const gridView = () => {
        const view = period();
        return view === 'agenda' ? undefined : view;
      };
      let pager!: ReturnType<typeof useCalendarPager>;
      let viewport!: HTMLDivElement;
      function Pages() {
        pager = useCalendarPager();
        setActiveScope('global');
        setPressedKeys(new Set<string>());
        useHotKeyRoot();
        useCalendarHotkeys({
          scopeId: 'global',
          nextPeriod: pager.nextPeriod,
          previousPeriod: pager.previousPeriod,
          navigateToToday: pager.navigateToToday,
          changeView: (view) => {
            if (view === 'agenda') setPeriod(view);
            else pager.changeView(view);
          },
          goToDate: () => {},
        });
        onMount(() => {
          Object.defineProperty(viewport, 'clientWidth', {
            value: 100,
            configurable: true,
          });
          viewport.getBoundingClientRect = () => new DOMRect(0, 0, 100, 800);
          onCleanup(pager.pager.attachViewport(viewport));
        });
        return (
          <div
            ref={viewport}
            class="calendar-view-content"
            style={{ width: phone ? '390px' : '1280px', height: '800px' }}
          >
            <For each={pager.pager.pages()}>
              {(page) => (
                <div
                  data-grid-slot={page.key}
                  style={{
                    visibility: pager.isActive(page.key) ? undefined : 'hidden',
                  }}
                >
                  <Page
                    id={page.key}
                    initialDate={pager.initialDateFor(page.key)}
                    useNarrowDayHeaders={phone}
                  />
                </div>
              )}
            </For>
          </div>
        );
      }
      const { container } = render(() => (
        <CalendarFocusContextProvider>
          <CalendarViewportProvider
            value={{ initial: undefined, register: () => () => {} }}
          >
            <Show when={gridView()} fallback={<div data-agenda-frame="" />}>
              {(view) => (
                <CalendarPagerContextProvider
                  initialView={view()}
                  initialDate={new Date(2026, 10, 2)}
                  showWeekends={() => true}
                  weekStartsOn={() => 1}
                  onNavigate={() => {}}
                  onViewChange={setPeriod}
                >
                  <CalendarGridNavigation
                    onAgendaSelect={() => setPeriod('agenda')}
                  >
                    <Pages />
                  </CalendarGridNavigation>
                </CalendarPagerContextProvider>
              )}
            </Show>
          </CalendarViewportProvider>
        </CalendarFocusContextProvider>
      ));
      expect(container.querySelectorAll('[data-grid-slot] .fc')).toHaveLength(
        phone ? 0 : 7
      );
      await vi.advanceTimersByTimeAsync(20);
      const month = pager.activePage()?.api();
      setPeriod('timeGridWeek');
      await vi.advanceTimersByTimeAsync(20);
      const headers = Array.from(
        container.querySelectorAll<HTMLElement>('.fc-col-header-cell')
      ).filter((header) => getComputedStyle(header).visibility !== 'hidden');
      expect(headers).toHaveLength(7);
      expect(container.querySelectorAll('.fc')).toHaveLength(7);
      expect(pager.activePage()?.api()?.view.type).toBe('timeGridWeek');
      expect(pager.activePage()?.api() === month).toBe(false);
      const hosts = Array.from(
        container.querySelectorAll('.calendar-view-host')
      );
      const resetOptions = vi.spyOn(Calendar.prototype, 'resetOptions');
      resetOptions.mockClear();
      pager.nextPeriod();
      await vi.advanceTimersByTimeAsync(20);
      expect(resetOptions).not.toHaveBeenCalled();
      resetOptions.mockRestore();
      expect(
        Array.from(container.querySelectorAll('.calendar-view-host'))
      ).toEqual(hosts);
      const gridViews: CalendarGridPeriodView[] = [
        'dayGridMonth',
        'timeGridWeek',
        'timeGridDay',
        'timeGridThreeDay',
      ];
      const views: CalendarPeriodView[] = [...gridViews, 'agenda'];
      for (const from of views) {
        for (const to of views) {
          if (period() === 'agenda' || from === 'agenda') setPeriod(from);
          else pager.changeView(from);
          await vi.advanceTimersByTimeAsync(20);
          if (period() === 'agenda' || to === 'agenda') setPeriod(to);
          else pager.changeView(to);
          await vi.advanceTimersByTimeAsync(20);
          if (to === 'agenda') {
            expect(container.querySelectorAll('.fc')).toHaveLength(0);
            expect(
              container.querySelectorAll('[data-agenda-frame]')
            ).toHaveLength(1);
            continue;
          }
          const assertGrids = () => {
            if (phone && to === 'dayGridMonth') {
              expect(container.querySelectorAll('.fc')).toHaveLength(0);
              expect(
                Array.from(
                  container.querySelectorAll('.phone-month-weekdays')
                ).filter(
                  (element) => getComputedStyle(element).visibility !== 'hidden'
                )
              ).toHaveLength(1);
            } else {
              expect(container.querySelectorAll('.fc')).toHaveLength(7);
              expect(pager.activePage()?.api()?.view.type).toBe(to);
              for (const slot of container.querySelectorAll(
                '[data-grid-slot]'
              )) {
                expect(slot.querySelectorAll('.fc')).toHaveLength(1);
                expect(slot.querySelectorAll('.fc-col-header')).toHaveLength(1);
                expect(slot.querySelectorAll('.fc-scrollgrid')).toHaveLength(1);
                if (to !== 'dayGridMonth') {
                  expect(
                    slot.querySelectorAll('.fc-timegrid-slots')
                  ).toHaveLength(1);
                  expect(
                    slot.querySelectorAll('.fc-timegrid-cols')
                  ).toHaveLength(1);
                  expect(
                    slot.querySelectorAll('.fc-daygrid-body')
                  ).toHaveLength(1);
                  const labels = Array.from(
                    slot.querySelectorAll('.fc-timegrid-slot-label-cushion'),
                    (label) => label.textContent
                  );
                  expect(labels.length).toBeGreaterThan(0);
                  expect(new Set(labels).size).toBe(labels.length);
                }
              }
            }
          };
          assertGrids();
          const hosts = Array.from(
            container.querySelectorAll('.calendar-view-host')
          );
          pager.nextPeriod();
          await vi.advanceTimersByTimeAsync(20);
          pager.previousPeriod();
          pager.navigateToToday();
          pager.updateSize();
          await vi.advanceTimersByTimeAsync(20);
          assertGrids();
          for (const key of ['j', 'k']) {
            document.dispatchEvent(
              new KeyboardEvent('keydown', { key, bubbles: true })
            );
            document.dispatchEvent(
              new KeyboardEvent('keyup', { key, bubbles: true })
            );
            await vi.advanceTimersByTimeAsync(20);
            assertGrids();
          }
          viewport.dispatchEvent(new WheelEvent('wheel', { deltaX: 40 }));
          viewport.scrollLeft += 160;
          viewport.dispatchEvent(new Event('scroll'));
          await vi.advanceTimersByTimeAsync(400);
          assertGrids();
          viewport.dispatchEvent(new TouchEvent('touchstart'));
          viewport.scrollLeft += 1000;
          viewport.dispatchEvent(new Event('scroll'));
          viewport.dispatchEvent(new TouchEvent('touchend'));
          await vi.advanceTimersByTimeAsync(400);
          assertGrids();
          expect(
            Array.from(container.querySelectorAll('.calendar-view-host'))
          ).toEqual(hosts);
        }
      }
      expect(
        warnings.mock.calls.some((args) =>
          args.some(
            (value) =>
              typeof value === 'string' &&
              value.includes('outside a `createRoot`')
          )
        )
      ).toBe(false);
    },
    60000
  );
});
