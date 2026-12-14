/**
 * @vitest-environment jsdom
 */

import { cleanup, render } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { batch, createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  blockDropsOnTaskClose,
  type CalendarSessionBlock,
  calendarSessionBlocks,
} from '../core/calendar-session';
import type { CalendarTask } from '../core/calendar-task';
import type { CalendarEvent, CalendarGridPeriodView } from '../types';
import { calendarEventTimeFromFullCalendar } from '../utils/event-interaction';
import {
  CalendarGrid,
  type CalendarGridHandle,
  type CalendarGridProps,
} from './CalendarGrid';

const WEEK_EVENT_COUNT = 10;

function weekEvent(index: number): CalendarEvent {
  const day = String(2 + (index % 5)).padStart(2, '0');
  const hour = String(8 + Math.floor(index / 5) * 2).padStart(2, '0');
  const start = `2026-11-${day}T${hour}:00:00Z`;
  return {
    id: `event-${index}`,
    eventId: `event-${index}`,
    occurrenceKey: start,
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
    title: `Event ${index}`,
    start,
    end: `2026-11-${day}T${hour}:45:00Z`,
    allDay: index % 3 === 0,
    calendar: { id: 'calendar', name: 'Calendar', color: '#517be6' },
    visibleCalendars: [],
  };
}

function renderWeek(
  initial: CalendarEvent[],
  options?: {
    onEventInteractionChange?: (active: boolean) => void;
    onEventTimeChange?: CalendarGridProps['onEventTimeChange'];
    previewId?: string;
    onSelect?: () => void;
    immovableEventIds?: () => ReadonlySet<string>;
  }
) {
  let handle: CalendarGridHandle | undefined;
  const [events, setEvents] = createSignal(initial);
  const [selectedId, setSelectedId] = createSignal<string>();
  const { container } = render(() => (
    <CalendarGrid
      initialDate={new Date(2026, 10, 2)}
      events={events()}
      eventsById={new Map(events().map((event) => [event.id, event]))}
      settings={{
        initialView: 'timeGridWeek',
        showWeekends: true,
        weekStartsOn: 1,
        timeFormat: '24-hour',
        useNarrowDayHeaders: false,
        useNarrowEventContent: false,
      }}
      selection={{
        color: 'blue',
        eventId: selectedId(),
        onEventSelect: options?.onSelect,
      }}
      composerPreviewId={options?.previewId}
      immovableEventIds={options?.immovableEventIds?.()}
      onEventInteractionChange={options?.onEventInteractionChange}
      onEventTimeChange={options?.onEventTimeChange ?? (() => undefined)}
      children={(value) => {
        handle = value;
        return null;
      }}
    />
  ));
  const chips = () => [
    ...container.querySelectorAll<HTMLElement>('.calendar-event-content'),
  ];
  const chipTitled = (title: string) =>
    chips().find((chip) => chip.textContent?.includes(title));
  return {
    container,
    handle: () => handle!,
    events,
    setEvents,
    setSelectedId,
    chips,
    chipTitled,
    api: () => handle?.api(),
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
  vi.stubGlobal(
    'requestAnimationFrame',
    vi.fn(() => 1)
  );
  vi.stubGlobal('cancelAnimationFrame', vi.fn());
});

const systemTimeZone = process.env.TZ;
const originalElementFromPoint = document.elementFromPoint;

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  document.elementFromPoint = originalElementFromPoint;
  process.env.TZ = systemTimeZone;
});

