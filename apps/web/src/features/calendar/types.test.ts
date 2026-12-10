import type { CalendarEventSourceContent } from '@service-storage/generated/schemas/calendarEventSourceContent';
import type { CalendarOccurrenceItem } from '@service-storage/generated/schemas/calendarOccurrenceItem';
import { describe, expect, it } from 'vitest';
import {
  type CalendarEvent,
  type CalendarSource,
  DEFAULT_GUEST_POLICY,
  isCalendarEventVisible,
  mapCalendarEventToFullCalendar,
  mapCalendarOccurrence,
  NO_VIEWER_CAPABILITIES,
} from './types';
import {
  zonedOffsetMinutesForArray,
  zonedTimestampToArray,
} from './utils/calendar-date';
import {
  type CalendarEventTimeLock,
  calendarEventTimeFromFullCalendar,
  calendarEventTimeLock,
  calendarEventTimeLockMessage,
  canEditCalendarEventTime,
  canRsvpToCalendarEvent,
  GOOGLE_GROUP_CALENDAR_DOMAIN,
  LOCKED_DRAG_LIMIT_PX,
  lockedDragOffset,
} from './utils/event-interaction';

const PRIMARY: CalendarSource = {
  id: 'primary',
  name: 'teo@example.com',
  color: 'blue',
  isPrimary: true,
};
const SHARED: CalendarSource = {
  id: 'shared',
  name: 'Macro Vacation',
  color: 'orange',
};
const sourceById = new Map([
  [PRIMARY.id, PRIMARY],
  [SHARED.id, SHARED],
]);

function copy(
  calendarId: string,
  overrides: Partial<CalendarEventSourceContent> = {}
): CalendarEventSourceContent {
  return {
    calendarId,
    title: 'OOO',
    eventType: 'out_of_office',
    visibility: 'private',
    transparency: 'opaque',
    isReadOnly: false,
    reminders: {
      useDefault: false,
      overrides: [{ method: 'popup', minutes: 30 }],
    },
    creatorEmail: 'teo@example.com',
    ...overrides,
  };
}

const sharedCopy = copy('shared', {
  title: '[teo] OOO',
  eventType: 'default',
  isReadOnly: true,
  transparency: 'transparent',
  reminders: { useDefault: false, overrides: [] },
  creatorEmail: 'script@example.com',
});

function item(sources: CalendarEventSourceContent[]): CalendarOccurrenceItem {
  return {
    event: {
      id: 'event',
      ownerId: 'macro|teo@example.com',
      icalUid: 'uid',
      calendarId: sources[0]?.calendarId,
      sources,
      title: 'OOO',
      status: 'confirmed',
      visibility: 'private',
      transparency: 'opaque',
      eventType: 'out_of_office',
      time: {
        kind: 'timed',
        startsAt: '2026-09-10T13:00:00Z',
        endsAt: '2026-09-10T14:00:00Z',
      },
      recurrenceLines: [],
      sequence: 0,
      isReadOnly: false,
      guestPolicy: DEFAULT_GUEST_POLICY,
      isSnapshot: false,
      viewerCan: NO_VIEWER_CAPABILITIES,
      attendees: [],
      createdAt: '2026-09-01T00:00:00Z',
      updatedAt: '2026-09-01T00:00:00Z',
    },
    occurrence: {
      eventId: 'event',
      occurrenceKey: '2026-09-10T13:00:00+00:00',
      time: {
        kind: 'timed',
        startsAt: '2026-09-10T13:00:00Z',
        endsAt: '2026-09-10T14:00:00Z',
      },
      isCancelled: false,
    },
  };
}

const hidden = (...ids: string[]) => {
  const set = new Set(ids);
  return (id: string) => !set.has(id);
};

