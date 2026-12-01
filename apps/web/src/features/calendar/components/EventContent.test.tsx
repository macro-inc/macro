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
import { Calendar } from '@fullcalendar/core';
import { cleanup, render, screen } from '@solidjs/testing-library';
import { createSignal, For, onCleanup, Show } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  clipLightDayBars,
  lightCalendarEvents,
  lightDayBars,
  lightGridDays,
  lightMonthRows,
  lightTimeBlocks,
} from '../core/light-grid';
import { calendarPageDateInfo } from '../core/page-range';
import { useCalendarOccurrenceData } from '../hooks/use-calendar-occurrence-data';
import { attachCalendarMacroCall } from '../utils/macro-call-link';
import {
  CalendarPagerContextProvider,
  useCalendarPager,
} from './CalendarPagerContext';
import { EventContent } from './EventContent';
import { LightCalendarGrid } from './LightCalendarGrid';
import { SharedCalendarGrid } from './SharedCalendarGrid';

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

describe('lightweight calendar event geometry', () => {
  it('matches overlapping column expansion without changing the event model', () => {
    const source = event({
      start: '2026-11-02T09:00:00',
      end: '2026-11-02T10:00:00',
    });
    const later = event({
      id: 'second',
      start: '2026-11-02T09:30:00',
      end: '2026-11-02T10:30:00',
    });
    const blocks = lightTimeBlocks(
      lightCalendarEvents([source, later]),
      new Date(2026, 10, 2),
      64
    );
    expect(
      blocks.map(({ top, bottom, near, far }) => ({ top, bottom, near, far }))
    ).toEqual([
      { top: 576, bottom: 640, near: 0, far: 1 },
      { top: 608, bottom: 672, near: 0.5, far: 1 },
    ]);
    expect(blocks[0].event).toBe(source);
  });

  it('keeps point events visible and uses exclusive midnight for multi-day events', () => {
    const point = event({
      start: '2026-11-02T09:00:00',
      end: '2026-11-02T09:00:00',
    });
    const midnight = event({
      id: 'midnight',
      start: '2026-11-02T23:00:00',
      end: '2026-11-03T00:00:00',
    });
    const multi = event({
      id: 'multi',
      start: '2026-11-02T23:00:00',
      end: '2026-11-03T01:00:00',
    });
    const mapped = lightCalendarEvents([point, midnight, multi]);
    expect(mapped.find(({ event }) => event.id === 'multi')?.allDay).toBe(true);
    expect(mapped.find(({ event }) => event.id === 'midnight')?.allDay).toBe(
      false
    );
    const blocks = lightTimeBlocks(mapped, new Date(2026, 10, 2), 64);
    const instant = blocks.find(({ event }) => event === point);
    expect(instant && instant.bottom - instant.top).toBe(15);
    expect(blocks.find(({ event }) => event === midnight)?.bottom).toBe(1536);
  });

  it('packs all-day spans across hidden weekends and retains overflow lanes', () => {
    const days = lightGridDays(
      new Date(2026, 10, 2),
      new Date(2026, 10, 9),
      false
    );
    expect(days.map((date) => date.getDay())).toEqual([1, 2, 3, 4, 5]);
    const events = [0, 1, 2].map((index) =>
      event({
        id: String(index),
        allDay: true,
        start: '2026-11-02',
        end: '2026-11-09',
      })
    );
    const bars = lightDayBars(lightCalendarEvents(events), days);
    expect(bars.map(({ start, end, lane }) => ({ start, end, lane }))).toEqual([
      { start: 0, end: 5, lane: 0 },
      { start: 0, end: 5, lane: 1 },
      { start: 0, end: 5, lane: 2 },
    ]);
    const clipped = clipLightDayBars(bars, days.length, 2);
    expect(
      clipped.bars.map(({ start, end, lane }) => ({ start, end, lane }))
    ).toEqual([{ start: 0, end: 5, lane: 0 }]);
    expect(clipped.hidden).toEqual([2, 2, 2, 2, 2]);
  });
  it('fits short Month rows and reserves space for overflow without clipping', () => {
    const days = lightGridDays(
      new Date(2026, 10, 2),
      new Date(2026, 10, 3),
      true
    );
    const bars = lightDayBars(
      lightCalendarEvents(
        [0, 1, 2].map((index) =>
          event({
            id: String(index),
            allDay: true,
            start: '2026-11-02',
            end: '2026-11-03',
          })
        )
      ),
      days,
      true
    );
    const full = lightMonthRows(bars, 1, 64);
    expect(full.bars).toHaveLength(3);
    expect(full.bars.map((bar) => bar.top)).toEqual([0, 21, 42]);
    const capped = lightMonthRows(bars, 1, 45);
    expect(capped.bars).toHaveLength(1);
    expect(capped.hidden).toEqual([2]);
    expect(capped.overflowTops).toEqual([21]);
  });
  it('does not reserve overflow space on a day whose events all fit', () => {
    const days = lightGridDays(
      new Date(2026, 10, 2),
      new Date(2026, 10, 4),
      true
    );
    const bars = lightDayBars(
      lightCalendarEvents([
        ...[0, 1, 2].map((index) =>
          event({
            id: `monday-${index}`,
            allDay: true,
            start: '2026-11-02',
            end: '2026-11-03',
          })
        ),
        ...[0, 1].map((index) =>
          event({
            id: `tuesday-${index}`,
            allDay: true,
            start: '2026-11-03',
            end: '2026-11-04',
          })
        ),
      ]),
      days,
      true
    );
    const rows = lightMonthRows(bars, 2, 45);
    expect(rows.hidden).toEqual([2, 0]);
    expect(rows.bars.filter((bar) => bar.start === 1)).toHaveLength(2);
  });
  it('keeps a continuous all-day span on its packed lane when the preceding lane ends', () => {
    const days = lightGridDays(
      new Date(2026, 10, 2),
      new Date(2026, 10, 4),
      true
    );
    const bars = lightDayBars(
      lightCalendarEvents([
        event({
          id: 'earlier',
          allDay: true,
          start: '2026-11-01',
          end: '2026-11-03',
        }),
        event({
          id: 'continuing',
          allDay: true,
          start: '2026-11-02',
          end: '2026-11-04',
        }),
      ]),
      days
    );
    const clipped = clipLightDayBars(bars, 2, 2);
    expect(
      clipped.bars
        .filter((bar) => bar.item.event.id === 'continuing')
        .map(({ start, end, lane }) => ({ start, end, lane }))
    ).toEqual([{ start: 0, end: 2, lane: 1 }]);
    expect(clipped.hidden).toEqual([0, 0]);
  });

  it('compacts overflow survivors above the more-link row when lower lanes are empty', () => {
    const days = lightGridDays(
      new Date(2026, 10, 2),
      new Date(2026, 10, 3),
      true
    );
    const bars = lightDayBars(
      lightCalendarEvents(
        [0, 1, 2].map((id) =>
          event({
            id: String(id),
            allDay: true,
            start: '2026-11-02',
            end: '2026-11-03',
          })
        )
      ),
      days
    ).map((bar) => ({ ...bar, lane: bar.lane + 1 }));
    const clipped = clipLightDayBars(bars, 1, 2);
    expect(clipped.bars.map((bar) => bar.lane)).toEqual([0]);
    expect(clipped.hidden).toEqual([2]);
  });
});