describe('CalendarGrid chips', () => {
  it('redraws no other chip when one event in the week changes', () => {
    const week = renderWeek(
      Array.from({ length: WEEK_EVENT_COUNT }, (_, index) => weekEvent(index))
    );
    const before = week.chips();
    expect(before).toHaveLength(WEEK_EVENT_COUNT);
    const renamedChip = week.chipTitled('Event 4');

    // Every answer maps each event to a new object; one of them was renamed.
    week.setEvents(
      week.events().map((event) => ({
        ...event,
        title: event.id === 'event-4' ? 'Renamed' : event.title,
      }))
    );

    const redrawn = before.filter((chip) => !chip.isConnected);
    expect(redrawn).toHaveLength(0);
    expect(renamedChip?.textContent).toContain('Renamed');
    expect(week.chips()).toHaveLength(WEEK_EVENT_COUNT);
  });

  it('redraws no chip when an event is added or selected', () => {
    const week = renderWeek(
      Array.from({ length: WEEK_EVENT_COUNT }, (_, index) => weekEvent(index))
    );
    const before = week.chips();

    week.setEvents([
      ...week.events().map((event) => ({ ...event })),
      weekEvent(WEEK_EVENT_COUNT),
    ]);
    week.setSelectedId('event-2');

    expect(before.filter((chip) => !chip.isConnected)).toHaveLength(0);
    expect(week.chips()).toHaveLength(WEEK_EVENT_COUNT + 1);
    expect(week.chipTitled(`Event ${WEEK_EVENT_COUNT}`)).toBeDefined();
  });

  it('keeps a later working-location preview protected inside a merged bar', () => {
    const events = [0, 1].map((index) => ({
      ...weekEvent(index),
      title: 'Office',
      eventType: 'working_location' as const,
      allDay: true,
      start: `2026-11-0${2 + index}`,
      end: `2026-11-0${3 + index}`,
      viewerCan: { ...weekEvent(index).viewerCan, editDetails: true },
    }));
    const onSelect = vi.fn();
    const week = renderWeek(events, { previewId: events[1].id, onSelect });
    const merged = week.api()?.getEventById(events[0].id);
    expect(week.api()?.getEvents()).toHaveLength(1);
    expect(merged?.classNames).toContain('calendar-composer-preview');
    expect(merged?.startEditable).toBe(false);
    expect(merged?.durationEditable).toBe(false);
    week.chips()[0]?.click();
    expect(onSelect).not.toHaveBeenCalled();
  });

  // Class web-cal-move-before-create: when this fails, a new event's chip can
  // be picked up while its create is still out, and the drop is refused (the
  // server would get an id it never issued), so the event snaps back.
  it('keeps an event that is still being created in place, then lets it move', () => {
    const [creating, setCreating] = createSignal<ReadonlySet<string>>(
      new Set(['event-1'])
    );
    const week = renderWeek([weekEvent(1), weekEvent(2)], {
      immovableEventIds: creating,
    });
    const held = week.api()?.getEventById('event-1');
    expect(held?.startEditable).toBe(false);
    expect(held?.durationEditable).toBe(false);
    expect(week.api()?.getEventById('event-2')?.startEditable).toBe(true);

    setCreating(new Set<string>());

    const landed = week.api()?.getEventById('event-1');
    expect(landed?.startEditable).toBe(true);
    expect(landed?.durationEditable).toBe(true);
  });

  it('clears selection and removes a future planned block when its task is completed without breaking the grid', async () => {
    const user = userEvent.setup();
    const now = new Date(2026, 10, 2, 12, 0);
    const futureSpan = {
      id: 'session-future',
      taskId: 'task-future',
      start: new Date(2026, 10, 4, 14, 0),
      end: new Date(2026, 10, 4, 15, 0),
      task: {
        id: 'task-future',
        title: 'Draft release notes',
        timed: false,
        completed: false,
        canceled: false,
      },
    };
    const activeSpan = {
      id: 'session-now',
      taskId: 'task-now',
      start: new Date(2026, 10, 2, 11, 0),
      end: new Date(2026, 10, 2, 13, 0),
      task: {
        id: 'task-now',
        title: 'Review pull request',
        timed: false,
        completed: false,
        canceled: false,
      },
    };
    const [planned, setPlanned] = createSignal([futureSpan, activeSpan]);
    const [selectedBlockId, setSelectedBlockId] = createSignal<string>();
    const blocks = () => calendarSessionBlocks(planned(), [], now);

    const completeBlock = (blockId: string) => {
      const current = blocks().find((block) => block.blockId === blockId);
      if (!current?.task) return;
      batch(() => {
        if (
          selectedBlockId() === blockId &&
          blockDropsOnTaskClose(current, now)
        ) {
          setSelectedBlockId(undefined);
        }
        setPlanned((items) =>
          items.map((item) =>
            item.taskId === current.taskId
              ? { ...item, task: { ...item.task, completed: true } }
              : item
          )
        );
      });
    };

    const { container } = render(() => (
      <CalendarGrid
        initialDate={new Date(2026, 10, 2)}
        events={[]}
        eventsById={new Map()}
        settings={{
          initialView: 'timeGridWeek',
          showWeekends: true,
          weekStartsOn: 1,
          timeFormat: '12-hour',
          useNarrowDayHeaders: false,
          useNarrowEventContent: false,
        }}
        selection={{ color: 'blue' }}
        taskSessions={{
          get blocks() {
            return blocks();
          },
          get selectedBlockId() {
            return selectedBlockId();
          },
          canPlan: true,
          canComplete: () => true,
          complete: completeBlock,
          timerSeconds: () => undefined,
          select: (blockId) => setSelectedBlockId(blockId),
          mounted: () => undefined,
          change: () => undefined,
        }}
      />
    ));

    const futureChip = container.querySelector<HTMLElement>(
      '[data-calendar-session="task-session:session-future"]'
    );
    expect(futureChip).not.toBeNull();
    await user.click(futureChip!);
    expect(selectedBlockId()).toBe('task-session:session-future');

    // Completing a selected future block via its checkbox clears selection and removes it cleanly.
    const futureCheck = futureChip!.querySelector<HTMLButtonElement>(
      '[data-calendar-task-check]'
    );
    expect(futureCheck).not.toBeNull();
    await user.click(futureCheck!);
    expect(selectedBlockId()).toBeUndefined();
    expect(
      container.querySelector(
        '[data-calendar-session="task-session:session-future"]'
      )
    ).toBeNull();

    // Completing a block that already started keeps it on the grid and selected.
    const activeChip = container.querySelector<HTMLElement>(
      '[data-calendar-session="task-session:session-now"]'
    );
    expect(activeChip).not.toBeNull();
    await user.click(activeChip!);
    expect(selectedBlockId()).toBe('task-session:session-now');
    const activeCheck = activeChip!.querySelector<HTMLButtonElement>(
      '[data-calendar-task-check]'
    );
    expect(activeCheck).not.toBeNull();
    await user.click(activeCheck!);
    expect(selectedBlockId()).toBe('task-session:session-now');
    expect(
      container.querySelector(
        '[data-calendar-session="task-session:session-now"][data-completed]'
      )
    ).not.toBeNull();

    // Removing a still-selected block (e.g. completed from another surface) tears down cleanly without throwing.
    setPlanned([]);
    expect(
      container.querySelector(
        '[data-calendar-session="task-session:session-now"]'
      )
    ).toBeNull();
  });

  it('shows time ranges on narrow Day and 3-day views while hiding them on narrow Week view', () => {
    const block: CalendarSessionBlock = {
      id: 'session-1',
      blockId: 'task-session:session-1',
      taskId: 'task-1',
      kind: 'planned',
      movable: true,
      start: new Date(2026, 10, 2, 14, 0),
      end: new Date(2026, 10, 2, 15, 0),
      task: {
        id: 'task-1',
        title: 'Write brief',
        timed: false,
        completed: false,
      },
    };

    const renderView = (initialView: CalendarGridPeriodView) =>
      render(() => (
        <CalendarGrid
          initialDate={new Date(2026, 10, 2)}
          events={[]}
          eventsById={new Map()}
          settings={{
            initialView,
            showWeekends: true,
            weekStartsOn: 1,
            timeFormat: '12-hour',
            useNarrowDayHeaders: true,
            useNarrowEventContent: true,
          }}
          selection={{ color: 'blue' }}
          taskSessions={{
            blocks: [block],
            canPlan: true,
            canComplete: () => true,
            complete: () => undefined,
            timerSeconds: () => undefined,
            select: () => undefined,
            mounted: () => undefined,
            change: () => undefined,
          }}
        />
      ));

    const day = renderView('timeGridDay');
    expect(day.container.textContent).toContain('2 – 3pm');
    cleanup();

    const threeDay = renderView('timeGridThreeDay');
    expect(threeDay.container.textContent).toContain('2 – 3pm');
    cleanup();

    const week = renderView('timeGridWeek');
    expect(week.container.textContent).not.toContain('2 – 3pm');
  });

  it('keeps the timed due pin checkbox on non-touch and drops it on touch so taps open the task', async () => {
    const user = userEvent.setup();
    const timedTask: CalendarTask = {
      id: 'task-timed',
      title: 'Send invoice',
      due: new Date(2026, 10, 2, 18, 0),
      timed: true,
      completed: false,
    };

    const renderPin = (showTimedDueCheck: boolean) => {
      const open = vi.fn();
      const complete = vi.fn();
      const view = render(() => (
        <CalendarGrid
          initialDate={new Date(2026, 10, 2)}
          events={[]}
          eventsById={new Map()}
          settings={{
            initialView: 'timeGridDay',
            showWeekends: true,
            weekStartsOn: 1,
            timeFormat: '12-hour',
            useNarrowDayHeaders: !showTimedDueCheck,
            useNarrowEventContent: !showTimedDueCheck,
            showTimedDueCheck,
          }}
          selection={{ color: 'blue' }}
          taskDues={{
            tasks: [timedTask],
            isOverdue: () => false,
            canComplete: () => true,
            complete,
            open,
          }}
        />
      ));
      return { ...view, open, complete };
    };

    // Non-touch (desktop): inline checkbox completes the task, clicking the pin body opens it.
    const desktop = renderPin(true);
    const desktopPin =
      desktop.container.querySelector<HTMLElement>('[data-timed-due]');
    expect(desktopPin).not.toBeNull();
    const desktopCheck = desktopPin!.querySelector<HTMLButtonElement>(
      '[data-calendar-task-check]'
    );
    expect(desktopCheck).not.toBeNull();
    await user.click(desktopCheck!);
    expect(desktop.complete).toHaveBeenCalledWith('task-timed');
    expect(desktop.open).not.toHaveBeenCalled();

    await user.click(desktopPin!);
    expect(desktop.open).toHaveBeenCalledWith(
      'task-timed',
      desktopPin!.closest('.fc-event')
    );
    cleanup();

    // Touch: no inline checkbox; tapping anywhere on the pin opens the task.
    const touch = renderPin(false);
    const touchPin =
      touch.container.querySelector<HTMLElement>('[data-timed-due]');
    expect(touchPin).not.toBeNull();
    expect(touchPin!.querySelector('[data-calendar-task-check]')).toBeNull();

    await user.click(touchPin!);
    expect(touch.open).toHaveBeenCalledWith(
      'task-timed',
      touchPin!.closest('.fc-event')
    );
    expect(touch.complete).not.toHaveBeenCalled();
  });

  it('displays a running timer count on a block even at zero seconds', () => {
    const block: CalendarSessionBlock = {
      id: 'session-future',
      blockId: 'task-session:session-future',
      taskId: 'task-1',
      kind: 'planned',
      movable: true,
      start: new Date(2026, 10, 4, 14, 0),
      end: new Date(2026, 10, 4, 15, 0),
      task: {
        id: 'task-1',
        title: 'Prepare demo',
        timed: false,
        completed: false,
      },
    };

    const { container } = render(() => (
      <CalendarGrid
        initialDate={new Date(2026, 10, 2)}
        events={[]}
        eventsById={new Map()}
        settings={{
          initialView: 'timeGridWeek',
          showWeekends: true,
          weekStartsOn: 1,
          timeFormat: '12-hour',
          useNarrowDayHeaders: false,
          useNarrowEventContent: false,
        }}
        selection={{ color: 'blue' }}
        taskSessions={{
          blocks: [block],
          canPlan: true,
          canComplete: () => true,
          complete: () => undefined,
          timerSeconds: (id) =>
            id === 'task-session:session-future' ? 0 : undefined,
          select: () => undefined,
          mounted: () => undefined,
          change: () => undefined,
        }}
      />
    ));

    const chip = container.querySelector<HTMLElement>(
      '[data-calendar-session="task-session:session-future"][data-timing]'
    );
    expect(chip).not.toBeNull();
    expect(chip!.textContent).toContain('0:00');
  });

  it.each([
    ['start', '07:30', '08:45'],
    ['end', '08:00', '09:15'],
    ['move', '08:30', '09:15'],
  ] as const)(
    'saves the %s change across a refresh while pressed',
    async (action, start, end) => {
      vi.useFakeTimers();
      process.env.TZ = 'UTC';
      const event = weekEvent(1);
      const saved: string[][] = [];
      const week = renderWeek([event], {
        onEventTimeChange(change, original) {
          saved.push([
            original!.id,
            change.event.start!.toISOString(),
            change.event.end!.toISOString(),
          ]);
        },
      });

      await dragTimeGridEvent(
        week.container,
        week.handle(),
        event.id,
        '08:00:00',
        '2026-11-03',
        action === 'start' ? '07:30:00' : '08:30:00',
        {
          action,
          pressed: () => {
            week.setEvents([]);
            week.setEvents([{ ...event, title: 'Updated' }]);
          },
          dragging: () =>
            week.setEvents([{ ...event, title: 'Latest' }, weekEvent(2)]),
        }
      );

      expect(saved).toEqual([
        [event.id, `2026-11-03T${start}:00.000Z`, `2026-11-03T${end}:00.000Z`],
      ]);
      expect(week.api()?.getEvents()).toHaveLength(2);
      expect(week.api()?.getEventById(event.id)?.title).toBe('Latest');
    }
  );

  it.each(['end', 'move'] as const)(
    'rejects the %s change when the event disappears during the drag',
    async (action) => {
      vi.useFakeTimers();
      process.env.TZ = 'UTC';
      const event = weekEvent(1);
      const saved: string[] = [];
      const week = renderWeek([event], {
        onEventTimeChange: (change) => saved.push(change.event.id),
      });
      await dragTimeGridEvent(
        week.container,
        week.handle(),
        event.id,
        '08:00:00',
        '2026-11-03',
        '08:30:00',
        { action, dragging: () => week.setEvents([weekEvent(2)]) }
      );
      expect(saved).toEqual([]);
      expect(
        week
          .api()
          ?.getEvents()
          .map((item) => item.id)
      ).toEqual(['event-2']);
    }
  );

  it.each([
    'mouseup',
    'touchend',
    'touchcancel',
    'touch scroll',
    'pointercancel',
    'Escape',
    'blur',
    'timeout',
  ])('applies queued events after %s without a drag', async (release) => {
    vi.useFakeTimers();
    const event = weekEvent(1);
    const week = renderWeek([event]);
    const chip = week.handle().eventElements.get(event.id)!;
    if (release.startsWith('touch')) {
      chip.dispatchEvent(new TouchEvent('touchstart', { bubbles: true }));
    } else {
      chip.dispatchEvent(pageMouseEvent('mousedown', 0, 0));
    }
    week.setEvents([weekEvent(2)]);
    expect(week.api()?.getEventById(event.id)).toBeTruthy();

    const cancels: number[] = [];
    chip.addEventListener('touchcancel', (event) =>
      cancels.push(event.touches.length)
    );
    if (release === 'timeout') await vi.advanceTimersByTimeAsync(60_000);
    else if (release === 'Escape')
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    else if (release === 'blur') window.dispatchEvent(new Event('blur'));
    else if (release.startsWith('touch')) {
      if (release === 'touch scroll')
        chip.dispatchEvent(new Event('pointercancel', { bubbles: true }));
      const type = release === 'touchcancel' ? 'touchcancel' : 'touchend';
      chip.dispatchEvent(new TouchEvent(type, { bubbles: true }));
      // FullCalendar ignores compatibility mouse events after a touch.
      await vi.advanceTimersByTimeAsync(500);
    } else document.dispatchEvent(new Event(release, { bubbles: true }));

    expect(cancels).toEqual(release === 'touchcancel' ? [0] : []);
    expect(week.api()?.getEventById(event.id)).toBeNull();
    expect(week.api()?.getEventById('event-2')).toBeTruthy();
  });

  it.each(['Escape', 'blur', 'pointercancel'] as const)(
    'unlocks paging and ignores a late resize after %s',
    async (reason) => {
      vi.useFakeTimers();
      process.env.TZ = 'UTC';
      const event = weekEvent(1);
      let locked = false;
      const saved: string[] = [];
      const week = renderWeek([event], {
        onEventInteractionChange: (active) => {
          locked = active;
        },
        onEventTimeChange: (change) => saved.push(change.event.id),
      });
      await dragTimeGridEvent(
        week.container,
        week.handle(),
        event.id,
        '08:00:00',
        '2026-11-03',
        '08:30:00',
        {
          action: 'end',
          dragging: () => {
            expect(locked).toBe(true);
            week.setEvents([weekEvent(2)]);
            if (reason === 'Escape')
              window.dispatchEvent(
                new KeyboardEvent('keydown', { key: 'Escape' })
              );
            else window.dispatchEvent(new Event(reason));
            expect(locked).toBe(false);
            expect(week.api()?.getEventById('event-2')).toBeTruthy();
          },
        }
      );
      expect(saved).toEqual([]);
      expect(week.api()?.getEventById(event.id)).toBeNull();
    }
  );

  it('unlocks paging without saving when the grid unmounts during a resize', async () => {
    vi.useFakeTimers();
    process.env.TZ = 'UTC';
    const event = weekEvent(1);
    const active: boolean[] = [];
    const saved: string[] = [];
    const week = renderWeek([event], {
      onEventInteractionChange: (locked) => active.push(locked),
      onEventTimeChange: (change) => saved.push(change.event.id),
    });
    await dragTimeGridEvent(
      week.container,
      week.handle(),
      event.id,
      '08:00:00',
      '2026-11-03',
      '08:30:00',
      { action: 'end', dragging: () => cleanup() }
    );
    expect(active).toEqual([true, false]);
    expect(saved).toEqual([]);
  });

  it('accepts the next resize when focus loss swallowed mouseup', async () => {
    vi.useFakeTimers();
    process.env.TZ = 'UTC';
    const event = weekEvent(1);
    const saved: string[] = [];
    const week = renderWeek([event], {
      onEventTimeChange: (change) =>
        saved.push(change.event.end!.toISOString()),
    });
    await dragTimeGridEvent(
      week.container,
      week.handle(),
      event.id,
      '08:00:00',
      '2026-11-03',
      '08:30:00',
      {
        action: 'end',
        lostMouseUp: true,
        dragging: () => window.dispatchEvent(new Event('blur')),
      }
    );
    await dragTimeGridEvent(
      week.container,
      week.handle(),
      event.id,
      '08:00:00',
      '2026-11-03',
      '09:00:00',
      { action: 'end' }
    );
    expect(saved).toEqual(['2026-11-03T09:45:00.000Z']);
  });

  it('moves rows, labels, now indicator, and drop times together when the device time zone changes mid-session', async () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date('2026-12-11T22:24:00Z'));
    process.env.TZ = 'America/New_York';

    const zoneless: CalendarEvent = {
      ...weekEvent(1),
      id: 'event-zoneless',
      eventId: 'event-zoneless',
      title: 'Zoneless check-in',
      start: '2026-12-11T22:30:00Z',
      end: '2026-12-11T23:00:00Z',
      allDay: false,
      timeZone: undefined,
    };
    const tokyo: CalendarEvent = {
      ...weekEvent(2),
      id: 'event-tokyo',
      eventId: 'event-tokyo',
      title: 'Tokyo review',
      start: '2026-12-11T15:00:00Z',
      end: '2026-12-11T16:00:00Z',
      allDay: false,
      timeZone: 'Asia/Tokyo',
    };

    const saved: Array<{
      id: string;
      time: ReturnType<typeof calendarEventTimeFromFullCalendar>;
    }> = [];
    let handle: CalendarGridHandle | undefined;
    const { container } = render(() => (
      <CalendarGrid
        initialDate={new Date('2026-12-11T17:00:00Z')}
        events={[zoneless, tokyo]}
        eventsById={
          new Map([
            [zoneless.id, zoneless],
            [tokyo.id, tokyo],
          ])
        }
        settings={{
          initialView: 'timeGridWeek',
          showWeekends: true,
          weekStartsOn: 1,
          timeFormat: '12-hour',
          useNarrowDayHeaders: false,
          useNarrowEventContent: false,
        }}
        selection={{ color: 'blue' }}
        onEventTimeChange={(change, original) => {
          if (!original) return;
          saved.push({
            id: original.id,
            time: calendarEventTimeFromFullCalendar(change.event, original),
          });
          change.revert();
        }}
        children={(value) => {
          handle = value;
          return null;
        }}
      />
    ));

    const chipTime = (title: string) => timeGridChipTime(container, title);
    const nowTime = () =>
      container.querySelector<HTMLElement>('.calendar-now-time');

    layoutTimeGrid(container, handle!);

    // Initial render in America/New_York (UTC-5):
    expect(handle!.api()?.getOption('timeZone')).toBe('America/New_York');
    expect(chipTime('Zoneless check-in')).toBe('5:30 – 6pm');
    expect(chipTime('Tokyo review')).toBe('10 – 11am');
    expect(normalizeSpaces(nowTime()?.textContent)).toBe('5:24pm');
    expect(nowTime()?.dataset.axisLabel).toBe('5:24');

    // Device time zone changes mid-session to UTC without a reload:
    process.env.TZ = 'UTC';
    window.dispatchEvent(new Event('timezonechange'));

    expect(handle!.api()?.getOption('timeZone')).toBe('UTC');
    expect(handle!.api()?.getEventById('event-zoneless')?.startStr).toBe(
      '2026-12-11T22:30:00Z'
    );
    expect(chipTime('Zoneless check-in')).toBe('10:30 – 11pm');
    expect(chipTime('Tokyo review')).toBe('3 – 4pm');
    expect(normalizeSpaces(nowTime()?.textContent)).toBe('10:24pm');
    expect(nowTime()?.dataset.axisLabel).toBe('10:24');

    // Dragging the zoneless event across the 10:30pm UTC row saves 22:30Z without stamping UTC.
    await dragTimeGridEvent(
      container,
      handle!,
      'event-zoneless',
      '22:30:00',
      '2026-12-12',
      '22:30:00'
    );
    expect(saved).toEqual([
      {
        id: 'event-zoneless',
        time: {
          kind: 'timed',
          startsAt: '2026-12-12T22:30:00.000Z',
          endsAt: '2026-12-12T23:00:00.000Z',
        },
      },
    ]);
    expect(saved[0]?.time && 'timeZone' in saved[0].time).toBe(false);

    // Device time zone changes back to America/New_York mid-session without a reload:
    process.env.TZ = 'America/New_York';
    window.dispatchEvent(new Event('timezonechange'));

    expect(handle!.api()?.getOption('timeZone')).toBe('America/New_York');
    expect(handle!.api()?.getEventById('event-tokyo')?.startStr).toBe(
      '2026-12-11T10:00:00-05:00'
    );
    expect(chipTime('Tokyo review')).toBe('10 – 11am');
    expect(normalizeSpaces(nowTime()?.textContent)).toBe('5:24pm');
    expect(nowTime()?.dataset.axisLabel).toBe('5:24');

    // Dragging the Tokyo event to Saturday's 11:30am New York row saves 16:30Z and keeps Asia/Tokyo.
    await dragTimeGridEvent(
      container,
      handle!,
      'event-tokyo',
      '10:00:00',
      '2026-12-12',
      '11:30:00'
    );
    expect(saved[1]).toEqual({
      id: 'event-tokyo',
      time: {
        kind: 'timed',
        startsAt: '2026-12-12T16:30:00.000Z',
        endsAt: '2026-12-12T17:30:00.000Z',
        timeZone: 'Asia/Tokyo',
      },
    });
  });
});

