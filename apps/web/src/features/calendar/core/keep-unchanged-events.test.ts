import { describe, expect, it } from 'vitest';
import type { CalendarEvent } from '../types';
import { keepUnchangedEvents } from './keep-unchanged-events';

function event(id: string, title: string): CalendarEvent {
  return {
    id,
    eventId: id,
    occurrenceKey: '2026-11-02T09:00:00Z',
    isCancelled: false,
    isReadOnly: false,
    attendees: [
      {
        email: `${id}@example.com`,
        isOptional: false,
        isOrganizer: false,
        isSelf: false,
        responseStatus: 'accepted',
      },
    ],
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
    title,
    start: '2026-11-02T09:00:00Z',
    end: '2026-11-02T10:00:00Z',
    allDay: false,
    calendar: { id: 'calendar', name: 'Calendar', color: '#517be6' },
    visibleCalendars: [],
  };
}

describe('keepUnchangedEvents', () => {
  it('keeps the earlier object of every event a read left unchanged', () => {
    const previous = [event('a', 'A'), event('b', 'B'), event('c', 'C')];

    const kept = keepUnchangedEvents(previous, [
      event('a', 'A'),
      event('b', 'Renamed'),
      event('c', 'C'),
      event('d', 'D'),
    ]);

    expect(kept[0]).toBe(previous[0]);
    expect(kept[1]).not.toBe(previous[1]);
    expect(kept[1]?.title).toBe('Renamed');
    expect(kept[2]).toBe(previous[2]);
    expect(kept.map(({ id }) => id)).toEqual(['a', 'b', 'c', 'd']);
  });

  it('keeps the earlier list when nothing changed', () => {
    const previous = [event('a', 'A'), event('b', 'B')];

    expect(
      keepUnchangedEvents(previous, [event('a', 'A'), event('b', 'B')])
    ).toBe(previous);
  });

  it('returns a new list when an event leaves or the order changes', () => {
    const previous = [event('a', 'A'), event('b', 'B')];

    const removed = keepUnchangedEvents(previous, [event('b', 'B')]);
    const reordered = keepUnchangedEvents(previous, [
      event('b', 'B'),
      event('a', 'A'),
    ]);

    expect(removed).toEqual([previous[1]]);
    expect(removed[0]).toBe(previous[1]);
    expect(reordered).not.toBe(previous);
    expect(reordered[0]).toBe(previous[1]);
    expect(reordered[1]).toBe(previous[0]);
  });
});
