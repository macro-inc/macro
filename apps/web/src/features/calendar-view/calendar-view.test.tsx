/**
 * @vitest-environment jsdom
 */

import 'fake-indexeddb/auto';
import { readFileSync } from 'node:fs';
import { Calendar } from '@fullcalendar/core';
import timeGridPlugin from '@fullcalendar/timegrid';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createSnapPager, SnapPager } from '@ui/components/SnapPager/SnapPager';
import {
  createEffect,
  createRoot,
  createSignal,
  For,
  type JSX,
  onCleanup,
} from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  CalendarGrid,
  type CalendarGridHandle,
} from '../calendar/components/CalendarGrid';
import {
  CalendarPageRenderer,
  type CalendarPageRenderHandle,
} from '../calendar/components/CalendarPageRenderer';
import {
  CalendarPagerContextProvider,
  useCalendarPager,
} from '../calendar/components/CalendarPagerContext';
import { calendarPageDateInfo } from '../calendar/core/page-range';
import { createCalendarPanelPlacement } from '../calendar/primitives/create-calendar-panel-placement';
import { type CalendarEvent, DEFAULT_CALENDAR_SOURCE } from '../calendar/types';
import { MonthDaySheet } from './components/month/MonthDaySheet';
import { MonthGrid } from './components/month/MonthGrid';
import { layoutPhoneMonthWeek } from './core/phone-month-layout';
import { createMobileGridAxis } from './primitives/create-mobile-grid-axis';
import { CalendarPagePreloads } from './views/CalendarPagePreloads';
import { MobileCalendarGridAxis } from './views/mobile/calendar-grid-axis';

const mocks = vi.hoisted(() => ({
  markRead: vi.fn(async () => {}),
  setSearch: vi.fn(),
  notificationSource: { id: 'notification-source' },
  focusEvent: (
    _eventId: string | undefined,
    _landedOccurrenceKey?: string,
    _movedElsewhere?: true
  ) => {},
  isInlinePreview: false,
  contentParams: undefined as Record<string, unknown> | undefined,
  searchEventId: '',
  searchOccurrenceKey: '',
  searchStartDate: '',
  requestedRanges: [] as string[],
  liveRanges: new Set<string>(),
}));

vi.mock('@app/features/calendar/components/CalendarViewContext', () => ({
  CalendarViewContextProvider: (props: {
    onFocusedEventIdChange: (
      eventId: string | undefined,
      landedOccurrenceKey?: string,
      movedElsewhere?: true
    ) => void;
    children: JSX.Element;
  }) => {
    mocks.focusEvent = props.onFocusedEventIdChange;
    return props.children;
  },
}));
vi.mock('@app/features/calendar/utils/calendar-supported-range', () => ({
  isCalendarRangeSupported: () => true,
  getCalendarSupportedRange: () => ({
    start: new Date(2025, 0, 1),
    end: new Date(2028, 0, 1),
  }),
}));
vi.mock('@app/lib/analytics/analytics-context', () => ({
  useAnalytics: () => ({ pageView: vi.fn(), track: vi.fn() }),
}));
vi.mock('@app/lib/analytics/posthog', () => ({
  usePosthog: () => ({ flagsLoaded: () => true }),
}));
vi.mock('@app/lib/split-router', () => ({
  createSearchParams: () => [
    {
      eventId: mocks.searchEventId,
      occurrenceKey: mocks.searchOccurrenceKey,
      startDate: mocks.searchStartDate,
      endDate: '',
    },
    mocks.setSearch,
  ],
  createSearchParamsCodec: () => ({ serialize: () => ({}) }),
  useNavigate: () => vi.fn(),
  useParams: () => ({ period: 'timeGridWeek' }),
}));
vi.mock('@components/app/GlobalAppState', () => ({
  useGlobalNotificationSource: () => mocks.notificationSource,
}));
vi.mock('@components/app/split-layout/layoutUtils', () => ({
  useSplitPanelOrThrow: () => ({
    isInlinePreview: mocks.isInlinePreview,
    handle: {
      content: () => ({
        type: 'component',
        id: 'calendar',
        params: mocks.contentParams,
      }),
    },
  }),
}));
vi.mock('@core/context/user', () => ({ useUserId: () => () => 'viewer' }));
vi.mock('@notifications/notification-helpers', () => ({
  markNotificationsForEntityAsRead: mocks.markRead,
}));
vi.mock('@queries/calendar/occurrences', () => ({
  useCalendarOccurrencesQuery: (
    input: () => { range?: { start: string } },
    options?: () => { enabled?: boolean }
  ) => {
    createEffect(() => {
      const start = input().range?.start;
      if (!start || options?.().enabled === false) return;
      mocks.requestedRanges.push(start);
      mocks.liveRanges.add(start);
      onCleanup(() => mocks.liveRanges.delete(start));
    });
    return {};
  },
  createCalendarOccurrenceQueryRange: (start: Date, end: Date) => ({
    start: start.toISOString(),
    end: end.toISOString(),
  }),
}));
vi.mock('./calendar-focus-target', () => ({
  CalendarFocusContextProvider: (props: { children: JSX.Element }) =>
    props.children,
}));
vi.mock('./calendar-target', () => ({
  createCalendarFocusTarget: () => () => undefined,
}));
vi.mock('./calendar-target-request', () => ({
  createCalendarTargetAim: () => ({
    target: () => undefined,
    aimAt: vi.fn(),
  }),
}));
vi.mock('./calendar-view-skeleton', () => ({
  CalendarViewSkeleton: () => null,
}));
vi.mock('./components/Workspace', () => ({ Workspace: () => null }));

