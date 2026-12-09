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
import { CalendarGrid, type CalendarGridHandle } from './CalendarGrid';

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
      onEventTimeChange={() => undefined}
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

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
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
    expect(desktop.open).toHaveBeenCalledWith('task-timed');
    cleanup();

    // Touch: no inline checkbox; tapping anywhere on the pin opens the task.
    const touch = renderPin(false);
    const touchPin =
      touch.container.querySelector<HTMLElement>('[data-timed-due]');
    expect(touchPin).not.toBeNull();
    expect(touchPin!.querySelector('[data-calendar-task-check]')).toBeNull();

    await user.click(touchPin!);
    expect(touch.open).toHaveBeenCalledWith('task-timed');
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
});
