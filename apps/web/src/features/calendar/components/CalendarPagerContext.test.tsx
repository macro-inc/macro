import { WheelColumn } from '@components/app/mobile/wheel-picker/WheelPicker';
import { WHEEL_ROW_HEIGHT } from '@components/app/mobile/wheel-picker/wheel-values';
import { useHotKeyRoot } from '@core/hotkey/hotkeys';
import { setActiveScope, setPressedKeys } from '@core/hotkey/state';
import { Calendar, type DatesSetArg } from '@fullcalendar/core';
import dayGridPlugin from '@fullcalendar/daygrid';
import timeGridPlugin from '@fullcalendar/timegrid';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createSnapPager } from '@ui/components/SnapPager/SnapPager';
import {
  createComputed,
  createRoot,
  createSignal,
  onCleanup,
  onMount,
} from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { CalendarLoadingSkeleton } from '../../calendar-view/components/CalendarLoadingSkeleton';
import { createPhoneMonth } from '../../calendar-view/primitives/create-phone-month';
import { calendarPageRange, phoneMonthRange } from '../core/page-range';
import { useCalendarHotkeys } from '../hooks/use-calendar-hotkeys';
import {
  agendaWindow,
  agendaWindowIndices,
  clipAgendaWindow,
} from '../primitives/agenda-window';
import { createAgendaNavigation } from '../primitives/create-agenda-navigation';
import { createMonthWheelPicker } from '../primitives/create-month-wheel-picker';
import type { CalendarGridPeriodView } from '../types';
import {
  CalendarPagerContextProvider,
  useCalendarPager,
} from './CalendarPagerContext';

const device = vi.hoisted(() => ({ touch: true }));
vi.mock('@core/mobile/isTouchDevice', () => ({
  isTouchDevice: () => device.touch,
}));
afterEach(() => {
  device.touch = true;
});

function mountCalendar(
  view: CalendarGridPeriodView = 'timeGridDay',
  restored?: {
    date: Date;
    scrollTop: number;
    laidOut?: boolean;
    loading?: boolean;
  }
) {
  const element = document.createElement('div');
  let laidOut = restored?.laidOut !== false;
  let pagerContext: ReturnType<typeof useCalendarPager>;
  const pages = new Map<
    number,
    { calendar: Calendar; element: HTMLDivElement }
  >();
  const viewport = document.createElement('div');
  Object.defineProperty(viewport, 'clientWidth', {
    value: 100,
    configurable: true,
  });
  viewport.getBoundingClientRect = () => new DOMRect(0, 0, 100, 0);
  viewport.scrollTo = vi.fn(
    (options?: ScrollToOptions | number, _y?: number) => {
      if (typeof options === 'object')
        viewport.scrollLeft = options.left ?? viewport.scrollLeft;
    }
  );
  let detachViewport: () => void;
  const scrollToTime = vi.fn();

  function Controls() {
    const pager = useCalendarPager();
    pagerContext = pager;
    onMount(() => {
      for (const page of pager.pager.pages()) {
        const id = page.key;
        const child = document.createElement('div');
        element.append(child);
        const [dateInfo, setDateInfo] = createSignal<DatesSetArg>();
        const calendar = new Calendar(child, {
          plugins: [timeGridPlugin, dayGridPlugin],
          initialView: view,
          views: {
            timeGridThreeDay: { type: 'timeGrid', duration: { days: 3 } },
          },
          datesSet: setDateInfo,
        });
        calendar.render();
        const scroller = child.querySelector<HTMLElement>(
          '.fc-timegrid .fc-scroller-harness-liquid > .fc-scroller'
        );
        if (scroller) {
          Object.defineProperty(scroller, 'clientHeight', {
            configurable: true,
            get: () => (laidOut ? 600 : 0),
          });
          Object.defineProperty(scroller, 'scrollHeight', {
            get: () => (laidOut ? 2000 : 0),
          });
          let scrollTop = 0;
          Object.defineProperty(scroller, 'scrollTop', {
            get: () => scrollTop,
            set: (value: number) => {
              scrollTop = laidOut ? value : 0;
            },
          });
        }
        vi.spyOn(calendar, 'scrollToTime').mockImplementation(scrollToTime);
        pages.set(id, { calendar, element: child });
        const unregister = pager.registerPage({
          id,
          api: () => calendar,
          dateInfo,
          element: () => child,
          data: {
            range: () => undefined,
            events: () => [],
            visibleEvents: () => [],
            eventsById: () => new Map(),
            isLoading: () => restored?.loading ?? false,
            isSyncing: () => false,
            get occurrencesQuery(): never {
              throw new Error('Date navigation must not read occurrences');
            },
          },
        });
        onCleanup(() => {
          unregister();
          pages.delete(id);
          calendar.destroy();
        });
      }
      detachViewport = pager.pager.attachViewport(viewport);
      onCleanup(() => detachViewport());
    });
    return (
      <>
        <CalendarLoadingSkeleton
          element={pager.activePage()?.element()}
          dateInfo={pager.activeDateInfo()}
          loading={restored?.loading ?? false}
          disabled={false}
        />
        <button onClick={pager.navigateToToday}>Today</button>
        <button onClick={() => pager.navigateToDate(new Date(2026, 10, 5))}>
          Another date
        </button>
        <button onClick={pager.nextPeriod}>Next period</button>
        {element}
      </>
    );
  }

  render(() => (
    <CalendarPagerContextProvider
      initialView={view}
      initialDate={restored?.date}
      initialScrollTop={restored?.scrollTop}
      showWeekends={() => true}
      weekStartsOn={() => 0}
      onNavigate={() => {}}
      onViewChange={() => {}}
    >
      <Controls />
    </CalendarPagerContextProvider>
  ));
  return {
    calendar: () => {
      const api = pagerContext.activePage()?.api();
      if (!api) throw new Error('Active calendar missing');
      return api;
    },
    pager: () => pagerContext,
    pages,
    viewport,
    scrollToTime,
    revealGrids: () => {
      laidOut = true;
    },
  };
}