function normalizeSpaces(text: string | null | undefined) {
  return (text ?? '').replace(/\s/gu, ' ');
}

function timeGridChipTime(container: HTMLElement, title: string) {
  const chip = [
    ...container.querySelectorAll<HTMLElement>('.calendar-event-content'),
  ].find((el) => el.textContent?.includes(title));
  return normalizeSpaces(
    chip?.querySelector<HTMLElement>('.calendar-event-time')?.textContent
  );
}

function domBox(left: number, top: number, width: number, height: number) {
  return {
    x: left,
    y: top,
    left,
    top,
    width,
    height,
    right: left + width,
    bottom: top + height,
    toJSON: () => ({}),
  } as DOMRect;
}

const TIMEGRID_CLIP_SELECTORS = [
  '.calendar-view',
  '.calendar-view-host',
  '.fc',
  '.fc-view-harness',
  '.fc-scroller-harness',
  '.fc-scroller',
  '.fc-timegrid-body',
  '.fc-timegrid-cols',
  '.fc-timegrid-slots',
];

function layoutTimeGrid(container: HTMLElement, handle: CalendarGridHandle) {
  const cols = [
    ...container.querySelectorAll<HTMLElement>('.fc-timegrid-col[data-date]'),
  ];
  const rows = [
    ...container.querySelectorAll<HTMLElement>('.fc-timegrid-slots tbody tr'),
  ];
  const gridHeight = rows.length * 24;
  const gridWidth = cols.length * 100;
  for (const selector of TIMEGRID_CLIP_SELECTORS) {
    for (const el of container.querySelectorAll<HTMLElement>(selector)) {
      el.getBoundingClientRect = () => domBox(0, 0, gridWidth, gridHeight);
      Object.defineProperties(el, {
        offsetWidth: { configurable: true, value: gridWidth },
        clientWidth: { configurable: true, value: gridWidth },
        offsetHeight: { configurable: true, value: gridHeight },
        clientHeight: { configurable: true, value: gridHeight },
      });
    }
  }
  document.elementFromPoint = () =>
    container.querySelector('.fc-timegrid-body');
  cols.forEach((col, index) => {
    col.getBoundingClientRect = () => domBox(index * 100, 0, 100, gridHeight);
  });
  rows.forEach((row, index) => {
    row.getBoundingClientRect = () => domBox(0, index * 24, gridWidth, 24);
  });
  handle.api()?.updateSize();
  return { cols, rows };
}

