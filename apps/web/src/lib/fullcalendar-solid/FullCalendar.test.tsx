/**
 * @vitest-environment jsdom
 */

import {
  CalendarPageRenderer,
  type CalendarPageRenderHandle,
} from '@app/features/calendar/components/CalendarPageRenderer';
import {
  calendarPageDateInfo,
  phoneMonthRange,
} from '@app/features/calendar/core/page-range';
import {
  agendaEventsByDay,
  agendaWindow,
} from '@app/features/calendar/primitives/agenda-window';
import type {
  CalendarEvent,
  CalendarGridPeriodView,
} from '@app/features/calendar/types';
import { interfaceLanguage, setInterfaceLanguage } from '@app/lib/i18n';
import { formatLocalDate } from '@core/util/local-date';
import {
  Calendar,
  type DatesSetArg,
  type EventContentArg,
} from '@fullcalendar/core';
import dayGridPlugin from '@fullcalendar/daygrid';
import { render, screen, waitFor } from '@solidjs/testing-library';
import { Calendar as MiniCalendar } from '@ui/components/Calendar';
import { addDays } from 'date-fns';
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
const originalTimeZone = process.env.TZ;
const originalLanguage = interfaceLanguage();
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
  setInterfaceLanguage(originalLanguage);
  if (originalTimeZone === undefined) delete process.env.TZ;
  else process.env.TZ = originalTimeZone;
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

  it.each([
    ['UTC', 0],
    ['UTC', 1],
    ['America/Los_Angeles', 0],
    ['America/Los_Angeles', 1],
    ['Asia/Tokyo', 0],
    ['Asia/Tokyo', 1],
  ] as const)(
    'aligns headers, dates, and events in %s with week start %s',
    (timeZone, weekStartsOn) => {
      process.env.TZ = timeZone;
      const [date, setDate] = createSignal(new Date(2026, 11, 3));
      const [view, setView] =
        createSignal<CalendarGridPeriodView>('dayGridMonth');
      const events = (): CalendarEvent[] => [
        {
          ...cachedEvent,
          start: formatLocalDate(date()),
          end: formatLocalDate(addDays(date(), 1)),
          allDay: true,
        },
        {
          ...cachedEvent,
          id: 'timed-event',
          start: new Date(
            date().getFullYear(),
            date().getMonth(),
            date().getDate(),
            9
          ).toISOString(),
          end: new Date(
            date().getFullYear(),
            date().getMonth(),
            date().getDate(),
            10
          ).toISOString(),
        },
      ];
      let handle: CalendarPageRenderHandle | undefined;
      const { container } = render(() => (
        <>
          <div data-testid="mini">
            <MiniCalendar
              value={date()}
              month={date()}
              startOfWeek={weekStartsOn}
              fixedWeeks
            />
          </div>
          <div data-testid="main">
            <CalendarPageRenderer
              date={date()}
              interactive
              dateInfo={calendarPageDateInfo(date(), view(), {
                weekStartsOn,
                showWeekends: true,
                phone: false,
              })}
              events={events()}
              eventsById={new Map(events().map((event) => [event.id, event]))}
              settings={{
                initialView: view(),
                showWeekends: true,
                weekStartsOn,
                timeFormat: '24-hour',
                useNarrowDayHeaders: false,
                useNarrowEventContent: false,
              }}
              selection={{ color: 'blue' }}
            >
              {(grid) => {
                handle = grid;
                return null;
              }}
            </CalendarPageRenderer>
          </div>
        </>
      ));
      const mini = container.querySelector('[data-testid="mini"]')!;
      const main = container.querySelector('[data-testid="main"]')!;
      // December crosses a month boundary; March and November cross both DST changes.
      for (const current of [
        new Date(2026, 11, 3),
        new Date(2026, 2, 8),
        new Date(2026, 10, 1),
      ]) {
        setDate(current);
        const key = formatLocalDate(current);
        const weekday = current.toLocaleDateString('en-US', {
          weekday: 'short',
        });
        const miniWeekdays = [...mini.querySelectorAll('th')].map((cell) =>
          cell.getAttribute('abbr')?.slice(0, 3)
        );
        expect(miniWeekdays).toEqual(
          weekStartsOn === 0
            ? ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat']
            : ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun']
        );
        const miniDay = mini.querySelector(
          '[aria-selected="true"]'
        )?.parentElement;
        const miniColumn = [
          ...(miniDay?.parentElement?.children ?? []),
        ].indexOf(miniDay!);
        expect(miniWeekdays[miniColumn]).toBe(weekday);
        const phoneRange = phoneMonthRange(current, weekStartsOn);
        const phoneDays = agendaEventsByDay(
          events(),
          phoneRange.start,
          phoneRange.dayCount
        );
        const phoneDay = phoneDays.findIndex(
          (day) => formatLocalDate(day.date) === key
        );
        expect(phoneDay % 7).toBe(miniColumn);
        expect(phoneDays[phoneDay].events).toHaveLength(2);
        const agendaRange = agendaWindow(current, 0, weekStartsOn);
        const agendaDays = agendaEventsByDay(events(), agendaRange.start);
        expect(
          agendaDays.find((day) => formatLocalDate(day.date) === key)?.events
        ).toHaveLength(2);
        for (const next of [
          'dayGridMonth',
          'timeGridWeek',
          'timeGridDay',
          'timeGridThreeDay',
        ] as const) {
          setView(next);
          const headers = [...main.querySelectorAll('.fc-col-header-cell')];
          const expectedWeekdays =
            next === 'dayGridMonth' || next === 'timeGridWeek'
              ? miniWeekdays
              : Array.from(
                  { length: next === 'timeGridDay' ? 1 : 3 },
                  (_, index) =>
                    addDays(current, index).toLocaleDateString('en-US', {
                      weekday: 'short',
                    })
                );
          expect(
            headers.map((header) => header.textContent?.trim().split(' ')[0])
          ).toEqual(expectedWeekdays);
          const day = main.querySelector(`[data-date="${key}"].fc-daygrid-day`);
          expect(day).not.toBeNull();
          expect(day!.querySelector('.fc-event')).not.toBeNull();
          const column = [
            ...day!.parentElement!.querySelectorAll('.fc-daygrid-day'),
          ].indexOf(day!);
          const header = headers[column];
          expect(header?.textContent?.trim()).toBe(
            next === 'dayGridMonth'
              ? weekday
              : `${weekday} ${current.getDate()}`
          );
          const eventColumn =
            next === 'dayGridMonth' ? '.fc-daygrid-day' : '.fc-timegrid-col';
          expect(
            main.querySelector(`[data-date="${key}"]${eventColumn} .fc-event`)
          ).not.toBeNull();
          expect(
            handle
              ?.api()
              ?.getEvents()
              .map((event) => event.start && formatLocalDate(event.start))
          ).toEqual([key, key]);
        }
      }
      setInterfaceLanguage('de');
      setDate(new Date(2026, 11, 3));
      setView('dayGridMonth');
      expect(
        [...main.querySelectorAll('.fc-col-header-cell')].map((cell) =>
          cell.textContent?.trim()
        )
      ).toEqual(
        weekStartsOn === 0
          ? ['So', 'Mo', 'Di', 'Mi', 'Do', 'Fr', 'Sa']
          : ['Mo', 'Di', 'Mi', 'Do', 'Fr', 'Sa', 'So']
      );
      setView('timeGridDay');
      expect(
        main.querySelector('.fc-col-header-cell')!.textContent!.trim()
      ).toBe('Do 3');
    }
  );

  it('keeps one real grid while dates, event data, interaction, and view types change', () => {
    const mounted = vi.spyOn(Calendar.prototype, 'render');
    const destroyed = vi.spyOn(Calendar.prototype, 'destroy');
    const [date, setDate] = createSignal(new Date(2026, 10, 1));
    const [view, setView] = createSignal<CalendarGridPeriodView>('timeGridDay');
    const [interactive, setInteractive] = createSignal(true);
    const [events, setEvents] = createSignal<CalendarEvent[]>([]);
    let handle: CalendarPageRenderHandle | undefined;
    const { container, unmount } = render(() => (
      <CalendarPageRenderer
        date={date()}
        interactive={interactive()}
        dateInfo={calendarPageDateInfo(date(), view(), {
          weekStartsOn: 0,
          showWeekends: true,
          phone: false,
        })}
        events={events()}
        eventsById={new Map(events().map((event) => [event.id, event]))}
        settings={{
          initialView: view(),
          showWeekends: true,
          weekStartsOn: 0,
          timeFormat: '24-hour',
          useNarrowDayHeaders: false,
          useNarrowEventContent: false,
        }}
        selection={{ color: 'blue' }}
      >
        {(grid) => {
          handle = grid;
          return null;
        }}
      </CalendarPageRenderer>
    ));
    const host = container.querySelector('.calendar-view-host');
    const api = handle?.api();
    expect(mounted).toHaveBeenCalledTimes(1);
    for (const day of [2, 1, 2]) {
      setEvents(day === 2 ? [cachedEvent] : []);
      setDate(new Date(2026, 10, day));
      setInteractive(!interactive());
      expect(handle?.api()).toBe(api);
      expect(api?.getDate()).toEqual(new Date(2026, 10, day));
      expect(container.querySelector('.calendar-view-host')).toBe(host);
      expect(api?.getEvents().map((event) => event.id)).toEqual(
        day === 2 ? ['month-event'] : []
      );
      expect(container.querySelectorAll('.fc')).toHaveLength(1);
      expect(container.querySelectorAll('.fc-col-header')).toHaveLength(1);
      expect(container.querySelectorAll('.fc-timegrid-slots')).toHaveLength(1);
    }
    expect(destroyed).not.toHaveBeenCalled();
    for (const next of [
      'dayGridMonth',
      'timeGridWeek',
      'timeGridThreeDay',
      'timeGridDay',
    ] as const) {
      const previous = handle?.api();
      setView(next);
      expect(handle?.api()).not.toBe(previous);
      expect(handle?.api()?.view.type).toBe(next);
      expect(container.querySelectorAll('.fc')).toHaveLength(1);
      expect(container.querySelectorAll('.fc-col-header')).toHaveLength(1);
    }
    expect(mounted).toHaveBeenCalledTimes(5);
    expect(destroyed).toHaveBeenCalledTimes(4);
    unmount();
    expect(destroyed).toHaveBeenCalledTimes(5);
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