beforeEach(() => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
  vi.useFakeTimers();
  vi.setSystemTime(new Date(2026, 10, 1, 13, 45));
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe('page range week preference', () => {
  it.each(['timeGridWeek', 'dayGridMonth'] as const)(
    'updates %s planning without changing the selected date',
    (view) => {
      const [weekStartsOn, setWeekStartsOn] = createSignal<0 | 1>(0);
      let pager!: ReturnType<typeof useCalendarPager>;
      function Controls() {
        pager = useCalendarPager();
        return null;
      }
      render(() => (
        <CalendarPagerContextProvider
          initialView={view}
          initialDate={new Date(2026, 2, 1)}
          showWeekends={() => true}
          weekStartsOn={weekStartsOn}
          onNavigate={() => {}}
          onViewChange={() => {}}
        >
          <Controls />
        </CalendarPagerContextProvider>
      ));
      expect(pager.activeDateInfo().start).toEqual(new Date(2026, 2, 1));
      setWeekStartsOn(1);
      expect(pager.activeDate()).toEqual(new Date(2026, 2, 1));
      expect(pager.activeDateInfo().start).toEqual(new Date(2026, 1, 23));
      expect(pager.preloadRange(0).start).toEqual(new Date(2026, 1, 23));
    }
  );
});
describe('continuous virtual calendar track', () => {
  it.each([-1, 1])(
    'recycles seven logical pages through thirty moving periods in direction %s',
    async (direction) => {
      const { pager, viewport, pages } = mountCalendar('dayGridMonth');
      const base = viewport.scrollLeft;
      const slots = pager().pager.pages();
      expect(slots).toHaveLength(7);
      const identities = [...pages.values()].map(({ calendar }) => calendar);
      for (let step = 1; step <= 30; step++) {
        const left = viewport.scrollLeft + direction * 100;
        viewport.scrollLeft = left;
        viewport.dispatchEvent(new Event('scroll'));
        await vi.advanceTimersByTimeAsync(32);
        expect(pager().pager.position()).toBe(direction * step);
        expect(pager().navigationDate().getTime()).toBe(
          new Date(2026, 10 + direction * step, 1, 13, 45).getTime()
        );
        const assigned = slots
          .map((slot) => slot.position())
          .sort((a, b) => a - b);
        expect(assigned).toEqual(
          Array.from({ length: 7 }, (_, index) => direction * step - 3 + index)
        );
        for (const slot of slots) {
          expect(
            pager().pageDateInfo(slot.key).view.currentStart.getMonth()
          ).toBe(new Date(2026, 10 + slot.position(), 1).getMonth());
        }
        // A touch sequence can cross the physical edge before going idle.
        expect(viewport.scrollLeft).toBe(step === 17 ? base : left);
        expect(pager().pager.phase()).not.toBe('idle');
      }
      expect(pager().pager.pages()).toBe(slots);
      expect([...pages.values()].map(({ calendar }) => calendar)).toEqual(
        identities
      );
    }
  );

  it('updates the heading as the viewport centre crosses a fractional page', async () => {
    const { pager, viewport } = mountCalendar('dayGridMonth');
    const base = viewport.scrollLeft;
    viewport.scrollLeft = base + 49;
    viewport.dispatchEvent(new Event('scroll'));
    await vi.advanceTimersByTimeAsync(16);
    expect(pager().navigationDate().getMonth()).toBe(10);
    viewport.scrollLeft = base + 51;
    viewport.dispatchEvent(new Event('scroll'));
    await vi.advanceTimersByTimeAsync(16);
    expect(pager().navigationDate().getMonth()).toBe(11);
    expect(pager().pager.fractionalPosition()).toBeCloseTo(0.51);
    expect(viewport.scrollLeft).toBe(base + 51);
  });

  it('allows two native trackpad swipes with an overlapping momentum tail', async () => {
    device.touch = false;
    const { pager, viewport } = mountCalendar('dayGridMonth');
    const base = viewport.scrollLeft;
    for (const [delta, left] of [
      [70, 60],
      [30, 90],
      [9, 100],
      [65, 160],
      [24, 192],
      [8, 200],
    ]) {
      const wheel = new WheelEvent('wheel', {
        deltaX: delta,
        cancelable: true,
      });
      viewport.dispatchEvent(wheel);
      expect(wheel.defaultPrevented).toBe(false);
      viewport.scrollLeft = base + left;
      viewport.dispatchEvent(new Event('scroll'));
      await vi.advanceTimersByTimeAsync(16);
    }
    expect(pager().pager.position()).toBe(2);
    expect(pager().navigationDate().getMonth()).toBe(0);
    expect(viewport.scrollLeft).toBe(base + 200);
  });

  it('settles without scrollend and never recentres an ordinary swipe', async () => {
    const { pager, viewport } = mountCalendar('dayGridMonth');
    const left = viewport.scrollLeft + 100;
    viewport.scrollLeft = left;
    viewport.dispatchEvent(new Event('scroll'));
    await vi.advanceTimersByTimeAsync(800);
    expect(pager().pager.phase()).toBe('idle');
    expect(pager().pager.position()).toBe(1);
    expect(viewport.scrollLeft).toBe(left);
  });

  it('assigns every command synchronously without moving through intermediate ranges', () => {
    const { pager, viewport } = mountCalendar('dayGridMonth');
    const base = viewport.scrollLeft;
    pager().nextPeriod();
    expect(pager().pager.position()).toBe(1);
    expect(pager().navigationDate().getMonth()).toBe(11);
    expect(pager().pager.phase()).toBe('idle');
    pager().nextPeriod();
    expect(pager().pager.position()).toBe(2);
    expect(viewport.scrollLeft).toBe(base + 200);
    pager().previousPeriod();
    expect(pager().pager.position()).toBe(1);
    expect(pager().navigationDate().getMonth()).toBe(11);
  });

  it('does not depend on occurrence readiness when assigning a destination', () => {
    const { pager } = mountCalendar('timeGridDay', {
      date: new Date(2026, 10, 1),
      scrollTop: 0,
      loading: true,
    });
    pager().gotoDate(new Date(2026, 11, 20));
    expect(pager().navigationDate()).toEqual(new Date(2026, 11, 20));
    expect(pager().activeDateInfo().start.getDate()).toBe(20);
    expect(pager().activeData()?.isLoading()).toBe(true);
  });

  it('does not retain a recycled range in page data', async () => {
    const { pager, viewport } = mountCalendar('timeGridDay');
    const base = viewport.scrollLeft;
    viewport.scrollLeft = base + 900;
    viewport.dispatchEvent(new Event('scroll'));
    await vi.advanceTimersByTimeAsync(32);
    const current = pager().pager.position();
    for (const slot of pager().pager.pages()) {
      expect(pager().pageRange(slot.key).start.getDate()).toBe(
        1 + slot.position()
      );
    }
    expect(current).toBe(9);
  });
});

describe('view changes', () => {
  it('shows the new view on the date shown in one update, under its own trace', () => {
    const [view, setView] =
      createSignal<CalendarGridPeriodView>('timeGridWeek');
    const shown: string[] = [];
    let pager!: ReturnType<typeof useCalendarPager>;
    function Probe() {
      pager = useCalendarPager();
      createComputed(() => {
        const info = pager.activeDateInfo();
        shown.push(`${pager.periodView()} ${info.view.type}`);
      });
      return null;
    }
    render(() => (
      <CalendarPagerContextProvider
        initialView={view()}
        showWeekends={() => true}
        weekStartsOn={() => 0}
        onNavigate={() => {}}
        onViewChange={setView}
      >
        <Probe />
      </CalendarPagerContextProvider>
    ));
    pager.gotoDate(new Date(2027, 0, 14));
    expect(pager.viewTrace()).toBeUndefined();
    shown.length = 0;

    pager.changeView('dayGridMonth');

    expect(view()).toBe('dayGridMonth');
    expect(shown).toEqual(['dayGridMonth dayGridMonth']);
    expect(pager.activeDateInfo().view.currentStart.getMonth()).toBe(0);
    expect(pager.viewTrace()).toBeDefined();
    setView('timeGridDay');
    expect(pager.viewTrace()).toBeUndefined();
  });
});

describe('calendar navigation and vertical state', () => {
  it('jumps to a date and scrolls Today without losing its time request', async () => {
    const { pager, scrollToTime } = mountCalendar();
    pager().gotoDate(new Date(2027, 0, 14));
    expect(pager().activeDateInfo().view.currentStart.getFullYear()).toBe(2027);
    pager().navigateToToday();
    await vi.advanceTimersByTimeAsync(32);
    expect(pager().activeDateInfo().view.currentStart.getMonth()).toBe(10);
    expect(scrollToTime).toHaveBeenCalledWith({ minutes: 765 });
  });
  it('cancels a pending Today scroll when another date is selected', async () => {
    const { pager, scrollToTime } = mountCalendar();
    pager().navigateToToday();
    pager().gotoDate(new Date(2027, 0, 14));
    await vi.advanceTimersByTimeAsync(32);
    expect(scrollToTime).not.toHaveBeenCalled();
  });
  it('rejects date and period navigation while editing locks paging', () => {
    const { pager } = mountCalendar('dayGridMonth');
    pager().setPagingLocked(true);
    pager().navigateToDate(new Date(2026, 11, 1));
    pager().gotoDate(new Date(2027, 0, 1));
    pager().nextPeriod();
    expect(pager().navigationDate().getMonth()).toBe(10);
  });
  it('copies vertical scroll to every slot and retains it across date recycling and resize', () => {
    const { pager, pages, viewport } = mountCalendar();
    const scroller = pager()
      .activePage()
      ?.element()
      ?.querySelector<HTMLElement>(
        '.fc-timegrid .fc-scroller-harness-liquid > .fc-scroller'
      );
    if (!scroller) throw new Error('Missing active hour scroller');
    scroller.scrollTop = 340;
    scroller.dispatchEvent(new Event('scroll'));
    viewport.scrollLeft += 800;
    viewport.dispatchEvent(new Event('scroll'));
    pager().updateSize();
    for (const { element } of pages.values()) {
      expect(
        element.querySelector<HTMLElement>(
          '.fc-timegrid .fc-scroller-harness-liquid > .fc-scroller'
        )?.scrollTop
      ).toBe(340);
    }
  });
  it('restores the saved date and vertical position into every mounted grid', () => {
    const { pager, pages } = mountCalendar('timeGridDay', {
      date: new Date(2027, 4, 3),
      scrollTop: 240,
    });
    expect(pager().navigationDate().getTime()).toBe(
      new Date(2027, 4, 3).getTime()
    );
    for (const { element } of pages.values()) {
      expect(
        element.querySelector<HTMLElement>(
          '.fc-timegrid .fc-scroller-harness-liquid > .fc-scroller'
        )?.scrollTop
      ).toBe(240);
    }
  });
});

describe('deferred layout and native date requests', () => {
  it.each([
    ['dayGridMonth', new Date(2026, 11, 15)],
    ['timeGridWeek', new Date(2026, 10, 10)],
  ] as const)(
    'retains the exact selected date in an adjacent %s',
    async (view, date) => {
      const { pager } = mountCalendar(view);
      pager().navigateToDate(date);
      await vi.advanceTimersByTimeAsync(400);
      expect(pager().navigationDate()).toEqual(date);
      expect(pager().activeDateInfo().start <= date).toBe(true);
      expect(pager().activeDateInfo().end > date).toBe(true);
    }
  );
  it('starts a three-day date selection at the exact selected day', () => {
    const { pager } = mountCalendar('timeGridThreeDay');
    pager().navigateToDate(new Date(2026, 10, 5));
    expect(pager().navigationDate()).toEqual(new Date(2026, 10, 5));
    expect(pager().activeDateInfo().start.getDate()).toBe(5);
  });
  it('keeps a saved hour until initially hidden grids acquire geometry', () => {
    const { pager, pages, revealGrids } = mountCalendar('timeGridDay', {
      date: new Date(2027, 4, 3),
      scrollTop: 240,
      laidOut: false,
    });
    expect(pager().scrollTop()).toBe(240);
    revealGrids();
    pager().updateSize();
    for (const { element } of pages.values()) {
      expect(
        element.querySelector<HTMLElement>(
          '.fc-timegrid .fc-scroller-harness-liquid > .fc-scroller'
        )?.scrollTop
      ).toBe(240);
    }
  });

  it('uses the last date picked during native momentum immediately', async () => {
    const { pager, viewport } = mountCalendar('dayGridMonth');
    const base = viewport.scrollLeft;
    const left = base + 70;
    viewport.scrollLeft = left;
    viewport.dispatchEvent(new Event('scroll'));
    await vi.advanceTimersByTimeAsync(32);
    pager().gotoDate(new Date(2027, 4, 1));
    pager().gotoDate(new Date(2028, 2, 1));
    expect(viewport.scrollLeft).toBe(base);
    expect(pager().navigationDate()).toEqual(new Date(2028, 2, 1));
    await vi.advanceTimersByTimeAsync(800);
    expect(pager().navigationDate()).toEqual(new Date(2028, 2, 1));
    expect(pager().activeDateInfo().view.currentStart.getFullYear()).toBe(2028);
  });
});

describe('virtual track lifecycle', () => {
  it('executes a command after a stationary contact releases', async () => {
    const { pager, viewport } = mountCalendar('dayGridMonth');
    const origin = viewport.scrollLeft;
    viewport.dispatchEvent(new Event('touchstart'));
    pager().nextPeriod();
    window.dispatchEvent(new TouchEvent('touchend', { touches: [] }));
    await vi.advanceTimersByTimeAsync(800);
    expect(pager().pager.position()).toBe(1);
    expect(viewport.scrollLeft).toBe(origin + 100);
  });

  it('resumes alignment after a contact locks before moving and hides', async () => {
    let width = 100;
    const viewport = document.createElement('div');
    Object.defineProperty(viewport, 'clientWidth', { get: () => width });
    viewport.getBoundingClientRect = () => new DOMRect(0, 0, width, 0);
    const pager = createSnapPager();
    const detach = pager.attachViewport(viewport);
    try {
      const origin = viewport.scrollLeft;
      viewport.dispatchEvent(new Event('touchstart'));
      pager.setLocked(true);
      width = 0;
      viewport.scrollLeft = 0;
      pager.resize();
      pager.setLocked(false);
      window.dispatchEvent(new TouchEvent('touchend', { touches: [] }));
      await vi.advanceTimersByTimeAsync(500);
      width = 100;
      pager.resize();
      await vi.advanceTimersByTimeAsync(800);
      expect(viewport.scrollLeft).toBe(origin);
      viewport.scrollLeft = origin + 100;
      viewport.dispatchEvent(new Event('scroll'));
      await vi.advanceTimersByTimeAsync(32);
      expect(pager.position()).toBe(1);
    } finally {
      detach();
    }
  });

  it('does not let a new contact undo an already committed far date', async () => {
    const { pager, viewport } = mountCalendar('dayGridMonth');
    const origin = viewport.scrollLeft;
    viewport.dispatchEvent(new Event('touchstart'));
    viewport.scrollLeft = origin + 70;
    viewport.dispatchEvent(new Event('scroll'));
    pager().gotoDate(new Date(2030, 4, 1));
    window.dispatchEvent(new TouchEvent('touchend', { touches: [] }));
    viewport.dispatchEvent(new Event('touchstart'));
    viewport.scrollLeft = origin + 200;
    viewport.dispatchEvent(new Event('scroll'));
    window.dispatchEvent(new TouchEvent('touchend', { touches: [] }));
    await vi.advanceTimersByTimeAsync(800);
    expect(pager().navigationDate().getFullYear()).toBe(2030);
  });

  it('does not resume a queued command invalidated by a far-date settlement', async () => {
    const { pager, viewport } = mountCalendar('dayGridMonth');
    viewport.dispatchEvent(new Event('touchstart'));
    viewport.scrollLeft += 70;
    viewport.dispatchEvent(new Event('scroll'));
    pager().nextPeriod();
    pager().gotoDate(new Date(2030, 4, 1));
    window.dispatchEvent(new TouchEvent('touchend', { touches: [] }));
    await vi.advanceTimersByTimeAsync(800);
    expect(pager().navigationDate()).toEqual(new Date(2030, 4, 1));
    expect(Number.isFinite(viewport.scrollLeft)).toBe(true);
  });
  it('lets a later touch supersede a command queued during momentum', async () => {
    const { pager, viewport } = mountCalendar('dayGridMonth');
    const origin = viewport.scrollLeft;
    viewport.dispatchEvent(new Event('touchstart'));
    viewport.scrollLeft = origin + 70;
    viewport.dispatchEvent(new Event('scroll'));
    pager().previousPeriod();
    window.dispatchEvent(new TouchEvent('touchend', { touches: [] }));
    viewport.dispatchEvent(new Event('touchstart'));
    viewport.scrollLeft = origin + 300;
    viewport.dispatchEvent(new Event('scroll'));
    window.dispatchEvent(new TouchEvent('touchend', { touches: [] }));
    await vi.advanceTimersByTimeAsync(800);
    expect(pager().pager.position()).toBe(3);
    expect(viewport.scrollLeft).toBe(origin + 300);
  });

  it('does not treat a locked contact as a new swipe after release', async () => {
    const { pager, viewport } = mountCalendar('dayGridMonth');
    const origin = viewport.scrollLeft;
    viewport.dispatchEvent(new Event('touchstart'));
    pager().setPagingLocked(true);
    viewport.scrollLeft = origin + 80;
    viewport.dispatchEvent(new Event('scroll'));
    pager().setPagingLocked(false);
    window.dispatchEvent(new TouchEvent('touchend', { touches: [] }));
    await vi.advanceTimersByTimeAsync(800);
    expect(pager().pager.position()).toBe(0);
    expect(viewport.scrollLeft).toBe(origin);
  });
  it('does not enter horizontal motion for a stationary or vertical contact', async () => {
    const pager = createSnapPager();
    const viewport = document.createElement('div');
    Object.defineProperty(viewport, 'clientWidth', { value: 100 });
    viewport.getBoundingClientRect = () => new DOMRect(0, 0, 100, 0);
    const detach = pager.attachViewport(viewport);
    try {
      viewport.dispatchEvent(new Event('touchstart'));
      viewport.dispatchEvent(new WheelEvent('wheel', { deltaY: 80 }));
      await vi.advanceTimersByTimeAsync(64);
      expect(pager.phase()).toBe('idle');
      expect(pager.nativeScrolling()).toBe(false);
      window.dispatchEvent(new TouchEvent('touchend', { touches: [] }));
    } finally {
      detach();
    }
  });

  it.each([false, true])(
    'resumes a hidden viewport after a locked native contact (queued=%s)',
    async (queued) => {
      let width = 100;
      const viewport = document.createElement('div');
      Object.defineProperty(viewport, 'clientWidth', { get: () => width });
      viewport.getBoundingClientRect = () => new DOMRect(0, 0, width, 0);
      viewport.scrollTo = (options?: ScrollToOptions | number) => {
        if (typeof options === 'object')
          viewport.scrollLeft = options.left ?? viewport.scrollLeft;
      };
      const pager = createSnapPager();
      const detach = pager.attachViewport(viewport);
      try {
        const origin = viewport.scrollLeft;
        viewport.dispatchEvent(new Event('touchstart'));
        viewport.scrollLeft = origin + 170;
        viewport.dispatchEvent(new Event('scroll'));
        pager.setLocked(true);
        width = 0;
        viewport.scrollLeft = 0;
        pager.resize();
        pager.setLocked(false);
        if (queued) pager.goTo(3);
        window.dispatchEvent(new TouchEvent('touchend', { touches: [] }));
        await vi.advanceTimersByTimeAsync(500);
        width = 100;
        pager.resize();
        await vi.advanceTimersByTimeAsync(800);
        expect(pager.position()).toBe(queued ? 5 : 2);
        expect(pager.phase()).toBe('idle');
        expect(viewport.scrollLeft).toBe(origin + (queued ? 500 : 200));
      } finally {
        detach();
      }
    }
  );
});

describe('phone month/year selector alignment', () => {
  it('does not navigate to an old snap target when mounting or changing the year', async () => {
    const offsets = new WeakMap<Element, number>();
    vi.spyOn(Element.prototype, 'scrollTop', 'get').mockImplementation(
      function (this: Element) {
        return offsets.get(this) ?? 0;
      }
    );
    vi.spyOn(Element.prototype, 'scrollTop', 'set').mockImplementation(
      function (this: Element, value: number) {
        let target = value;
        // Model mandatory native snap against the rows mounted at the write.
        if (
          this.classList.contains('wheel-picker-column') &&
          this instanceof HTMLElement &&
          this.style.scrollSnapType !== 'none'
        ) {
          const points = [
            ...this.querySelectorAll<HTMLElement>('.wheel-picker-row'),
          ].map((row) => Number.parseFloat(row.style.top));
          if (points.length)
            target = points.reduce((closest, point) =>
              Math.abs(point - value) < Math.abs(closest - value)
                ? point
                : closest
            );
        }
        offsets.set(this, target);
      }
    );
    const { pager } = mountCalendar('dayGridMonth');
    const picker = createMonthWheelPicker(
      new Date(2026, 10, 1),
      pager().navigateToDate
    );
    const years = Array.from({ length: 131 }, (_, index) => ({
      value: String(1970 + index),
      label: String(1970 + index),
    }));
    render(() => (
      <WheelColumn
        label="Year"
        options={years}
        value={String(picker.year())}
        onChange={(value) => picker.selectYear(Number(value))}
        width={72}
      />
    ));
    const year = screen.getByRole('spinbutton', { name: 'Year' });
    fireEvent.scroll(year);
    await vi.advanceTimersByTimeAsync(500);
    expect(picker.year()).toBe(2026);
    expect(pager().navigationDate().getFullYear()).toBe(2026);
    expect(year.scrollTop).toBe((2026 - 1970) * WHEEL_ROW_HEIGHT);
    expect(year.style.scrollSnapType).toBe('');

    picker.selectYear(2040);
    fireEvent.scroll(year);
    await vi.advanceTimersByTimeAsync(500);
    expect(picker.year()).toBe(2040);
    expect(pager().activeDate().getFullYear()).toBe(2040);
    expect(year.scrollTop).toBe((2040 - 1970) * WHEEL_ROW_HEIGHT);
    expect(year.style.scrollSnapType).toBe('');
  });
});

describe('calendar period keyboard routing', () => {
  it('routes letter and arrow keys to fast page commands without taking widget arrow keys', async () => {
    device.touch = false;
    const { pager } = mountCalendar('dayGridMonth');
    setActiveScope('global');
    setPressedKeys(new Set<string>());
    const dispose = createRoot((dispose) => {
      useHotKeyRoot();
      useCalendarHotkeys({
        scopeId: 'global',
        previousPeriod: () => pager().previousPeriod(),
        nextPeriod: () => pager().nextPeriod(),
        changeView: vi.fn(),
        navigateToToday: vi.fn(),
        goToDate: vi.fn(),
      });
      return dispose;
    });
    try {
      for (const [key, expected] of [
        ['j', 1],
        ['ArrowRight', 2],
        ['k', 1],
        ['ArrowLeft', 0],
        ['n', 1],
        ['p', 0],
      ] as const) {
        document.dispatchEvent(
          new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true })
        );
        document.dispatchEvent(
          new KeyboardEvent('keyup', { key, bubbles: true })
        );
        expect(pager().pager.position()).toBe(expected);
        await vi.advanceTimersByTimeAsync(208);
        expect(pager().pager.position()).toBe(expected);
        expect(pager().pager.phase()).toBe('idle');
        await vi.advanceTimersByTimeAsync(400);
      }
      for (const role of [
        'grid',
        'dialog',
        'listbox',
        'menu',
        'spinbutton',
        'tablist',
        'combobox',
        'tree',
        'toolbar',
        'radiogroup',
        'slider',
      ]) {
        const widget = document.createElement('div');
        widget.setAttribute('role', role);
        document.body.append(widget);
        const event = new KeyboardEvent('keydown', {
          key: 'ArrowRight',
          bubbles: true,
          cancelable: true,
        });
        widget.dispatchEvent(event);
        widget.dispatchEvent(
          new KeyboardEvent('keyup', { key: 'ArrowRight', bubbles: true })
        );
        expect(event.defaultPrevented).toBe(false);
        expect(pager().pager.phase()).toBe('idle');
        expect(pager().pager.position()).toBe(0);
        widget.remove();
      }
      const trigger = document.createElement('button');
      trigger.setAttribute('aria-haspopup', 'dialog');
      trigger.setAttribute('aria-expanded', 'true');
      document.body.append(trigger);
      try {
        const event = new KeyboardEvent('keydown', {
          key: 'ArrowLeft',
          bubbles: true,
          cancelable: true,
        });
        trigger.dispatchEvent(event);
        trigger.dispatchEvent(
          new KeyboardEvent('keyup', { key: 'ArrowLeft', bubbles: true })
        );
        expect(event.defaultPrevented).toBe(false);
        expect(pager().pager.phase()).toBe('idle');
        expect(pager().pager.position()).toBe(0);
      } finally {
        trigger.remove();
      }
    } finally {
      dispose();
      setActiveScope('global');
      setPressedKeys(new Set<string>());
    }
  });
});