import { CalendarView } from './calendar-view';

function openCalendar() {
  render(() => <CalendarView route={{ id: 'view-calendar' }} />);
}

describe('floating composer pane placement', () => {
  it('fits a narrow pane and keeps a bottom-edge anchor inside its visible bounds', () => {
    const boundary = document.createElement('div');
    boundary.getBoundingClientRect = () => new DOMRect(120, 80, 320, 300);
    const surface = document.createElement('div');
    surface.getBoundingClientRect = () => new DOMRect(0, 0, 476, 400);
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      }
    );

    createRoot((dispose) => {
      const placement = createCalendarPanelPlacement({
        kind: 'composer',
        boundary: () => boundary,
        dock: () => undefined,
        surface: () => surface,
        anchor: () => new DOMRect(425, 360, 10, 10),
        pinned: () => false,
        disabled: () => false,
        onPin: () => {},
        onUnpin: () => {},
      });

      expect(placement.maxWidth()).toBe(288);
      expect(placement.maxHeight()).toBe(268);
      expect(placement.anchorRect().y).toBe(96);
      dispose();
    });
  });
});

beforeEach(() => {
  mocks.markRead.mockClear();
  mocks.setSearch.mockClear();
  mocks.isInlinePreview = false;
  mocks.contentParams = undefined;
  mocks.searchEventId = '';
  mocks.searchOccurrenceKey = '';
  mocks.searchStartDate = '';
  mocks.requestedRanges = [];
  mocks.liveRanges.clear();
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe('marking an event read when Calendar lands on it', () => {
  it('marks the event a link opened, keeping the link in the URL', () => {
    mocks.searchEventId = 'event';
    openCalendar();

    mocks.focusEvent('event');

    expect(mocks.markRead).toHaveBeenCalledExactlyOnceWith(
      mocks.notificationSource,
      { type: 'calendar_event', id: 'event' }
    );
    expect(mocks.setSearch).not.toHaveBeenCalled();
  });

  it('leaves the read to the row that opened the event', () => {
    mocks.searchEventId = 'event';
    mocks.contentParams = { eventId: 'event', focusRequestId: 1 };
    openCalendar();

    mocks.focusEvent('event');

    expect(mocks.markRead).not.toHaveBeenCalled();
  });

  it("leaves the read to Home's row in its inline calendar", () => {
    mocks.searchEventId = 'event';
    mocks.isInlinePreview = true;
    openCalendar();

    mocks.focusEvent('event');

    expect(mocks.markRead).not.toHaveBeenCalled();
  });

  it('marks the copy a link resolved to and names it in the URL', () => {
    mocks.searchEventId = 'another-copy';
    openCalendar();

    mocks.focusEvent('own-copy');

    expect(mocks.markRead).toHaveBeenCalledExactlyOnceWith(
      mocks.notificationSource,
      { type: 'calendar_event', id: 'own-copy' }
    );
    expect(mocks.setSearch).toHaveBeenCalledWith(
      { eventId: 'own-copy' },
      { mode: 'replace', history: 'replace' }
    );
  });

  it('marks each event selected after the landing', () => {
    mocks.searchEventId = 'event';
    mocks.contentParams = { eventId: 'event', focusRequestId: 1 };
    openCalendar();
    mocks.focusEvent('event');

    mocks.focusEvent('next-event');

    expect(mocks.markRead).toHaveBeenCalledExactlyOnceWith(
      mocks.notificationSource,
      { type: 'calendar_event', id: 'next-event' }
    );
  });
});

it('matches the phone width compensation against the grid hierarchy', () => {
  const dom = document.implementation.createHTMLDocument();
  dom.documentElement.dataset.touchDevice = 'true';
  // Page wraps CalendarGridHost, which supplies the inner .calendar-view.
  dom.body.innerHTML =
    '<div class="calendar-view-content"><div class="phone-time-page"><div class="calendar-view"><div class="fc"></div></div></div></div>';
  const page = dom.querySelector('.phone-time-page');
  if (!page) throw new Error('Phone page missing');
  const style = document.createElement('style');
  style.textContent = readFileSync(
    'src/features/calendar/calendar-phone-grid.css',
    'utf8'
  );
  document.head.append(style);
  try {
    let compensation: CSSStyleRule | undefined;
    for (const media of style.sheet?.cssRules ?? []) {
      if (!(media instanceof CSSMediaRule)) continue;
      for (const rule of media.cssRules) {
        if (
          rule instanceof CSSStyleRule &&
          rule.selectorText.includes('.phone-time-page')
        )
          compensation = rule;
      }
    }
    if (!compensation) throw new Error('Phone width compensation missing');
    expect(page.matches(compensation.selectorText)).toBe(true);
  } finally {
    style.remove();
  }
});

const cachedEvent: CalendarEvent = {
  id: 'month-event',
  eventId: 'month-event',
  occurrenceKey: '2026-11-02T09:00:00Z',
  isCancelled: false,
  isReadOnly: false,
  attendees: [],
  guestPolicy: {
    canModify: false,
    canInviteOthers: false,
    canSeeOtherGuests: false,
  },
  viewerCan: {
    editDetails: false,
    inviteGuests: false,
    organize: false,
    removeGuests: false,
    rsvp: false,
    setGuestPolicy: false,
  },
  sourceCalendarIds: [],
  recurrenceLines: [],
  title: 'Planning',
  start: '2026-11-02T09:00:00Z',
  end: '2026-11-02T10:00:00Z',
  allDay: false,
  calendar: { id: 'calendar', name: 'Calendar', color: '#517be6' },
  visibleCalendars: [],
};

describe('phone Month presentation', () => {
  const event = cachedEvent;
  it('keeps timed titles without time labels in the fixed weekday columns', () => {
    const days = Array.from({ length: 7 }, (_, index) => ({
      date: new Date(2026, 10, 2 + index),
      events: index === 0 ? [event] : [],
    }));
    const { container } = render(() => (
      <MonthGrid
        weeks={[layoutPhoneMonthWeek(days, 3)]}
        month={days[0].date}
        today={days[0].date}
        selected={undefined}
        capacity={3}
        cardRef={() => {}}
        isSupported={() => true}
        onPick={() => {}}
      />
    ));
    expect(container.querySelector('.phone-month-bar')?.textContent).toBe(
      'Planning'
    );
    expect(container.querySelector('.calendar-event-time')).toBeNull();
    const weekdays = container.querySelector<HTMLElement>(
      '.phone-month-weekdays'
    );
    expect(weekdays?.children.length).toBe(7);
    expect(weekdays?.style.gridTemplateColumns).toBe(
      'repeat(7, minmax(0, 1fr))'
    );
    const style = document.createElement('style');
    style.textContent = readFileSync(
      'src/features/calendar-view/components/month/month-grid.css',
      'utf8'
    );
    document.head.append(style);
    try {
      expect(
        Array.from(style.sheet?.cssRules ?? []).find(
          (rule) =>
            rule instanceof CSSStyleRule &&
            rule.selectorText === '.phone-month-weekdays'
        )?.cssText
      ).toContain('font-size: var(--text-xs)');
    } finally {
      style.remove();
    }
  });

  it('keeps the day buttons and their focus when the events change', () => {
    const days = (events: CalendarEvent[]) =>
      Array.from({ length: 7 }, (_, index) => ({
        date: new Date(2026, 10, 2 + index),
        events: index === 0 ? events : [],
      }));
    const [weeks, setWeeks] = createSignal([layoutPhoneMonthWeek(days([]), 3)]);
    const { container } = render(() => (
      <MonthGrid
        weeks={weeks()}
        month={new Date(2026, 10, 2)}
        today={new Date(2026, 10, 2)}
        selected={undefined}
        capacity={3}
        cardRef={() => {}}
        isSupported={() => true}
        onPick={() => {}}
      />
    ));
    const day = container.querySelector<HTMLButtonElement>(
      '[data-date="2026-11-02"]'
    );
    day?.focus();

    setWeeks([layoutPhoneMonthWeek(days([event]), 3)]);

    expect(container.querySelector('[data-date="2026-11-02"]')).toBe(day);
    expect(document.activeElement).toBe(day);
  });

  it('keeps the day-sheet title noninteractive while preserving event and create actions', async () => {
    vi.stubGlobal('scrollTo', vi.fn());
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        disconnect() {}
      }
    );
    const select = vi.fn();
    const create = vi.fn();
    render(() => (
      <MonthDaySheet
        open
        date={new Date(2026, 10, 2)}
        events={[
          event,
          {
            ...event,
            id: 'override-event',
            title: 'Override',
            calendar: { ...event.calendar, color: '#b24499' },
          },
          {
            ...event,
            id: 'fallback-event',
            title: 'Fallback',
            calendar: DEFAULT_CALENDAR_SOURCE,
          },
        ]}
        timeFormat="24-hour"
        tasks={{
          isOverdue: () => false,
          canComplete: () => false,
          complete: () => {},
          open: () => {},
        }}
        onOpenChange={() => {}}
        onCreate={create}
        onSelect={select}
        onOpenTask={() => {}}
      />
    ));
    const title = await screen.findByRole('heading', {
      name: 'Mon, November 2',
    });
    expect(title.closest('button')).toBeNull();
    expect(screen.getByRole('dialog').classList.contains('bg-menu')).toBe(true);
    expect(screen.queryByRole('button', { name: 'Open day view' })).toBeNull();
    const eventRow = screen.getByRole('button', { name: /Planning/ });
    expect(eventRow.textContent).toContain('09:00');
    expect(eventRow.classList.contains('calendar-agenda-event')).toBe(false);
    expect(eventRow.classList.contains('text-ink')).toBe(true);
    expect(eventRow.querySelector('.text-ink-muted')?.textContent).toContain(
      '09:00 – 10:00'
    );
    const dot = eventRow.querySelector<HTMLElement>(
      '[aria-hidden="true"] span'
    );
    expect(dot?.classList.contains('border')).toBe(false);
    expect(dot?.style.backgroundColor).toBe('rgb(81, 123, 230)');
    const overrideDot = screen
      .getByRole('button', { name: /Override/ })
      .querySelector<HTMLElement>('[aria-hidden="true"] span');
    expect(overrideDot?.style.backgroundColor).toBe('rgb(178, 68, 153)');
    const fallbackDot = screen
      .getByRole('button', { name: /Fallback/ })
      .querySelector<HTMLElement>('[aria-hidden="true"] span');
    expect(fallbackDot?.getAttribute('style')).toContain(
      'background-color: var(--color-accent)'
    );
    fireEvent.click(eventRow);
    expect(select).toHaveBeenCalledWith(event, eventRow, true);
    select.mockClear();
    fireEvent.click(eventRow, { detail: 1 });
    expect(select).toHaveBeenCalledWith(event, eventRow, false);
    fireEvent.click(
      screen.getByRole('button', { name: 'Create event on selected day' })
    );
    expect(create).toHaveBeenCalledOnce();
  });
});