describe('mapCalendarOccurrence', () => {
  const twoCopies = () => item([copy('primary'), sharedCopy]);

  it('keeps the displayed copy visibility rather than borrowing another copy', () => {
    const occurrence = item([
      copy('primary', { visibility: 'private' }),
      copy('shared', { visibility: 'public' }),
    ]);
    expect(mapCalendarOccurrence(occurrence, { sourceById }).visibility).toBe(
      'private'
    );
    expect(
      mapCalendarOccurrence(occurrence, {
        sourceById,
        isSourceVisible: hidden('primary'),
      }).visibility
    ).toBe('public');
    expect(mapCalendarOccurrence(item([])).visibility).toBe('private');
  });

  it("maps the displayed copy's Google colorId to its modern hex color", () => {
    const occurrence = item([
      copy('primary', { colorId: '8' }),
      copy('shared', { colorId: '11' }),
    ]);
    expect(mapCalendarOccurrence(occurrence, { sourceById }).color).toBe(
      '#616161'
    );
    expect(
      mapCalendarOccurrence(occurrence, {
        sourceById,
        isSourceVisible: hidden('primary'),
      }).color
    ).toBe('#d50000');
    expect(
      mapCalendarOccurrence(item([copy('primary', { colorId: 'unknown' })]), {
        sourceById,
      }).color
    ).toBeUndefined();
  });

  it('folds every copy into one chip showing the primary copy', () => {
    const event = mapCalendarOccurrence(twoCopies(), {
      sourceById,
      isSourceVisible: hidden(),
    });

    expect(event.id).toBe('["event","2026-09-10T13:00:00+00:00"]');
    expect(event.calendar).toBe(PRIMARY);
    expect(event.calendarId).toBe('primary');
    expect(event.title).toBe('OOO');
    expect(event.eventType).toBe('out_of_office');
    expect(event.isReadOnly).toBe(false);
    expect(event.creatorEmail).toBe('teo@example.com');
    expect(event.sourceCalendarIds).toEqual(['primary', 'shared']);
  });

  it('lists every shown calendar the event is on, displayed copy first', () => {
    const event = mapCalendarOccurrence(twoCopies(), {
      sourceById,
      isSourceVisible: hidden(),
    });

    expect(event.visibleCalendars).toEqual([PRIMARY, SHARED]);
  });

  it('drops a hidden calendar from the bars and keeps the event on the other', () => {
    const event = mapCalendarOccurrence(twoCopies(), {
      sourceById,
      isSourceVisible: hidden('shared'),
    });

    expect(event.visibleCalendars).toEqual([PRIMARY]);
    expect(event.sourceCalendarIds).toEqual(['primary', 'shared']);
    expect(isCalendarEventVisible(event, hidden('shared'))).toBe(true);
  });

  it('falls through to the shared copy once the primary calendar is hidden', () => {
    const event = mapCalendarOccurrence(twoCopies(), {
      sourceById,
      isSourceVisible: hidden('primary'),
    });

    expect(event.calendar).toBe(SHARED);
    expect(event.calendarId).toBe('shared');
    expect(event.title).toBe('[teo] OOO');
    expect(event.eventType).toBe('default');
    expect(event.isReadOnly).toBe(true);
    expect(event.creatorEmail).toBe('script@example.com');
    expect(event.visibleCalendars).toEqual([SHARED]);
  });

  it('withholds the viewer capabilities while a read-only copy shows', () => {
    const occurrence = twoCopies();
    occurrence.event.viewerCan = {
      editDetails: false,
      inviteGuests: true,
      removeGuests: false,
      setGuestPolicy: false,
      rsvp: true,
      organize: false,
    };

    const primary = mapCalendarOccurrence(occurrence, {
      sourceById,
      isSourceVisible: hidden(),
    });
    const shared = mapCalendarOccurrence(occurrence, {
      sourceById,
      isSourceVisible: hidden('primary'),
    });

    expect(primary.viewerCan.inviteGuests).toBe(true);
    expect(primary.viewerCan.rsvp).toBe(true);
    expect(shared.viewerCan.inviteGuests).toBe(false);
    expect(shared.viewerCan.rsvp).toBe(false);
  });

  it('keeps the reminders that fire on the primary copy whichever copy shows', () => {
    const event = mapCalendarOccurrence(twoCopies(), {
      sourceById,
      isSourceVisible: hidden('primary'),
    });

    expect(event.reminders?.overrides).toEqual([
      { method: 'popup', minutes: 30 },
    ]);
    expect(event.reminderCalendarId).toBe('primary');
    expect(event.reminderEventType).toBe('out_of_office');
    expect(event.eventType).toBe('default');
    expect(event.calendarId).toBe('shared');
  });

  it('keeps the canonical copy when every calendar is hidden', () => {
    const event = mapCalendarOccurrence(twoCopies(), {
      sourceById,
      isSourceVisible: hidden('primary', 'shared'),
    });

    expect(event.calendarId).toBe('primary');
    expect(event.title).toBe('OOO');
    expect(event.visibleCalendars).toEqual([PRIMARY]);
  });

  it('shows every copy while no visibility predicate is given', () => {
    const event = mapCalendarOccurrence(twoCopies(), { sourceById });

    expect(event.calendar).toBe(PRIMARY);
    expect(event.visibleCalendars).toEqual([PRIMARY, SHARED]);
  });

  it('skips a copy whose calendar is not loaded yet', () => {
    const event = mapCalendarOccurrence(twoCopies(), {
      sourceById: new Map([[PRIMARY.id, PRIMARY]]),
    });

    expect(event.visibleCalendars).toEqual([PRIMARY]);
  });

  it('displays the first copy whose calendar is loaded so it leads the bars', () => {
    const event = mapCalendarOccurrence(twoCopies(), {
      sourceById: new Map([[SHARED.id, SHARED]]),
    });

    expect(event.calendar).toBe(SHARED);
    expect(event.calendarId).toBe('shared');
    expect(event.title).toBe('[teo] OOO');
    expect(event.visibleCalendars).toEqual([SHARED]);
  });

  it('keeps choosing by visibility alone without a calendar map', () => {
    const event = mapCalendarOccurrence(twoCopies(), {
      isSourceVisible: hidden('primary'),
    });

    expect(event.calendarId).toBe('shared');
    expect(event.title).toBe('[teo] OOO');
    expect(event.visibleCalendars).toEqual([event.calendar]);
  });

  it('renders a single-copy event with its one calendar', () => {
    const event = mapCalendarOccurrence(item([copy('primary')]), {
      sourceById,
    });

    expect(event.id).toBe('["event","2026-09-10T13:00:00+00:00"]');
    expect(event.sourceCalendarIds).toEqual(['primary']);
    expect(event.visibleCalendars).toEqual([PRIMARY]);
  });

  it('reads the entity when no copy data is present', () => {
    const event = mapCalendarOccurrence(item([]), { sourceById });

    expect(event.title).toBe('OOO');
    expect(event.calendarId).toBeUndefined();
    expect(event.reminderEventType).toBe('out_of_office');
    expect(event.sourceCalendarIds).toEqual([]);
    expect(event.visibleCalendars).toEqual([event.calendar]);
  });

  describe('time zone', () => {
    const timedIn = (timeZone: string) => ({
      kind: 'timed' as const,
      startsAt: '2026-09-10T13:00:00Z',
      endsAt: '2026-09-10T14:00:00Z',
      timeZone,
    });
    const seriesIn = (timeZone: string) => {
      const base = item([copy('primary')]);
      return { ...base, event: { ...base.event, time: timedIn(timeZone) } };
    };

    it("takes the series' zone for an occurrence read without one, as the server sends it", () => {
      const event = mapCalendarOccurrence(seriesIn('America/New_York'));

      expect(event.timeZone).toBe('America/New_York');
    });

    it("keeps an occurrence's own zone over the series'", () => {
      const base = seriesIn('America/New_York');
      const event = mapCalendarOccurrence({
        ...base,
        occurrence: { ...base.occurrence, time: timedIn('Asia/Tokyo') },
      });

      expect(event.timeZone).toBe('Asia/Tokyo');
    });

    it('gives an all-day occurrence of a timed series no zone', () => {
      const base = seriesIn('America/New_York');
      const event = mapCalendarOccurrence({
        ...base,
        occurrence: {
          ...base.occurrence,
          time: {
            kind: 'allDay',
            startDate: '2026-09-10',
            endDate: '2026-09-11',
          },
        },
      });

      expect(event.timeZone).toBeUndefined();
    });
  });
});

