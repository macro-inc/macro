/**
 * @vitest-environment jsdom
 */

import type {
  CalendarGridHandle,
  CalendarGridLayout,
  CalendarGridSettings,
} from '@app/features/calendar/components/CalendarGrid';
import { LightCalendarGrid } from '@app/features/calendar/components/LightCalendarGrid';
import { SharedCalendarGrid } from '@app/features/calendar/components/SharedCalendarGrid';
import { calendarPageDateInfo } from '@app/features/calendar/core/page-range';
import type { CalendarEvent } from '@app/features/calendar/types';
import {
  Calendar,
  type DatesSetArg,
  type EventContentArg,
} from '@fullcalendar/core';
import dayGridPlugin from '@fullcalendar/daygrid';
import { render, screen, waitFor } from '@solidjs/testing-library';
import {
  createContext,
  createSignal,
  onCleanup,
  Show,
  useContext,
} from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { FullCalendar, useFullCalendar } from './FullCalendar';

class HostResizeObserver implements ResizeObserver {
  static instances: HostResizeObserver[] = [];
  targets = new Set<Element>();
  constructor(readonly callback: ResizeObserverCallback) {
    HostResizeObserver.instances.push(this);
  }
  observe(target: Element) {
    this.targets.add(target);
  }
  unobserve(target: Element) {
    this.targets.delete(target);
  }
  disconnect() {
    this.targets.clear();
  }
}
beforeEach(() => {
  HostResizeObserver.instances = [];
  vi.stubGlobal('ResizeObserver', HostResizeObserver);
  vi.stubGlobal(
    'requestAnimationFrame',
    vi.fn(() => 1)
  );
  vi.stubGlobal('cancelAnimationFrame', vi.fn());
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe('FullCalendar Solid connector', () => {
  it('composes a host and context-aware Solid content', () => {
    const AppContext = createContext('missing');
    const [prefix, setPrefix] = createSignal('Planning');

    function ContextualEvent(props: { event: EventContentArg }) {
      const appValue = useContext(AppContext);
      const calendar = useFullCalendar();

      return (
        <span data-testid="event-content">
          {appValue}: {calendar.api()?.view.type}: {prefix()}:{' '}
          {props.event.event.title}
        </span>
      );
    }

    render(() => (
      <AppContext.Provider value="inherited">
        <FullCalendar.Root
          plugins={[dayGridPlugin]}
          initialView="dayGridMonth"
          initialDate="2025-01-15"
          headerToolbar={false}
          handleWindowResize={false}
          events={[{ id: 'planning', title: 'Planning', start: '2025-01-15' }]}
        >
          <FullCalendar.EventContent>
            {(event) => <ContextualEvent event={event} />}
          </FullCalendar.EventContent>
          <FullCalendar.Host
            class="calendar-host"
            data-testid="calendar-host"
          />
        </FullCalendar.Root>
      </AppContext.Provider>
    ));

    expect(screen.getByTestId('calendar-host').className).toContain(
      'calendar-host'
    );
    expect(screen.getByTestId('event-content').textContent).toBe(
      'inherited: dayGridMonth: Planning: Planning'
    );

    setPrefix('Updated');

    expect(screen.getByTestId('event-content').textContent).toBe(
      'inherited: dayGridMonth: Updated: Planning'
    );
  });

  it('reacts to root options and exposes the calendar API through context', async () => {
    const [events, setEvents] = createSignal([
      { id: 'first', title: 'First', start: '2025-01-15' },
    ]);
    let calendarContext: ReturnType<typeof useFullCalendar> | undefined;

    function CalendarContextCapture() {
      calendarContext = useFullCalendar();
      return null;
    }

    const getCalendar = () => {
      const api = calendarContext?.api();
      if (!api) throw new Error('Calendar API was not set');
      return api;
    };

    render(() => (
      <FullCalendar.Root
        plugins={[dayGridPlugin]}
        initialView="dayGridMonth"
        initialDate="2025-01-15"
        headerToolbar={false}
        handleWindowResize={false}
        events={events()}
      >
        <CalendarContextCapture />
        <FullCalendar.Host />
      </FullCalendar.Root>
    ));

    expect(
      getCalendar()
        .getEvents()
        .map((event) => event.title)
    ).toEqual(['First']);

    const resetOptions = vi.spyOn(getCalendar(), 'resetOptions');
    setEvents([{ id: 'first', title: 'Updated', start: '2025-01-16' }]);

    await waitFor(() => {
      expect(
        getCalendar()
          .getEvents()
          .map((event) => event.title)
      ).toEqual(['Updated']);
    });
    expect(resetOptions).toHaveBeenCalledOnce();
    expect(resetOptions.mock.calls[0][1]).toEqual(['events']);
  });

  it('restores defaults when a reactive option is removed', () => {
    const [options, setOptions] = createSignal<{ dayHeaders?: boolean }>({
      dayHeaders: false,
    });
    const { container } = render(() => (
      <FullCalendar.Root
        {...options()}
        plugins={[dayGridPlugin]}
        initialView="dayGridMonth"
        initialDate="2025-01-15"
        headerToolbar={false}
        handleWindowResize={false}
      >
        <FullCalendar.Host />
      </FullCalendar.Root>
    ));
    expect(container.querySelector('.fc-col-header')).toBeNull();
    setOptions({});
    expect(container.querySelector('.fc-col-header')).not.toBeNull();
  });

  it('uses the latest datesSet callback without resetting unchanged options', () => {
    const first = vi.fn();
    const second = vi.fn();
    const [callback, setCallback] =
      createSignal<(info: DatesSetArg) => void>(first);
    let calendarContext: ReturnType<typeof useFullCalendar> | undefined;
    function Capture() {
      calendarContext = useFullCalendar();
      return null;
    }
    render(() => (
      <FullCalendar.Root
        plugins={[dayGridPlugin]}
        initialView="dayGridMonth"
        initialDate="2025-01-15"
        headerToolbar={false}
        handleWindowResize={false}
        datesSet={callback()}
      >
        <Capture />
        <FullCalendar.Host />
      </FullCalendar.Root>
    ));
    const api = calendarContext!.api()!;
    const resetOptions = vi.spyOn(api, 'resetOptions');
    setCallback(() => second);
    expect(resetOptions).not.toHaveBeenCalled();
    api.next();
    expect(first).toHaveBeenCalledOnce();
    expect(second).toHaveBeenCalledOnce();
  });

  it('exposes date info before invoking the datesSet callback', () => {
    let calendarContext: ReturnType<typeof useFullCalendar> | undefined;

    function CalendarContextCapture() {
      calendarContext = useFullCalendar();
      return null;
    }

    const datesSet = vi.fn((dateInfo: DatesSetArg) => {
      expect(calendarContext?.dateInfo()).toBe(dateInfo);
    });

    const { unmount } = render(() => (
      <FullCalendar.Root
        plugins={[dayGridPlugin]}
        initialView="dayGridMonth"
        initialDate="2025-01-15"
        headerToolbar={false}
        handleWindowResize={false}
        datesSet={datesSet}
      >
        <CalendarContextCapture />
        <FullCalendar.Host />
      </FullCalendar.Root>
    ));

    expect(datesSet).toHaveBeenCalledOnce();
    expect(calendarContext?.dateInfo()?.view.type).toBe('dayGridMonth');
    expect(calendarContext?.api()?.view.type).toBe('dayGridMonth');

    const initialStart = calendarContext?.dateInfo()?.start.getTime();
    calendarContext?.api()?.next();

    expect(datesSet).toHaveBeenCalledTimes(2);
    expect(calendarContext?.dateInfo()?.start.getTime()).not.toBe(initialStart);

    unmount();

    expect(calendarContext?.api()).toBeUndefined();
    expect(calendarContext?.dateInfo()).toBeUndefined();
  });

  it('reacts to content children and dynamically registers them', async () => {
    const resetOptions = vi.spyOn(Calendar.prototype, 'resetOptions');
    const [showCustomContent, setShowCustomContent] = createSignal(true);
    const [renderEvent, setRenderEvent] = createSignal(
      (event: EventContentArg) => (
        <span data-testid="custom-event">Custom {event.event.title}</span>
      )
    );

    const { container } = render(() => (
      <FullCalendar.Root
        plugins={[dayGridPlugin]}
        initialView="dayGridMonth"
        initialDate="2025-01-15"
        headerToolbar={false}
        handleWindowResize={false}
        events={[{ id: 'planning', title: 'Planning', start: '2025-01-15' }]}
      >
        <Show when={showCustomContent()}>
          <FullCalendar.EventContent>{renderEvent()}</FullCalendar.EventContent>
        </Show>
        <FullCalendar.Host />
      </FullCalendar.Root>
    ));

    expect(screen.getByTestId('custom-event').textContent).toBe(
      'Custom Planning'
    );

    resetOptions.mockClear();
    setRenderEvent(() => (event: EventContentArg) => (
      <span data-testid="custom-event">Updated {event.event.title}</span>
    ));

    expect(screen.getByTestId('custom-event').textContent).toBe(
      'Updated Planning'
    );
    expect(resetOptions).not.toHaveBeenCalled();

    setShowCustomContent(false);

    await waitFor(() => {
      expect(screen.queryByTestId('custom-event')).toBeNull();
      expect(container.textContent).toContain('Planning');
    });

    setShowCustomContent(true);

    await waitFor(() => {
      expect(screen.getByTestId('custom-event').textContent).toBe(
        'Updated Planning'
      );
    });
  });

  it('remeasures Month after container-only resizes and cancels pending work on unmount', () => {
    vi.useFakeTimers();
    vi.stubGlobal('requestAnimationFrame', (callback: FrameRequestCallback) =>
      window.setTimeout(() => callback(performance.now()), 16)
    );
    vi.stubGlobal('cancelAnimationFrame', window.clearTimeout);
    const updateSize = vi.spyOn(Calendar.prototype, 'updateSize');
    const { unmount } = render(() => (
      <FullCalendar.Root
        plugins={[dayGridPlugin]}
        initialView="dayGridMonth"
        initialDate="2025-02-15"
        fixedWeekCount={false}
        height="100%"
        dayMaxEvents
        expandRows
        headerToolbar={false}
        handleWindowResize={false}
      >
        <FullCalendar.Host data-testid="resizing-host" />
      </FullCalendar.Root>
    ));
    const host = screen.getByTestId('resizing-host');
    const observer = HostResizeObserver.instances.find((candidate) =>
      candidate.targets.has(host)
    );
    expect(observer).toBeDefined();
    if (!observer) throw new Error('Host size must invalidate Month geometry');
    updateSize.mockClear();
    for (const height of [450, 600, 300]) {
      observer.callback(
        [
          {
            target: host,
            contentRect: new DOMRect(0, 0, 700, height),
            borderBoxSize: [],
            contentBoxSize: [],
            devicePixelContentBoxSize: [],
          },
        ],
        observer
      );
      vi.advanceTimersByTime(16);
      expect(updateSize).toHaveBeenCalledTimes(1);
      updateSize.mockClear();
    }
    observer.callback(
      [
        {
          target: host,
          contentRect: new DOMRect(0, 0, 350, 300),
          borderBoxSize: [],
          contentBoxSize: [],
          devicePixelContentBoxSize: [],
        },
      ],
      observer
    );
    unmount();
    vi.advanceTimersByTime(16);
    expect(updateSize).not.toHaveBeenCalled();
    expect(observer.targets.size).toBe(0);
  });

  const cachedEvent: CalendarEvent = {
    id: 'month-event',
    eventId: 'month-event',
    occurrenceKey: '2026-11-02T09:00:00Z',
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
    start: '2026-11-02T09:00:00Z',
    end: '2026-11-02T10:00:00Z',
    allDay: false,
    calendar: { id: 'calendar', name: 'Calendar', color: '#517be6' },
    visibleCalendars: [],
  };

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

  it('destroys FullCalendar and disposes registered content on unmount', () => {
    const destroy = vi.spyOn(Calendar.prototype, 'destroy');
    const disposeContent = vi.fn();

    function EventContent() {
      onCleanup(disposeContent);
      return <span data-testid="owned-content">Owned content</span>;
    }

    const { unmount } = render(() => (
      <FullCalendar.Root
        plugins={[dayGridPlugin]}
        initialView="dayGridMonth"
        initialDate="2025-01-15"
        headerToolbar={false}
        handleWindowResize={false}
        events={[{ id: 'planning', title: 'Planning', start: '2025-01-15' }]}
      >
        <FullCalendar.EventContent>
          {() => <EventContent />}
        </FullCalendar.EventContent>
        <FullCalendar.Host />
      </FullCalendar.Root>
    ));

    expect(screen.getByTestId('owned-content').isConnected).toBe(true);

    unmount();

    expect(destroy).toHaveBeenCalledOnce();
    expect(disposeContent).toHaveBeenCalledOnce();
  });
});