describe('phone time-grid spacing', () => {
  it('retains the two-lane Week cap and sends a third all-day event to overflow', () => {
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      }
    );
    let handle: CalendarGridHandle | undefined;
    const { container } = render(() => (
      <CalendarGrid
        initialDate={new Date(2026, 10, 2)}
        events={[]}
        eventsById={new Map()}
        settings={{
          initialView: 'timeGridWeek',
          compactAllDaySlot: true,
          showWeekends: true,
          weekStartsOn: 1,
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
      </CalendarGrid>
    ));
    const api = handle?.api();
    if (!api) throw new Error('Calendar did not mount');
    const host = container.querySelector<HTMLElement>('.calendar-view-host');
    expect(host?.style.getPropertyValue('--calendar-all-day-max-height')).toBe(
      '48px'
    );
    for (let index = 0; index < 3; index++) {
      api.addEvent({
        id: `event-${index}`,
        title: `Event ${index}`,
        start: '2026-11-02',
        end: '2026-11-03',
        allDay: true,
      });
      const overflow = container.querySelector('.fc-daygrid-more-link');
      if (index < 2) expect(overflow).toBeNull();
      else expect(overflow).not.toBeNull();
    }
    api.removeAllEvents();
    expect(container.querySelector('.fc-daygrid-more-link')).toBeNull();
    expect(host?.style.getPropertyValue('--calendar-all-day-max-height')).toBe(
      '48px'
    );
  });
  it.each([
    [
      'timeGridWeek',
      '--calendar-all-day-min-height',
      'var(--calendar-all-day-max-height)',
    ],
    ['timeGridThreeDay', 'height', '2rem'],
  ])('applies the phone-only spacing to %s', (view, property, value) => {
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        disconnect() {}
      }
    );
    document.documentElement.dataset.touchDevice = 'true';
    const wrapper = document.createElement('div');
    wrapper.className = 'calendar-view';
    const element = document.createElement('div');
    wrapper.append(element);
    document.body.append(wrapper);
    const style = document.createElement('style');
    style.textContent = readFileSync(
      'src/features/calendar/calendar-phone-grid.css',
      'utf8'
    );
    document.head.append(style);
    const grid = new Calendar(element, {
      plugins: [timeGridPlugin],
      initialView: view,
      initialDate: '2026-11-02',
      views: { timeGridThreeDay: { type: 'timeGrid', duration: { days: 3 } } },
    });
    try {
      grid.render();
      const rules = Array.from(style.sheet?.cssRules ?? [])
        .filter((rule): rule is CSSMediaRule => rule instanceof CSSMediaRule)
        .flatMap((media) => Array.from(media.cssRules))
        .filter((rule): rule is CSSStyleRule => rule instanceof CSSStyleRule);
      const spacing = rules.find(
        (rule) =>
          rule.style.getPropertyValue(property) === value &&
          wrapper.querySelector(rule.selectorText)
      );
      expect(spacing).toBeDefined();
      if (!spacing) throw new Error('Phone spacing rule missing');
      expect(style.sheet?.cssRules[0].cssText).toContain('max-width: 639px');
      for (const other of ['timeGridDay', 'timeGridWeek', 'timeGridThreeDay']) {
        grid.changeView(other);
        expect(!!wrapper.querySelector(spacing.selectorText)).toBe(
          other === view
        );
      }
      delete document.documentElement.dataset.touchDevice;
      expect(wrapper.querySelector(spacing.selectorText)).toBeNull();
    } finally {
      grid.destroy();
      wrapper.remove();
      style.remove();
      delete document.documentElement.dataset.touchDevice;
    }
  });
});