describe('calendar range planning', () => {
  it.each([
    [0, new Date(2026, 1, 1), new Date(2026, 2, 8), 5],
    [1, new Date(2026, 0, 26), new Date(2026, 2, 2), 5],
    [1, new Date(2026, 1, 23), new Date(2026, 3, 6), 6],
  ] as const)(
    'prefetches a complete phone month on week start %s',
    (weekStartsOn, start, end, weekCount) => {
      const month =
        weekCount === 6 ? new Date(2026, 2, 1) : new Date(2026, 1, 1);
      const range = phoneMonthRange(month, weekStartsOn);
      expect(
        calendarPageRange(month, 'dayGridMonth', {
          showWeekends: false,
          weekStartsOn,
          phone: true,
        })
      ).toEqual(range);
      expect(range.start).toEqual(start);
      expect(range.end).toEqual(end);
      expect(range.weekCount).toBe(weekCount);
    }
  );
  it('orders hidden-weekend phone columns Monday through Friday', () => {
    createRoot((dispose) => {
      const range = phoneMonthRange(new Date(2026, 1, 1), 1);
      const month = createPhoneMonth({
        start: () => range.start,
        month: () => new Date(2026, 1, 1),
        initialDate: new Date(2026, 1, 1),
        events: () => [],
        showWeekends: () => false,
        focusDate: () => undefined,
        dayCount: () => range.dayCount,
      });
      expect(month.days().map((day) => day.date.getDay())).toEqual(
        Array.from({ length: 5 }, () => [1, 2, 3, 4, 5]).flat()
      );
      expect(month.selected()).toEqual(new Date(2026, 1, 2));
      dispose();
    });
  });
  it.each([
    ['timeGridDay', new Date(2026, 2, 7), false, 0],
    ['timeGridThreeDay', new Date(2026, 2, 6), false, 0],
    ['timeGridThreeDay', new Date(2026, 2, 7), false, 0],
    ['timeGridThreeDay', new Date(2026, 2, 7), true, 1],
    ['timeGridWeek', new Date(2026, 2, 8), false, 0],
    ['dayGridMonth', new Date(2024, 1, 1), false, 1],
    ['dayGridMonth', new Date(2026, 8, 1), true, 0],
  ] as const)(
    'preloads the exact %s range before the grid renders',
    (view, date, showWeekends, weekStartsOn) => {
      vi.stubGlobal(
        'ResizeObserver',
        class {
          observe() {}
          disconnect() {}
        }
      );
      const element = document.createElement('div');
      const grid = new Calendar(element, {
        plugins: [dayGridPlugin, timeGridPlugin],
        initialView: view,
        initialDate: date,
        weekends: showWeekends,
        firstDay: weekStartsOn,
        fixedWeekCount: false,
        views: {
          timeGridThreeDay: {
            type: 'timeGrid',
            duration: { days: 3 },
            dateIncrement: { days: 3 },
            dateAlignment: 'day',
          },
        },
      });
      try {
        grid.render();
        const planned = calendarPageRange(date, view, {
          showWeekends,
          weekStartsOn,
          phone: false,
        });
        expect(planned.start.getTime()).toBe(grid.view.activeStart.getTime());
        expect(planned.end.getTime()).toBe(grid.view.activeEnd.getTime());
      } finally {
        grid.destroy();
      }
    }
  );
});