describe('isCalendarEventVisible', () => {
  const merged = {
    calendar: SHARED,
    sourceCalendarIds: ['primary', 'shared'],
  } satisfies Pick<CalendarEvent, 'calendar' | 'sourceCalendarIds'>;

  it('stays visible while any of its calendars is shown', () => {
    expect(isCalendarEventVisible(merged, hidden('shared'))).toBe(true);
    expect(isCalendarEventVisible(merged, hidden('primary'))).toBe(true);
  });

  it('hides only when every calendar is hidden', () => {
    expect(isCalendarEventVisible(merged, hidden('primary', 'shared'))).toBe(
      false
    );
  });

  it('falls back to the displayed calendar without copy data', () => {
    const legacy = { calendar: SHARED, sourceCalendarIds: [] };
    expect(isCalendarEventVisible(legacy, hidden('shared'))).toBe(false);
    expect(isCalendarEventVisible(legacy, hidden('other'))).toBe(true);
  });
});

describe('mapCalendarEventToFullCalendar', () => {
  it('preserves an imported point while giving the grid a noneditable display footprint', () => {
    const source = item([copy('primary')]);
    const instant = '2026-09-10T13:00:00Z';
    source.occurrence.time = {
      kind: 'timed',
      startsAt: instant,
      endsAt: '2026-09-10T09:00:00-04:00',
      timeZone: 'America/New_York',
    };
    const point = mapCalendarOccurrence(source, { sourceById });
    const rendered = mapCalendarEventToFullCalendar(point);

    expect(point.start).toBe(instant);
    expect(point.end).toBe(source.occurrence.time.endsAt);
    expect(point.isReadOnly).toBe(false);
    expect(canEditCalendarEventTime(point)).toBe(false);
    expect(rendered.start).toBe(instant);
    expect(rendered.end).toBe('2026-09-10T13:00:00.001Z');
    expect(rendered.allDay).toBe(false);
    expect(rendered.startEditable).toBe(false);
    expect(rendered.durationEditable).toBe(false);
  });

  it('fixes a guest’s event in place unless the organizer lets them modify it', () => {
    const guest = {
      editDetails: false,
      inviteGuests: true,
      removeGuests: false,
      setGuestPolicy: false,
      rsvp: true,
      organize: false,
    };
    const source = item([copy('primary')]);
    source.event.viewerCan = guest;
    const invited = mapCalendarEventToFullCalendar(
      mapCalendarOccurrence(source, { sourceById })
    );
    source.event.viewerCan = { ...guest, editDetails: true };
    const modifiable = mapCalendarEventToFullCalendar(
      mapCalendarOccurrence(source, { sourceById })
    );

    expect(invited.startEditable).toBe(false);
    expect(invited.durationEditable).toBe(false);
    expect(modifiable.startEditable).toBe(true);
    expect(modifiable.durationEditable).toBe(true);
  });

  it('fixes a snapshot of a shared meeting in place', () => {
    const source = item([copy('primary')]);
    source.event.isSnapshot = true;
    source.event.viewerCan = {
      editDetails: false,
      inviteGuests: false,
      removeGuests: false,
      setGuestPolicy: false,
      rsvp: false,
      organize: false,
    };
    const snapshot = mapCalendarEventToFullCalendar(
      mapCalendarOccurrence(source, { sourceById })
    );

    expect(snapshot.startEditable).toBe(false);
    expect(snapshot.durationEditable).toBe(false);
  });

  it('keeps the occurrence identity and displayed title on the rendered event', () => {
    const rendered = mapCalendarEventToFullCalendar(
      mapCalendarOccurrence(item([copy('primary'), sharedCopy]), {
        sourceById,
        isSourceVisible: hidden('primary'),
      })
    );

    expect(rendered.id).toBe('["event","2026-09-10T13:00:00+00:00"]');
    expect(rendered.title).toBe('[teo] OOO');
    expect(rendered.extendedProps?.calendarEventId).toBe(rendered.id);
  });
});