describe('stationary phone time axis', () => {
  it('retains measured hour labels while the pager changes its active grid', async () => {
    vi.useFakeTimers();
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        disconnect() {}
      }
    );
    const viewport = document.createElement('div');
    const root = document.createElement('div');
    root.className = 'snap-pager-page';
    root.innerHTML =
      '<div class="fc-timegrid"><div class="fc-scroller-harness-liquid"><div class="fc-scroller"><div class="fc-timegrid-slot-label-cushion">9am</div><div class="fc-timegrid-now-indicator-line"><span class="calendar-now-time">9:30</span></div></div></div></div>';
    const scroller = root.querySelector<HTMLElement>('.fc-scroller')!;
    const label = root.querySelector<HTMLElement>(
      '.fc-timegrid-slot-label-cushion'
    )!;
    Object.defineProperty(scroller, 'clientHeight', { value: 200 });
    scroller.getBoundingClientRect = () => new DOMRect(0, 80, 300, 200);
    viewport.getBoundingClientRect = () => new DOMRect(0, 0, 350, 400);
    label.getBoundingClientRect = () => new DOMRect(0, 120, 46, 14);
    const now = root.querySelector<HTMLElement>(
      '.fc-timegrid-now-indicator-line'
    )!;
    now.getBoundingClientRect = () => new DOMRect(46, 140, 300, 1);
    Object.defineProperty(now, 'getClientRects', {
      value: () => [now.getBoundingClientRect()],
    });
    const [paused, setPaused] = createSignal(false);
    let axis!: ReturnType<typeof createMobileGridAxis>;
    const mountedAxis = render(() => {
      axis = createMobileGridAxis(
        () => root,
        () => viewport,
        paused
      );
      return (
        <MobileCalendarGridAxis
          root={() => root}
          viewport={() => viewport}
          paused={paused}
        />
      );
    });
    await vi.advanceTimersByTimeAsync(20);
    const labels = axis.state.labels;
    expect(labels[0].text).toBe('9am');
    const line = mountedAxis.container.querySelector(
      '[data-calendar-current-time-line]'
    );
    expect(line).toBeNull();
    setPaused(true);
    label.textContent = '10am';
    scroller.scrollTop = 300;
    scroller.dispatchEvent(new Event('scroll'));
    await vi.advanceTimersByTimeAsync(40);
    expect(axis.state.labels).toBe(labels);
    expect(axis.state.labels[0].text).toBe('9am');
    expect(axis.state.scrollTop).toBe(300);
    setPaused(false);
    await vi.advanceTimersByTimeAsync(20);
    expect(axis.state.labels[0].text).toBe('10am');
    expect(axis.state.scrollTop).toBe(300);
  });
});

