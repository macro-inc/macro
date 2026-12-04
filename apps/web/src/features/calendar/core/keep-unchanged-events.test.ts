import { describe, expect, it } from 'vitest';
import type { CalendarEvent } from '../types';
import {
  COMPOSER_PREVIEW_ID,
  createComposerPreviewNavigation,
  projectComposerPreview,
} from './composer-preview';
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

describe('composer preview projection', () => {
  it('moves only the edited occurrence and restores cached values when closed', () => {
    const original = event('a', 'A');
    original.calendar.hasPickedColor = true;
    original.visibleCalendars = [original.calendar];
    const other = event('b', 'B');
    const cached = [original, other];
    const projected = projectComposerPreview(
      cached,
      {
        start: '2026-11-09T15:00:00Z',
        end: '2026-11-09T16:00:00Z',
        allDay: false,
        title: 'Draft',
        color: 'blue',
        calendarId: 'second-calendar',
        calendar: {
          id: 'second-calendar',
          name: 'Second',
          color: 'blue',
          hasPickedColor: false,
        },
      },
      original
    );
    expect(projected).toHaveLength(2);
    expect(projected[0]).toBe(other);
    expect(projected[1]).toMatchObject({
      id: original.id,
      eventId: original.eventId,
      occurrenceKey: original.occurrenceKey,
      start: '2026-11-09T15:00:00Z',
      end: '2026-11-09T16:00:00Z',
    });
    expect(projected[1].visibleCalendars).toEqual([projected[1].calendar]);
    expect(projected[1].calendar).toMatchObject({
      id: 'second-calendar',
      color: 'blue',
    });
    expect(original.visibleCalendars).toEqual([original.calendar]);
    expect(projected[1].calendar.hasPickedColor).toBe(false);
    expect(original.calendar.hasPickedColor).toBe(true);
    expect(projected[1].attendees).toBe(original.attendees);
    expect(original.start).toBe('2026-11-02T09:00:00Z');
    expect(projectComposerPreview(cached, undefined, original)).toBe(cached);
  });

  it('adds one unsaved date-only event without mutating cached events', () => {
    const cached = [event('a', 'A')];
    const projected = projectComposerPreview(
      cached,
      {
        start: '2026-12-31',
        end: '2027-01-03',
        allDay: true,
        title: 'Draft',
        color: 'blue',
        calendarId: 'second-calendar',
      },
      undefined
    );
    expect(projected[0]).toBe(cached[0]);
    expect(projected[1]).toMatchObject({
      id: COMPOSER_PREVIEW_ID,
      allDay: true,
      isReadOnly: true,
      start: '2026-12-31',
      end: '2027-01-03',
      calendarId: 'second-calendar',
    });
    expect(cached).toHaveLength(1);
    expect(projectComposerPreview(cached, undefined, undefined)).toBe(cached);
  });
});

it('claims each preview start once across hosts and distinguishes new composer owners', () => {
  const claim = createComposerPreviewNavigation();
  const owner = Symbol('preview');
  const start = '2026-12-04T14:00';
  expect(claim(owner, start)).toBe(true);
  expect(claim(owner, start)).toBe(false);
  expect(claim(owner, '2026-12-05T14:00')).toBe(true);
  expect(claim(owner, start)).toBe(true);
  expect(claim(Symbol('preview'), start)).toBe(true);
});