describe('query-free calendar projection updates', () => {
  it('reuses date cells and event nodes while a slot changes dates', () => {
    const [state, setState] = createSignal({
      date: new Date(2026, 10, 2),
      event: event({
        start: '2026-11-02T09:00:00',
        end: '2026-11-02T10:00:00',
      }),
    });
    const { container } = render(() => (
      <LightCalendarGrid
        date={state().date}
        now={new Date(2026, 10, 1)}
        dateInfo={calendarPageDateInfo(state().date, 'timeGridDay', {
          weekStartsOn: 0,
          showWeekends: true,
          phone: false,
        })}
        events={[state().event]}
        settings={{
          initialView: 'timeGridDay',
          showWeekends: true,
          weekStartsOn: 0,
          timeFormat: '24-hour',
          useNarrowDayHeaders: false,
          useNarrowEventContent: false,
        }}
      />
    ));
    const cell = container.querySelector('.fc-timegrid-col');
    const title = container.querySelector('.calendar-event-title');
    setState({
      date: new Date(2026, 10, 3),
      event: event({
        start: '2026-11-03T09:00:00',
        end: '2026-11-03T10:00:00',
      }),
    });
    expect(container.querySelector('.fc-timegrid-col')).toBe(cell);
    expect(container.querySelector('.calendar-event-title')).toBe(title);
    expect(cell?.getAttribute('data-date')).toBe('2026-11-03');
  });

  it('advances the today marker and current-time line from the shared clock', () => {
    const [now, setNow] = createSignal(new Date(2026, 10, 2, 23, 59));
    const date = new Date(2026, 10, 1);
    const { container } = render(() => (
      <LightCalendarGrid
        date={date}
        now={now()}
        dateInfo={calendarPageDateInfo(date, 'timeGridWeek', {
          weekStartsOn: 0,
          showWeekends: true,
          phone: false,
        })}
        events={[]}
        settings={{
          initialView: 'timeGridWeek',
          showWeekends: true,
          weekStartsOn: 0,
          timeFormat: '24-hour',
          useNarrowDayHeaders: false,
          useNarrowEventContent: false,
        }}
      />
    ));
    expect(
      container.querySelector('.fc-day-today .calendar-day-header-date')
        ?.textContent
    ).toBe('2');
    setNow(new Date(2026, 10, 3, 0, 1));
    expect(
      container.querySelector('.fc-day-today .calendar-day-header-date')
        ?.textContent
    ).toBe('3');
    expect(
      container.querySelector<HTMLElement>('.calendar-light-now')?.style.top
    ).toBe(`${64 / 60}px`);
  });

  it('keeps the unsaved draft visible in the noninteractive projection', () => {
    const date = new Date(2026, 10, 2);
    const { container } = render(() => (
      <LightCalendarGrid
        date={date}
        now={date}
        dateInfo={calendarPageDateInfo(date, 'timeGridDay', {
          weekStartsOn: 0,
          showWeekends: true,
          phone: false,
        })}
        events={[]}
        settings={{
          initialView: 'timeGridDay',
          showWeekends: true,
          weekStartsOn: 0,
          timeFormat: '24-hour',
          useNarrowDayHeaders: false,
          useNarrowEventContent: false,
        }}
        draftRange={{
          start: new Date(2026, 10, 2, 9),
          end: new Date(2026, 10, 2, 10),
        }}
        selectionColor="blue"
      />
    ));
    const draft = container.querySelector('.calendar-day-draft');
    expect(draft).not.toBeNull();
    expect(draft?.parentElement?.style.top).toBe('576px');
    expect(draft?.parentElement?.style.height).toBe('64px');
    expect(
      container.querySelector('[data-calendar-renderer="interactive"]')
    ).toBeNull();
  });
  it('recalculates per-day Month overflow when weeks or host height change', () => {
    const observers: MonthResizeObserver[] = [];
    class MonthResizeObserver implements ResizeObserver {
      constructor(readonly callback: ResizeObserverCallback) {
        observers.push(this);
      }
      observe() {}
      unobserve() {}
      disconnect() {}
    }
    vi.stubGlobal('ResizeObserver', MonthResizeObserver);

    const [date, setDate] = createSignal(new Date(2026, 10, 2));
    const events = (
      [
        ['2026-11-02', '2026-11-03', 4],
        ['2026-11-03', '2026-11-04', 3],
        ['2027-01-04', '2027-01-05', 4],
        ['2027-01-05', '2027-01-06', 3],
      ] as const
    ).flatMap(([start, end, count]) =>
      Array.from({ length: count }, (_, index) =>
        event({ id: `${start}-${index}`, allDay: true, start, end })
      )
    );
    const { container } = render(() => (
      <LightCalendarGrid
        date={date()}
        now={new Date(2026, 10, 1)}
        dateInfo={calendarPageDateInfo(date(), 'dayGridMonth', {
          weekStartsOn: 0,
          showWeekends: true,
          phone: false,
        })}
        events={events}
        settings={{
          initialView: 'dayGridMonth',
          showWeekends: true,
          weekStartsOn: 0,
          timeFormat: '24-hour',
          useNarrowDayHeaders: false,
          useNarrowEventContent: false,
        }}
      />
    ));
    const host = container.querySelector<HTMLElement>('.calendar-view-host');
    expect(host).not.toBeNull();
    if (!host) return;
    let height = 550;
    vi.spyOn(host, 'getBoundingClientRect').mockImplementation(
      () => new DOMRect(0, 0, 700, height)
    );
    const measure = () => {
      for (const observer of observers)
        observer.callback(
          [
            {
              target: host,
              contentRect: host.getBoundingClientRect(),
              borderBoxSize: [],
              contentBoxSize: [],
              devicePixelContentBoxSize: [],
            },
          ],
          observer
        );
    };
    const expectDay = (day: string, visible: number, overflow: number) => {
      const cell = container.querySelector(`[data-date="${day}"]`);
      expect(cell).not.toBeNull();
      expect(
        cell?.querySelectorAll('.calendar-light-month-event')
      ).toHaveLength(visible);
      expect(
        cell?.querySelector('.calendar-light-more')?.textContent ?? null
      ).toBe(overflow ? `+${overflow} more` : null);
    };

    measure();
    expect(
      container.querySelectorAll('.calendar-light-month tbody tr')
    ).toHaveLength(5);
    expectDay('2026-11-02', 2, 2);
    expectDay('2026-11-03', 3, 0);

    setDate(new Date(2027, 0, 4));
    expect(container.querySelector('.calendar-view-host')).toBe(host);
    expect(
      container.querySelectorAll('.calendar-light-month tbody tr')
    ).toHaveLength(6);
    expectDay('2027-01-04', 1, 3);
    expectDay('2027-01-05', 1, 2);

    height = 800;
    measure();
    expectDay('2027-01-04', 4, 0);
    expectDay('2027-01-05', 3, 0);

    height = 450;
    measure();
    expectDay('2027-01-04', 0, 4);
    expectDay('2027-01-05', 0, 3);

    setDate(new Date(2026, 10, 2));
    expect(container.querySelector('.calendar-view-host')).toBe(host);
    expectDay('2026-11-02', 1, 3);
    expectDay('2026-11-03', 1, 2);
  });
});

