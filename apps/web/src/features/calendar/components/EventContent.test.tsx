/**
 * @vitest-environment jsdom
 */

import 'fake-indexeddb/auto';
import type { CalendarEvent } from '@app/features/calendar/types';
import {
  layoutPhoneMonthWeek,
  phoneMonthBarCapacity,
} from '@app/features/calendar-view/core/phone-month-layout';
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
import type {
  CalendarGridHandle,
  CalendarGridLayout,
  CalendarGridSettings,
} from './CalendarGrid';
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
}));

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

  it('shares live column widths, gutter, headers, and weekday order with gesture frames', () => {
    const refresh: (() => void)[] = [];
    vi.stubGlobal(
      'ResizeObserver',
      class implements ResizeObserver {
        constructor(readonly callback: ResizeObserverCallback) {}
        observe(target: Element) {
          refresh.push(() =>
            this.callback(
              [
                {
                  target,
                  contentRect: target.getBoundingClientRect(),
                  borderBoxSize: [],
                  contentBoxSize: [],
                  devicePixelContentBoxSize: [],
                },
              ],
              this
            )
          );
        }
        unobserve() {}
        disconnect() {}
      }
    );
    const date = new Date(2026, 10, 2);
    const settings: CalendarGridSettings = {
      initialView: 'timeGridWeek',
      showWeekends: false,
      weekStartsOn: 1,
      timeFormat: '24-hour',
      useNarrowDayHeaders: false,
      useNarrowEventContent: false,
    };
    const [layout, setLayout] = createSignal<CalendarGridLayout>();
    const { container } = render(() => (
      <>
        <SharedCalendarGrid
          date={date}
          position={0}
          trackOrigin={0}
          phase="idle"
          nativeScrolling={false}
          bindings={{
            events: [],
            eventsById: new Map(),
            settings,
            selection: { color: 'blue' },
          }}
          onHandle={() => () => {}}
          onLayoutChange={setLayout}
        />
        <LightCalendarGrid
          date={date}
          now={date}
          settings={settings}
          layout={layout()}
          events={[]}
          dateInfo={calendarPageDateInfo(date, 'timeGridWeek', {
            weekStartsOn: 1,
            showWeekends: false,
            phone: false,
          })}
        />
      </>
    ));
    const live = container.querySelector('.fc');
    const header = live?.querySelector<HTMLElement>('.fc-col-header');
    const axis = live?.querySelector<HTMLElement>('.fc-timegrid-axis');
    if (!header || !axis) throw new Error('Live columns missing');
    header.getBoundingClientRect = () => new DOMRect(0, 0, 984, 64);
    axis.getBoundingClientRect = () => new DOMRect(0, 0, 58, 64);
    refresh.forEach((measure) => measure());
    const preview = container.querySelector<HTMLElement>(
      '.calendar-light-grid'
    );
    expect(preview?.style.getPropertyValue('--calendar-light-axis')).toBe(
      `${axis.getBoundingClientRect().width}px`
    );
    expect(
      preview?.querySelector<HTMLElement>('.calendar-light-header')?.style.width
    ).toBe(`${header.getBoundingClientRect().width}px`);
    expect(
      preview?.querySelector<HTMLElement>('.calendar-light-header')?.style
        .height
    ).toBe(`${header.getBoundingClientRect().height}px`);
    expect(
      preview?.querySelector<HTMLElement>('.calendar-light-columns')?.style
        .width
    ).toBe(`${header.getBoundingClientRect().width}px`);
    expect(
      Array.from(
        preview?.querySelectorAll<HTMLElement>(
          '.calendar-light-header-days [data-date]'
        ) ?? [],
        (day) => day.dataset.date
      )
    ).toEqual(
      Array.from(
        live?.querySelectorAll<HTMLElement>('.fc-col-header-cell[data-date]') ??
          [],
        (day) => day.dataset.date
      )
    );
  });

  it('retains one FullCalendar instance across cached next and previous ranges', () => {
    const mounted = vi.spyOn(Calendar.prototype, 'render');
    const destroyed = vi.spyOn(Calendar.prototype, 'destroy');
    const [position, setPosition] = createSignal(0);
    const [date, setDate] = createSignal(new Date(2026, 10, 1));
    const [phase, setPhase] = createSignal<'idle' | 'scrolling'>('idle');
    const [events, setEvents] = createSignal<CalendarEvent[]>([]);
    let handle: CalendarGridHandle | undefined;
    const { container } = render(() => (
      <SharedCalendarGrid
        date={date()}
        position={position()}
        trackOrigin={0}
        phase={phase()}
        nativeScrolling={phase() === 'scrolling'}
        bindings={{
          get events() {
            return events();
          },
          get eventsById() {
            return new Map(events().map((event) => [event.id, event]));
          },
          settings: {
            initialView: 'timeGridDay',
            showWeekends: true,
            weekStartsOn: 0,
            timeFormat: '24-hour',
            useNarrowDayHeaders: false,
            useNarrowEventContent: false,
          },
          selection: { color: 'blue' },
        }}
        onHandle={(grid) => {
          handle = grid;
          return () => {
            handle = undefined;
          };
        }}
      />
    ));
    const host = container.querySelector('.calendar-view-host');
    expect(mounted).toHaveBeenCalledTimes(1);
    for (const day of [2, 1, 2]) {
      setEvents(day === 2 ? [cachedEvent] : []);
      setDate(new Date(2026, 10, day));
      setPosition(day - 1);
      expect(handle?.api()?.getDate()).toEqual(new Date(2026, 10, day));
      expect(container.querySelector('.calendar-view-host')).toBe(host);
      expect(
        handle
          ?.api()
          ?.getEvents()
          .map((event) => event.id)
      ).toEqual(day === 2 ? ['month-event'] : []);
    }
    setPhase('scrolling');
    expect(
      host?.closest<HTMLElement>('[data-calendar-live-grid]')?.style.visibility
    ).toBe('hidden');
    expect(host?.isConnected).toBe(true);
    setPhase('idle');
    expect(
      host?.closest<HTMLElement>('[data-calendar-live-grid]')?.style.visibility
    ).toBe('visible');
    expect(mounted).toHaveBeenCalledTimes(1);
    expect(destroyed).not.toHaveBeenCalled();
  });

  it('freezes hidden grid values and applies the latest binding after native settlement', () => {
    const [date, setDate] = createSignal(new Date(2026, 10, 1));
    const [native, setNative] = createSignal(false);
    const [events, setEvents] = createSignal<CalendarEvent[]>([]);
    const [weekends, setWeekends] = createSignal(true);
    const ready = vi.fn();
    let handle: CalendarGridHandle | undefined;
    const { container } = render(() => (
      <SharedCalendarGrid
        date={date()}
        position={0}
        trackOrigin={0}
        phase={native() ? 'scrolling' : 'idle'}
        nativeScrolling={native()}
        bindings={{
          get events() {
            return events();
          },
          get eventsById() {
            return new Map(events().map((event) => [event.id, event]));
          },
          get settings() {
            return {
              initialView: 'timeGridWeek' as const,
              showWeekends: weekends(),
              weekStartsOn: 0 as const,
              timeFormat: '24-hour' as const,
              useNarrowDayHeaders: false,
              useNarrowEventContent: false,
            };
          },
          selection: { color: 'blue' },
        }}
        onReady={ready}
        onHandle={(grid) => {
          handle = grid;
          return () => {
            handle = undefined;
          };
        }}
      />
    ));
    const api = handle?.api();
    if (!api) throw new Error('Shared grid API missing');
    const goto = vi.spyOn(api, 'gotoDate');
    const readyBeforeMotion = ready.mock.calls.length;
    const host = container.querySelector('.calendar-view-host');
    setNative(true);
    setDate(new Date(2026, 10, 2));
    setEvents([cachedEvent]);
    setWeekends(false);
    expect(goto).not.toHaveBeenCalled();
    expect(ready).toHaveBeenCalledTimes(readyBeforeMotion);
    expect(api.getEvents()).toHaveLength(0);
    expect(api.getOption('weekends')).toBe(true);
    expect(host?.isConnected).toBe(true);
    setNative(false);
    expect(api.getDate()).toEqual(new Date(2026, 10, 2));
    expect(ready.mock.calls.length).toBeGreaterThan(readyBeforeMotion);
    expect(api.getEvents().map((event) => event.id)).toEqual(['month-event']);
    expect(api.getOption('weekends')).toBe(false);
  });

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