describe('calendarEventTimeLock', () => {
  const event = (
    change: (source: CalendarOccurrenceItem) => void = () => {}
  ): CalendarEvent => {
    const source = item([copy('primary')]);
    // What the server gives the viewer on their own event.
    source.event.viewerCan = organizer;
    change(source);
    return mapCalendarOccurrence(source, { sourceById: inboxSources });
  };
  const inboxSources = new Map([
    [PRIMARY.id, { ...PRIMARY, emailAddress: 'teo@example.com' }],
  ]);
  const attendee = (email: string, isOrganizer = false) => ({
    email,
    isOptional: false,
    isOrganizer,
    isSelf: false,
    responseStatus: 'needs_action' as const,
  });
  // Someone else's meeting the calendar's inbox is invited to under its own
  // address.
  const invitedAsGuest = (source: CalendarOccurrenceItem) => {
    source.event.organizerEmail = 'alex@example.com';
    source.event.attendees = [
      attendee('alex@example.com', true),
      attendee('Teo@Example.com'),
    ];
  };
  // Someone else's meeting the calendar's inbox reached through a group: no
  // row of its own, so the server gives the viewer nothing.
  const throughGroup = (source: CalendarOccurrenceItem) => {
    source.event.organizerEmail = 'alex@example.com';
    source.event.attendees = [
      attendee('alex@example.com', true),
      attendee('team@example.com'),
    ];
    source.event.viewerCan = NO_VIEWER_CAPABILITIES;
  };
  const organizer = {
    editDetails: true,
    inviteGuests: true,
    removeGuests: true,
    setGuestPolicy: true,
    rsvp: false,
    organize: true,
  };
  const guest = {
    ...NO_VIEWER_CAPABILITIES,
    inviteGuests: true,
    rsvp: true,
  };
  const timed = (startsAt: string, endsAt: string) =>
    event((source) => {
      source.occurrence.time = { kind: 'timed', startsAt, endsAt };
    });

  it('gives no reason for an event the calendar moves', () => {
    const movable = event();
    expect(calendarEventTimeLock(movable)).toBeUndefined();
    expect(mapCalendarEventToFullCalendar(movable).startEditable).toBe(true);
  });

  it('says why each event the calendar keeps in place won’t move', () => {
    const cases: [CalendarEvent, CalendarEventTimeLock][] = [
      [
        event((source) => {
          source.event.sources = [copy('primary', { isReadOnly: true })];
        }),
        'read-only',
      ],
      [
        {
          ...event(),
          teamProjection: { ownerId: 'macro|sam@example.com', kind: 'details' },
        },
        'read-only',
      ],
      [
        event((source) => {
          source.event.viewerCan = guest;
        }),
        'organizer-only',
      ],
      [
        event((source) => {
          source.event.isSnapshot = true;
        }),
        'organizer-only',
      ],
      [event(throughGroup), 'organizer-only'],
      [
        event((source) => {
          source.event.recurrenceLines = ['RRULE:FREQ=WEEKLY'];
        }),
        'repeating',
      ],
      [timed('2026-09-10T13:00:00Z', '2026-09-10T13:00:00Z'), 'open-event'],
      [timed('2026-09-10T13:00:00Z', '2026-09-12T13:00:00Z'), 'open-event'],
    ];
    for (const [locked, lock] of cases) {
      expect(calendarEventTimeLock(locked)).toBe(lock);
      expect(mapCalendarEventToFullCalendar(locked).startEditable).toBe(false);
    }
  });

  it('says a repeating event the viewer can’t change can’t be changed', () => {
    const repeating = (
      change: (source: CalendarOccurrenceItem) => void
    ): CalendarEvent[] => [
      // The series, and one of its occurrences.
      event((source) => {
        source.event.recurrenceLines = ['RRULE:FREQ=WEEKLY'];
        change(source);
      }),
      event((source) => {
        source.occurrence.recurrenceId = '20260910T130000Z';
        change(source);
      }),
    ];
    const cases: [CalendarEvent[], CalendarEventTimeLock][] = [
      [
        repeating((source) => {
          source.event.sources = [copy('primary', { isReadOnly: true })];
        }),
        'read-only',
      ],
      [
        repeating(() => {}).map((occurrence) => ({
          ...occurrence,
          teamProjection: { ownerId: 'macro|sam@example.com', kind: 'busy' },
        })),
        'read-only',
      ],
      [
        repeating((source) => {
          source.event.viewerCan = guest;
        }),
        'organizer-only',
      ],
      [
        repeating((source) => {
          source.event.isSnapshot = true;
        }),
        'organizer-only',
      ],
      [repeating(throughGroup), 'organizer-only'],
      [repeating(() => {}), 'repeating'],
    ];
    for (const [occurrences, lock] of cases)
      for (const occurrence of occurrences)
        expect(calendarEventTimeLock(occurrence)).toBe(lock);
  });

  it('reads a guest’s rights from the meeting when none came with it', () => {
    // The inbox's own primary calendar, linked so the server can't tie it to
    // the viewer: no capability, not even the answer the guest check reads.
    const meeting = (canModify: boolean) =>
      [
        (source: CalendarOccurrenceItem) => {
          source.event.recurrenceLines = ['RRULE:FREQ=WEEKLY'];
        },
        (source: CalendarOccurrenceItem) => {
          source.occurrence.recurrenceId = '20260910T130000Z';
        },
      ].map((repeat) =>
        event((source) => {
          repeat(source);
          invitedAsGuest(source);
          source.event.viewerCan = NO_VIEWER_CAPABILITIES;
          source.event.guestPolicy = { ...DEFAULT_GUEST_POLICY, canModify };
        })
      );
    for (const occurrence of meeting(false))
      expect(calendarEventTimeLock(occurrence)).toBe('organizer-only');
    for (const occurrence of meeting(true))
      expect(calendarEventTimeLock(occurrence)).toBe('repeating');
  });

  it('leaves an inbox reached through a delegation to its calendar access', () => {
    // The server gives such an inbox no capability, yet lets the viewer
    // change its events by their calendar access.
    const delegated = (change: (source: CalendarOccurrenceItem) => void) =>
      event((source) => {
        source.event.viewerCan = NO_VIEWER_CAPABILITIES;
        change(source);
      });
    const movable = [
      // Its own event, with no guests.
      delegated(() => {}),
      // A meeting the inbox organizes.
      delegated((source) => {
        source.event.organizerEmail = 'teo@example.com';
        source.event.attendees = [
          attendee('teo@example.com', true),
          attendee('alex@example.com'),
        ];
      }),
      // A meeting it is invited to whose organizer lets guests modify it.
      delegated((source) => {
        invitedAsGuest(source);
        source.event.guestPolicy = { ...DEFAULT_GUEST_POLICY, canModify: true };
      }),
      // A meeting made on one of its secondary calendars.
      delegated((source) => {
        source.event.organizerEmail = `c_0123abcd${GOOGLE_GROUP_CALENDAR_DOMAIN}`;
        source.event.attendees = [attendee('alex@example.com')];
      }),
    ];
    // A guest's meeting with a copy on the organizer's calendar too, shared
    // with the viewer to edit: the server moves it through that copy.
    movable.push(
      mapCalendarOccurrence(
        (() => {
          const source = item([copy('primary'), copy('organizer')]);
          invitedAsGuest(source);
          source.event.viewerCan = NO_VIEWER_CAPABILITIES;
          return source;
        })(),
        { sourceById: inboxSources }
      )
    );
    // A guest's meeting on a calendar other than the inbox's primary.
    movable.push(
      mapCalendarOccurrence(
        (() => {
          const source = item([copy('colleague')]);
          invitedAsGuest(source);
          source.event.viewerCan = NO_VIEWER_CAPABILITIES;
          return source;
        })(),
        {
          sourceById: new Map([
            [
              'colleague',
              {
                id: 'colleague',
                name: 'alex@example.com',
                color: 'green',
                emailAddress: 'teo@example.com',
                isPrimary: false,
              },
            ],
          ]),
        }
      )
    );
    // Someone else's meeting on a colleague's calendar shared with the
    // viewer to edit, which Google lets its writers change.
    movable.push(
      mapCalendarOccurrence(
        (() => {
          const source = item([copy('colleague')]);
          throughGroup(source);
          return source;
        })(),
        {
          sourceById: new Map([
            [
              'colleague',
              {
                id: 'colleague',
                name: 'alex@example.com',
                color: 'green',
                emailAddress: 'teo@example.com',
                isPrimary: false,
              },
            ],
          ]),
        }
      )
    );
    for (const occurrence of movable) {
      expect(calendarEventTimeLock(occurrence)).toBeUndefined();
      expect(mapCalendarEventToFullCalendar(occurrence).startEditable).toBe(
        true
      );
    }
    // A calendar whose inbox is unknown can't tell, so it stays movable too.
    const unknownInbox = mapCalendarOccurrence(
      (() => {
        const source = item([copy('primary')]);
        throughGroup(source);
        return source;
      })(),
      { sourceById }
    );
    expect(calendarEventTimeLock(unknownInbox)).toBeUndefined();
  });

  it('says a cancelled occurrence is cancelled, whatever else holds it', () => {
    const cancelled = event((source) => {
      source.occurrence.isCancelled = true;
      source.event.recurrenceLines = ['RRULE:FREQ=WEEKLY'];
    });
    expect(calendarEventTimeLock(cancelled)).toBe('cancelled');
    expect(mapCalendarEventToFullCalendar(cancelled).startEditable).toBe(false);
  });

  it('says each reason in one line', () => {
    expect(calendarEventTimeLockMessage('cancelled')).toBe(
      "Cancelled events can't be moved"
    );
    expect(calendarEventTimeLockMessage('read-only')).toBe(
      'This calendar is read-only'
    );
    expect(calendarEventTimeLockMessage('organizer-only')).toBe(
      'Only the organizer can reschedule this event'
    );
    expect(calendarEventTimeLockMessage('repeating')).toBe(
      "Repeating events can't be dragged"
    );
    expect(calendarEventTimeLockMessage('open-event')).toBe(
      'Open the event to change its time'
    );
  });
});