function pageMouseEvent(type: string, x: number, y: number) {
  const ev = new MouseEvent(type, {
    bubbles: true,
    cancelable: true,
    button: 0,
    buttons: type === 'mouseup' ? 0 : 1,
    clientX: x,
    clientY: y,
  });
  Object.defineProperties(ev, {
    pageX: { value: x },
    pageY: { value: y },
  });
  return ev;
}

async function dragTimeGridEvent(
  container: HTMLElement,
  handle: CalendarGridHandle,
  eventId: string,
  fromTime: string,
  toDate: string,
  toTime: string,
  interaction?: {
    action: 'start' | 'end' | 'move';
    pressed?: () => void;
    dragging?: () => void;
    lostMouseUp?: boolean;
  }
) {
  const { cols, rows } = layoutTimeGrid(container, handle);
  const eventEl = handle.eventElements.get(eventId)!;
  const sourceCol = eventEl.closest<HTMLElement>(
    '.fc-timegrid-col[data-date]'
  )!;
  const fromColIndex = cols.indexOf(sourceCol);
  const toColIndex = cols.findIndex((col) => col.dataset.date === toDate);
  const fromRowIndex = rows.findIndex(
    (row) => row.querySelector(`[data-time="${fromTime}"]`) !== null
  );
  const toRowIndex = rows.findIndex(
    (row) => row.querySelector(`[data-time="${toTime}"]`) !== null
  );

  eventEl.getBoundingClientRect = () =>
    domBox(fromColIndex * 100, fromRowIndex * 24, 100, 24);
  handle.api()?.updateSize();

  const startX = fromColIndex * 100 + 50;
  const startY = fromRowIndex * 24 + 12;
  const endX = toColIndex * 100 + 50;
  const endY = toRowIndex * 24 + 12;
  const target =
    interaction && interaction.action !== 'move'
      ? eventEl.querySelector<HTMLElement>(
          `.fc-event-resizer-${interaction.action}`
        )!
      : eventEl;
  target.getBoundingClientRect = eventEl.getBoundingClientRect;
  target.dispatchEvent(pageMouseEvent('mousedown', startX, startY));
  interaction?.pressed?.();
  document.dispatchEvent(pageMouseEvent('mousemove', endX, endY));
  interaction?.dragging?.();
  if (!interaction?.lostMouseUp)
    document.dispatchEvent(pageMouseEvent('mouseup', endX, endY));
  await vi.advanceTimersByTimeAsync(0);
}
