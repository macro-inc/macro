/**
 * @vitest-environment jsdom
 */

import { render } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { CalendarEvent } from '../types';
import { CalendarGrid } from './CalendarGrid';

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

function renderWeek(initial: CalendarEvent[]) {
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
      selection={{ color: 'blue', eventId: selectedId() }}
    />
  ));
  const chips = () => [
    ...container.querySelectorAll<HTMLElement>('.calendar-event-content'),
  ];
  const chipTitled = (title: string) =>
    chips().find((chip) => chip.textContent?.includes(title));
  return { events, setEvents, setSelectedId, chips, chipTitled };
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
});