describe('lockedDragOffset', () => {
  it('follows the pointer up to the drag threshold, then resists up to the limit', () => {
    expect(lockedDragOffset(3, 0)).toEqual({ x: 3, y: 0 });
    expect(lockedDragOffset(20, 0).x).toBeCloseTo(6, 0);
    expect(lockedDragOffset(80, 0).x).toBeCloseTo(8, 0);
    expect(lockedDragOffset(10_000, 0).x).toBeLessThanOrEqual(
      LOCKED_DRAG_LIMIT_PX
    );
  });

  it('keeps the direction of the pull', () => {
    const up = lockedDragOffset(0, -20);
    expect(up.x).toBe(0);
    expect(up.y).toBeCloseTo(-6, 0);
    const diagonal = lockedDragOffset(-60, 80);
    expect(Math.hypot(diagonal.x, diagonal.y)).toBeCloseTo(
      Math.hypot(lockedDragOffset(100, 0).x, 0)
    );
    expect(diagonal.x / diagonal.y).toBeCloseTo(-60 / 80);
  });
});

describe('canRsvpToCalendarEvent', () => {
  const invite = (change?: (source: CalendarOccurrenceItem) => void) => {
    const source = item([copy('primary')]);
    source.event.viewerCan = { ...NO_VIEWER_CAPABILITIES, rsvp: true };
    source.event.attendees = [
      {
        email: 'host@example.com',
        isOrganizer: true,
        isOptional: false,
        isSelf: false,
        responseStatus: 'accepted',
      },
      {
        email: 'teo@example.com',
        isOrganizer: false,
        isOptional: false,
        isSelf: true,
        responseStatus: 'needs_action',
      },
    ];
    change?.(source);
    return mapCalendarOccurrence(source, { sourceById });
  };

  it('allows RSVP only when the viewer can answer a live, own-calendar invitation', () => {
    expect(canRsvpToCalendarEvent(invite())).toBe(true);
    expect(
      canRsvpToCalendarEvent(
        invite((source) => {
          source.event.attendees = [source.event.attendees[1]];
        })
      )
    ).toBe(true);
    expect(
      canRsvpToCalendarEvent(
        invite((source) => {
          source.event.viewerCan = {
            ...NO_VIEWER_CAPABILITIES,
            rsvp: true,
            organize: true,
          };
          source.event.attendees = [
            { ...source.event.attendees[0], isSelf: true },
            { ...source.event.attendees[1], isSelf: false },
          ];
        })
      )
    ).toBe(true);
    expect(
      canRsvpToCalendarEvent(
        invite((source) => {
          source.event.viewerCan = {
            ...NO_VIEWER_CAPABILITIES,
            rsvp: true,
            organize: true,
          };
          source.event.attendees = [
            { ...source.event.attendees[0], isSelf: true },
          ];
        })
      )
    ).toBe(false);
    expect(
      canRsvpToCalendarEvent(
        invite((source) => {
          source.event.viewerCan = NO_VIEWER_CAPABILITIES;
        })
      )
    ).toBe(false);
    expect(
      canRsvpToCalendarEvent(
        invite((source) => {
          source.event.attendees = [source.event.attendees[0]];
        })
      )
    ).toBe(false);
    expect(
      canRsvpToCalendarEvent(
        invite((source) => {
          source.occurrence.isCancelled = true;
        })
      )
    ).toBe(false);
    expect(
      canRsvpToCalendarEvent(
        invite((source) => {
          source.event.viewerCan = {
            ...NO_VIEWER_CAPABILITIES,
            rsvp: true,
            organize: false,
          };
          source.event.attendees = [
            { ...source.event.attendees[0], isSelf: true },
          ];
        })
      )
    ).toBe(false);
    expect(
      canRsvpToCalendarEvent({
        ...invite(),
        teamProjection: { ownerId: 'macro|sam@example.com', kind: 'details' },
      })
    ).toBe(false);
  });
});