describe('Agenda week boundaries', () => {
  it.each([
    [0, new Date(2026, 2, 1)],
    [1, new Date(2026, 2, 2)],
  ] as const)(
    'uses week start %s for bounded 14-day windows',
    (weekStartsOn, start) => {
      const selected = new Date(2026, 2, 4);
      const current = agendaWindow(selected, 0, weekStartsOn);
      expect(current.start).toEqual(start);
      expect(current.end).toEqual(
        new Date(2026, 2, weekStartsOn === 0 ? 15 : 16)
      );
      expect(agendaWindow(selected, -1, weekStartsOn).end).toEqual(start);
      expect(agendaWindow(selected, 1, weekStartsOn).start).toEqual(
        current.end
      );
      expect(agendaWindowIndices(-2)).toEqual([-2, -1, 0, 1, 2]);
      expect(
        clipAgendaWindow(current, {
          start: new Date(2026, 2, 1),
          end: new Date(2026, 2, 7),
        })
      ).toEqual({
        start,
        end: new Date(2026, 2, 7),
      });
    }
  );

  it('aligns display and query windows while keeping the selected day', () => {
    createRoot((dispose) => {
      const [weekStartsOn, setWeekStartsOn] = createSignal<0 | 1>(0);
      const navigation = createAgendaNavigation({
        initialDate: new Date(2026, 2, 4),
        weekStartsOn,
        onNavigate: () => {},
        onDateChange: () => {},
        onViewChange: () => {},
      });
      expect(navigation.displayRange().start).toEqual(new Date(2026, 2, 1));
      expect(navigation.visibleRange()?.start).toEqual(new Date(2026, 2, 1));
      setWeekStartsOn(1);
      expect(navigation.navigationDate()).toEqual(new Date(2026, 2, 4));
      expect(navigation.displayRange()).toEqual({
        start: new Date(2026, 2, 2),
        end: new Date(2026, 2, 9),
      });
      expect(navigation.weekRange()).toEqual(navigation.displayRange());
      expect(navigation.visibleRange()).toEqual(
        agendaWindow(new Date(2026, 2, 4), 0, 1)
      );
      dispose();
    });
  });
});

it('ignores stale selection cleanup across recycled slots and after disposal', () => {
  const { pager } = mountCalendar('timeGridDay');
  const oldSelection = vi.fn();
  const currentSelection = vi.fn();
  const afterDisposal = vi.fn();
  const closeOld = pager().claimGridSelection(oldSelection);
  for (let index = 0; index < 30; index++) pager().nextPeriod();
  const closeCurrent = pager().claimGridSelection(currentSelection);
  closeOld();
  expect(oldSelection).not.toHaveBeenCalled();
  closeCurrent();
  closeCurrent();
  expect(currentSelection).toHaveBeenCalledTimes(1);
  const closeAfterDisposal = pager().claimGridSelection(afterDisposal);
  cleanup();
  closeAfterDisposal();
  expect(afterDisposal).not.toHaveBeenCalled();
});