describe('bounded calendar preload window', () => {
  it('keeps every mounted safety-edge frame laid out before a fast swipe reaches it', () => {
    const pager = createSnapPager();
    const { container } = render(() => (
      <SnapPager.Root controller={pager}>
        <For each={pager.pages()}>
          {(page) => (
            <SnapPager.Page page={page}>
              <div data-calendar-frame={page.position()} />
            </SnapPager.Page>
          )}
        </For>
      </SnapPager.Root>
    ));
    const frames = container.querySelectorAll('[data-calendar-frame]');
    expect(frames).toHaveLength(7);
    frames.forEach((frame) =>
      expect(frame.parentElement?.style.contentVisibility).not.toBe('hidden')
    );
  });

  it.each([-1, 1])(
    'keeps three data-only ranges ahead across thirty moving pages (%s)',
    async (direction) => {
      vi.useFakeTimers();
      const viewport = document.createElement('div');
      Object.defineProperty(viewport, 'clientWidth', { value: 100 });
      viewport.getBoundingClientRect = () => new DOMRect(0, 0, 100, 0);
      let pager!: ReturnType<typeof useCalendarPager>;
      function Pages() {
        pager = useCalendarPager();
        return <CalendarPagePreloads ready={() => true} />;
      }
      render(() => (
        <CalendarPagerContextProvider
          initialView="timeGridDay"
          initialDate={new Date(2026, 10, 15)}
          showWeekends={() => true}
          weekStartsOn={() => 0}
          onNavigate={() => {}}
          onViewChange={() => {}}
        >
          <Pages />
        </CalendarPagerContextProvider>
      ));
      const detach = pager.pager.attachViewport(viewport);
      const base = viewport.scrollLeft;
      try {
        for (let step = 1; step <= 30; step++) {
          viewport.scrollLeft = base + direction * step * 100;
          viewport.dispatchEvent(new Event('scroll'));
          await vi.advanceTimersByTimeAsync(16);
          const ahead = new Date(2026, 10, 15 + direction * (step + 6));
          expect(mocks.liveRanges.has(ahead.toISOString())).toBe(true);
          expect(mocks.liveRanges.size).toBeLessThanOrEqual(10);
          expect(pager.pager.pages()).toHaveLength(7);
        }
        viewport.dispatchEvent(new Event('touchstart'));
        const landing = pager.pager.position() + direction * 12;
        const left = base + landing * 100;
        viewport.scrollLeft = left;
        viewport.dispatchEvent(new Event('scroll'));
        await vi.advanceTimersByTimeAsync(16);
        expect(viewport.scrollLeft).toBe(left);
        expect(pager.pager.position()).toBe(landing);
        expect(pager.pager.phase()).toBe('scrolling');
        const ahead = new Date(2026, 10, 15 + landing + direction * 6);
        expect(mocks.liveRanges.has(ahead.toISOString())).toBe(true);
        const old = new Date(2026, 10, 15 - direction * 5);
        expect(mocks.liveRanges.has(old.toISOString())).toBe(false);
      } finally {
        detach();
      }
    }
  );
});