describe('calendarEventTimeFromFullCalendar', () => {
  const systemTimeZone = process.env.TZ;

  it('preserves an event’s own time zone when dragged in another device zone', () => {
    process.env.TZ = 'America/New_York';
    try {
      const source = item([copy('primary')]);
      source.event.time = {
        kind: 'timed',
        startsAt: '2026-12-11T15:00:00Z',
        endsAt: '2026-12-11T16:00:00Z',
        timeZone: 'Asia/Tokyo',
      };
      const occurrence = mapCalendarOccurrence(source, { sourceById });

      expect(
        calendarEventTimeFromFullCalendar(
          {
            allDay: false,
            start: new Date('2026-12-12T15:00:00Z'),
            end: new Date('2026-12-12T16:00:00Z'),
          },
          occurrence
        )
      ).toEqual({
        kind: 'timed',
        startsAt: '2026-12-12T15:00:00.000Z',
        endsAt: '2026-12-12T16:00:00.000Z',
        timeZone: 'Asia/Tokyo',
      });
    } finally {
      process.env.TZ = systemTimeZone;
    }
  });

  it('does not stamp the device time zone onto a zoneless event', () => {
    process.env.TZ = 'America/New_York';
    try {
      const source = item([copy('primary')]);
      source.occurrence.time = {
        kind: 'timed',
        startsAt: '2026-12-11T15:00:00Z',
        endsAt: '2026-12-11T16:00:00Z',
        timeZone: null,
      };
      source.event.time = {
        kind: 'timed',
        startsAt: '2026-12-11T15:00:00Z',
        endsAt: '2026-12-11T16:00:00Z',
        timeZone: null,
      };
      const occurrence = mapCalendarOccurrence(source, { sourceById });
      expect(occurrence.timeZone).toBeUndefined();

      const updated = calendarEventTimeFromFullCalendar(
        {
          allDay: false,
          start: new Date('2026-12-12T15:00:00Z'),
          end: new Date('2026-12-12T16:00:00Z'),
        },
        occurrence
      );
      expect(updated).toEqual({
        kind: 'timed',
        startsAt: '2026-12-12T15:00:00.000Z',
        endsAt: '2026-12-12T16:00:00.000Z',
      });
      expect(updated && 'timeZone' in updated).toBe(false);
    } finally {
      process.env.TZ = systemTimeZone;
    }
  });

  it('converts all-day ranges without shifting across device offsets and rejects empty spans', () => {
    process.env.TZ = 'America/New_York';
    try {
      expect(
        calendarEventTimeFromFullCalendar(
          {
            allDay: true,
            start: new Date('2026-12-12T00:00:00Z'),
            end: new Date('2026-12-13T00:00:00Z'),
            startStr: '2026-12-12',
            endStr: '2026-12-13',
          },
          { timeZone: undefined }
        )
      ).toEqual({
        kind: 'allDay',
        startDate: '2026-12-12',
        endDate: '2026-12-13',
      });

      const instant = new Date('2026-12-12T15:00:00Z');
      expect(
        calendarEventTimeFromFullCalendar(
          { allDay: false, start: instant, end: instant },
          { timeZone: 'UTC' }
        )
      ).toBeUndefined();
    } finally {
      process.env.TZ = systemTimeZone;
    }
  });
});