const cachedEvent = event({
  id: 'month-event',
  eventId: 'month-event',
  occurrenceKey: '2026-11-02T09:00:00Z',
  start: '2026-11-02T09:00:00Z',
  end: '2026-11-02T10:00:00Z',
  calendar: { id: 'calendar', name: 'Calendar', color: '#517be6' },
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
      let readyCalls = 0;
      function Pages() {
        pager = useCalendarPager();
        return (
          <div
            class="calendar-view-content"
            style={{ width: phone ? '390px' : '1280px', height: '800px' }}
          >
            <For each={pager.pager.pages()}>
              {(page) => (
                <div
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
            <Show
              when={
                !(phone && period() === 'dayGridMonth') &&
                pager.activeBindings()
              }
            >
              {(bindings) => (
                <SharedCalendarGrid
                  date={pager.activeDate()}
                  position={pager.pager.position()}
                  trackOrigin={pager.pager.trackOrigin()}
                  phase={pager.pager.phase()}
                  nativeScrolling={pager.pager.nativeScrolling()}
                  bindings={bindings()}
                  onHandle={pager.registerSharedGrid}
                  onLayoutChange={pager.setSharedGridLayout}
                  onReady={() => {
                    if (++readyCalls > 100)
                      throw new Error('View transition does not settle');
                    pager.notifySharedGrid();
                  }}
                />
              )}
            </Show>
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
      await vi.advanceTimersByTimeAsync(20);
      const month = pager.sharedGrid()?.api();
      readyCalls = 0;
      setPeriod('timeGridWeek');
      await vi.advanceTimersByTimeAsync(20);
      const headers = Array.from(
        container.querySelectorAll<HTMLElement>('.fc-col-header-cell')
      ).filter((header) => getComputedStyle(header).visibility !== 'hidden');
      expect(headers).toHaveLength(7);
      expect(container.querySelectorAll('.fc')).toHaveLength(1);
      expect(pager.sharedGrid()?.api()?.view.type).toBe('timeGridWeek');
      expect(pager.sharedGrid()?.api() === month).toBe(false);
      expect(readyCalls).toBeLessThan(100);
      const current = pager.sharedGrid()?.api();
      pager.nextPeriod();
      await vi.advanceTimersByTimeAsync(20);
      expect(pager.sharedGrid()?.api()).toBe(current);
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
          readyCalls = 0;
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
            expect(container.querySelectorAll('.fc')).toHaveLength(1);
            const liveHeaders = container.querySelectorAll(
              '.fc .fc-col-header-cell'
            );
            const visibleHeaders = Array.from(
              container.querySelectorAll('.fc-col-header-cell')
            ).filter(
              (element) => getComputedStyle(element).visibility !== 'hidden'
            );
            expect(visibleHeaders.length).toBe(liveHeaders.length);
            expect(pager.sharedGrid()?.api()?.view.type).toBe(to);
          }
          const api = pager.sharedGrid()?.api();
          pager.nextPeriod();
          await vi.advanceTimersByTimeAsync(20);
          expect(pager.sharedGrid()?.api() === api).toBe(true);
          pager.previousPeriod();
          await vi.advanceTimersByTimeAsync(20);
          expect(pager.sharedGrid()?.api() === api).toBe(true);
          expect(readyCalls).toBeLessThan(100);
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
    30000
  );

  it('keeps one API across registered recycled slots, native motion, and teardown', async () => {
    const rendered = vi.spyOn(Calendar.prototype, 'render');
    const destroyed = vi.spyOn(Calendar.prototype, 'destroy');
    const changed = vi.spyOn(Calendar.prototype, 'gotoDate');
    const [cached, setCached] = createSignal(false);
    let pager!: ReturnType<typeof useCalendarPager>;
    let viewport!: HTMLDivElement;
    function Slot(props: { id: number }) {
      const context = useCalendarPager();
      const data = useCalendarOccurrenceData({ range: () => undefined });
      const bindings = {
        get events() {
          return cached() && context.pageDate(props.id).getDate() === 2
            ? [cachedEvent]
            : [];
        },
        get eventsById() {
          return new Map(this.events.map((event) => [event.id, event]));
        },
        get settings() {
          return {
            initialView: 'timeGridDay' as const,
            showWeekends: true,
            weekStartsOn: 0 as const,
            timeFormat: '24-hour' as const,
            useNarrowDayHeaders: false,
            useNarrowEventContent: false,
          };
        },
        selection: { color: 'blue' },
      };
      onCleanup(
        context.registerPage({
          id: props.id,
          api: () => undefined,
          dateInfo: () => undefined,
          element: () => undefined,
          data,
          bindings,
        })
      );
      return (
        <div data-slot={props.id}>{context.pageDate(props.id).getDate()}</div>
      );
    }
    function Track() {
      pager = useCalendarPager();
      return (
        <div ref={viewport}>
          <For each={pager.pager.pages()}>
            {(page) => <Slot id={page.key} />}
          </For>
          <Show when={pager.activeBindings()}>
            {(bindings) => (
              <SharedCalendarGrid
                date={pager.activeDate()}
                position={pager.pager.position()}
                trackOrigin={pager.pager.trackOrigin()}
                phase={pager.pager.phase()}
                nativeScrolling={pager.pager.nativeScrolling()}
                loading={!cached()}
                bindings={bindings()}
                onHandle={pager.registerSharedGrid}
                onReady={pager.notifySharedGrid}
              />
            )}
          </Show>
        </div>
      );
    }
    const mounted = render(() => (
      <CalendarPagerContextProvider
        initialView="timeGridDay"
        initialDate={new Date(2026, 10, 1)}
        showWeekends={() => true}
        weekStartsOn={() => 0}
        onNavigate={() => {}}
        onViewChange={() => {}}
      >
        <Track />
      </CalendarPagerContextProvider>
    ));
    Object.defineProperty(viewport, 'clientWidth', { value: 100 });
    viewport.getBoundingClientRect = () => new DOMRect(0, 0, 100, 800);
    const detach = pager.pager.attachViewport(viewport);
    try {
      const api = pager.sharedGrid()?.api();
      if (!api) throw new Error('Shared API missing');
      const host = mounted.container.querySelector('.calendar-view-host');
      expect(
        host?.closest<HTMLElement>('[data-calendar-live-grid]')?.style
          .visibility
      ).toBe('visible');
      pager.nextPeriod();
      expect(api.getDate()).toEqual(new Date(2026, 10, 2));
      expect(api.getEvents()).toHaveLength(0);
      expect(
        host?.closest<HTMLElement>('[data-calendar-live-grid]')?.style
          .visibility
      ).toBe('visible');
      setCached(true);
      expect(pager.activeBindings()?.events).toEqual([cachedEvent]);
      expect(api.getDate()).toEqual(new Date(2026, 10, 2));
      expect(api.getEvents().map((event) => event.id)).toEqual(['month-event']);
      await vi.advanceTimersByTimeAsync(400);
      viewport.dispatchEvent(new WheelEvent('wheel', { deltaX: 40 }));
      viewport.scrollLeft += 160;
      viewport.dispatchEvent(new Event('scroll'));
      expect(pager.pager.position()).toBe(3);
      expect(api.getDate()).toEqual(new Date(2026, 10, 2));
      await vi.advanceTimersByTimeAsync(400);
      expect(pager.pager.position()).toBe(3);
      expect(api.getDate()).toEqual(new Date(2026, 10, 4));
      pager.pager.goTo(-2);
      expect(pager.pager.position()).toBe(1);
      expect(api.getEvents().map((event) => event.id)).toEqual(['month-event']);
      expect(mounted.container.querySelector('.calendar-view-host')).toBe(host);
      expect(rendered).toHaveBeenCalledTimes(1);
      expect(destroyed).not.toHaveBeenCalled();
      expect(changed).toHaveBeenCalledTimes(3);
    } finally {
      detach();
      mounted.unmount();
    }
    expect(destroyed).toHaveBeenCalledTimes(1);
  });
});