describe('the URL of details that followed a moved event', () => {
  const FROM = '2026-11-28T15:00:00+00:00';

  it('drops a link’s locator for the occurrence the move replaced', () => {
    mocks.searchEventId = 'event';
    mocks.searchOccurrenceKey = FROM;
    openCalendar();
    mocks.focusEvent('event');

    mocks.focusEvent('event', '2026-11-28T16:00:00+00:00');

    expect(mocks.setSearch).toHaveBeenCalledExactlyOnceWith(
      { eventId: 'event' },
      { mode: 'replace', history: 'replace' }
    );
  });

  it('drops a Home row’s dates, which carry no occurrence key', () => {
    mocks.searchEventId = 'event';
    mocks.searchStartDate = '2026-11-28';
    openCalendar();
    mocks.focusEvent('event');

    mocks.focusEvent('event', '2026-11-29T16:00:00+00:00');

    expect(mocks.setSearch).toHaveBeenCalledExactlyOnceWith(
      { eventId: 'event' },
      { mode: 'replace', history: 'replace' }
    );
  });

  it('keeps the URL of details opened from the grid, which names only the event', () => {
    mocks.searchEventId = 'event';
    openCalendar();
    mocks.focusEvent('event');

    mocks.focusEvent('event', '2026-11-29T16:00:00+00:00');

    expect(mocks.setSearch).not.toHaveBeenCalled();
  });

  it('leaves the event’s notifications alone when a move made elsewhere lands', () => {
    mocks.searchEventId = 'event';
    openCalendar();
    mocks.focusEvent('event');
    mocks.markRead.mockClear();

    mocks.focusEvent('event', '2026-11-29T16:00:00+00:00', true);

    expect(mocks.markRead).not.toHaveBeenCalled();
  });

  it('leaves the event’s notifications alone when a move made elsewhere lands before a link’s aim', () => {
    mocks.searchEventId = 'event';
    openCalendar();

    mocks.focusEvent('event', '2026-11-29T16:00:00+00:00', true);
    expect(mocks.markRead).not.toHaveBeenCalled();

    mocks.focusEvent('event');
    expect(mocks.markRead).toHaveBeenCalledExactlyOnceWith(
      mocks.notificationSource,
      { type: 'calendar_event', id: 'event' }
    );
  });

  it('marks the event read when the person’s own move lands', () => {
    mocks.searchEventId = 'event';
    openCalendar();
    mocks.focusEvent('event');
    mocks.markRead.mockClear();

    mocks.focusEvent('event', '2026-11-29T16:00:00+00:00');

    expect(mocks.markRead).toHaveBeenCalledExactlyOnceWith(
      mocks.notificationSource,
      { type: 'calendar_event', id: 'event' }
    );
  });

  it('keeps a link’s locator for the occurrence it still names', () => {
    mocks.searchEventId = 'event';
    mocks.searchOccurrenceKey = FROM;
    openCalendar();
    mocks.focusEvent('event');

    mocks.focusEvent('event', FROM);

    expect(mocks.setSearch).not.toHaveBeenCalled();
  });
});