describe('grid time zone projection', () => {
  it('projects multi-day midnight crossings and DST offsets in the active zone', () => {
    const source = item([copy('primary')]);
    source.occurrence.time = {
      kind: 'timed',
      startsAt: '2026-12-12T01:00:00Z',
      endsAt: '2026-12-12T06:00:00Z',
      timeZone: null,
    };
    source.event.time = source.occurrence.time;
    const occurrence = mapCalendarOccurrence(source, { sourceById });

    const inUtc = mapCalendarEventToFullCalendar(occurrence, 'UTC');
    expect(inUtc.allDay).toBe(false);
    expect(inUtc.startEditable).toBe(true);
    expect(calendarEventTimeLock(occurrence, 'UTC')).toBeUndefined();

    const inNewYork = mapCalendarEventToFullCalendar(
      occurrence,
      'America/New_York'
    );
    expect(inNewYork.allDay).toBe(true);
    expect(inNewYork.start).toBe('2026-12-11');
    expect(inNewYork.end).toBe('2026-12-13');
    expect(inNewYork.startEditable).toBe(false);
    expect(calendarEventTimeLock(occurrence, 'America/New_York')).toBe(
      'open-event'
    );

    // Before and after the March 8, 2026 spring-forward transition in New York:
    expect(
      zonedOffsetMinutesForArray([2026, 2, 8, 1, 30, 0, 0], 'America/New_York')
    ).toBe(-300);
    expect(
      zonedOffsetMinutesForArray([2026, 2, 8, 3, 30, 0, 0], 'America/New_York')
    ).toBe(-240);
    // Half-hour zone (India, UTC+5:30):
    expect(
      zonedOffsetMinutesForArray([2026, 11, 11, 22, 30, 0, 0], 'Asia/Kolkata')
    ).toBe(330);
    expect(
      zonedTimestampToArray(
        Date.parse('2026-12-11T18:30:00.250Z'),
        'Asia/Kolkata'
      )
    ).toEqual([2026, 11, 12, 0, 0, 0, 250]);
  });
});