describe('real calendar page lifecycle', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      }
    );
  });

  it.each(['timeGridDay', 'timeGridWeek', 'dayGridMonth'] as const)(
    'keeps the %s grid mounted and vertically scrollable through noisy trackpad momentum',
    async (view) => {
      const pager = createSnapPager();
      let viewport!: HTMLDivElement;
      const { container } = render(() => (
        <div ref={viewport}>
          <CalendarPageRenderer
            date={new Date(2026, 10, 1)}
            dateInfo={calendarPageDateInfo(new Date(2026, 10, 1), view, {
              weekStartsOn: 0,
              showWeekends: true,
              phone: false,
            })}
            interactive={pager.phase() === 'idle'}
            initialScrollTop={240}
            events={[]}
            eventsById={new Map()}
            settings={{
              initialView: view,
              showWeekends: true,
              weekStartsOn: 0,
              timeFormat: '24-hour',
              useNarrowDayHeaders: false,
              useNarrowEventContent: false,
            }}
            selection={{ color: 'blue' }}
          />
        </div>
      ));
      Object.defineProperty(viewport, 'clientWidth', { value: 1000 });
      viewport.getBoundingClientRect = () => new DOMRect(0, 0, 1000, 800);
      const detach = pager.attachViewport(viewport);
      try {
        await vi.advanceTimersByTimeAsync(100);
        const scroller = container.querySelector<HTMLElement>(
          '.fc-scroller-liquid-absolute'
        );
        if (!scroller) throw new Error('Interactive grid scroller missing');
        scroller.scrollTop = 240;
        for (const [deltaX, deltaY] of [
          [0.6, 0.2],
          [0.3, 3],
          [-0.2, 5],
          [0.5, 4],
          [0.1, 2],
          [0.25, 0.1],
        ]) {
          const event = new WheelEvent('wheel', {
            deltaX,
            deltaY,
            deltaMode: 0,
            bubbles: true,
            cancelable: true,
          });
          scroller.dispatchEvent(event);
          // jsdom has no native wheel scrolling. Apply the default action only
          // while the actual FullCalendar scroll owner survives dispatch.
          if (!event.defaultPrevented && scroller.isConnected)
            scroller.scrollTop += deltaY;
          expect(event.defaultPrevented).toBe(false);
          expect(scroller.isConnected).toBe(true);
          await vi.advanceTimersByTimeAsync(16);
        }
        await vi.advanceTimersByTimeAsync(500);
        expect(scroller.scrollTop).toBeCloseTo(254.3);
        expect(pager.position()).toBe(0);
        expect(pager.fractionalPosition()).toBe(0);
        expect(pager.phase()).toBe('idle');
      } finally {
        detach();
      }
    }
  );
  it('retargets a moving page without rebuilding its real grid', async () => {
    const rendered = vi.spyOn(Calendar.prototype, 'render');
    const [interactive, setInteractive] = createSignal(false);
    const [date, setDate] = createSignal(new Date(2026, 10, 1));
    let handle: CalendarPageRenderHandle | undefined;
    const { container } = render(() => (
      <CalendarPageRenderer
        date={date()}
        dateInfo={calendarPageDateInfo(date(), 'timeGridDay', {
          weekStartsOn: 0,
          showWeekends: true,
          phone: false,
        })}
        interactive={interactive()}
        initialScrollTop={240}
        events={[]}
        eventsById={new Map()}
        settings={{
          initialView: 'timeGridDay',
          showWeekends: true,
          weekStartsOn: 0,
          timeFormat: '24-hour',
          useNarrowDayHeaders: false,
          useNarrowEventContent: false,
        }}
        selection={{ color: 'blue' }}
      >
        {(value) => {
          handle = value;
          return null;
        }}
      </CalendarPageRenderer>
    ));
    for (let day = 1; day <= 30; day++) {
      setDate(new Date(2026, 10, day));
      expect(handle?.dateInfo().start.getDate()).toBe(day);
    }
    setInteractive(true);
    setInteractive(false);
    await vi.advanceTimersByTimeAsync(100);
    expect(rendered).toHaveBeenCalledTimes(1);
    expect(handle?.api()?.getDate()).toEqual(new Date(2026, 10, 30));
    expect(container.querySelectorAll('.fc')).toHaveLength(1);
    rendered.mockRestore();
  });

  it('preserves the same grid and scroll position through gesture ownership changes', async () => {
    const [interactive, setInteractive] = createSignal(true);
    const [date, setDate] = createSignal(new Date(2026, 10, 1));
    let handle: CalendarPageRenderHandle | undefined;
    const { container } = render(() => (
      <CalendarPageRenderer
        date={date()}
        dateInfo={calendarPageDateInfo(date(), 'timeGridDay', {
          weekStartsOn: 0,
          showWeekends: true,
          phone: false,
        })}
        interactive={interactive()}
        initialScrollTop={240}
        events={[]}
        eventsById={new Map()}
        settings={{
          initialView: 'timeGridDay',
          showWeekends: true,
          weekStartsOn: 0,
          timeFormat: '24-hour',
          useNarrowDayHeaders: false,
          useNarrowEventContent: false,
        }}
        selection={{ color: 'blue' }}
      >
        {(value) => {
          handle = value;
          return null;
        }}
      </CalendarPageRenderer>
    ));
    await vi.advanceTimersByTimeAsync(100);
    expect(handle?.api()?.getDate()).toEqual(new Date(2026, 10, 1));
    expect(container.querySelectorAll('.fc')).toHaveLength(1);
    const interactiveRoot = handle?.element();
    expect(interactiveRoot?.classList.contains('calendar-view-host')).toBe(
      true
    );
    setInteractive(false);
    expect(handle?.element()).toBe(interactiveRoot);
    setDate(new Date(2026, 11, 5));
    expect(handle?.api()?.getDate()).toEqual(new Date(2026, 11, 5));
    expect(container.querySelectorAll('.fc-timegrid-slots')).toHaveLength(1);
    setInteractive(true);
    await vi.advanceTimersByTimeAsync(100);
    expect(handle?.api()?.getDate()).toEqual(new Date(2026, 11, 5));
    expect(
      container.querySelector('.fc-scroller-harness-liquid > .fc-scroller')
        ?.scrollTop
    ).toBe(240);
  });
});
