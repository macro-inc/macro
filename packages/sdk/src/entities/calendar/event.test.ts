import { describe, expect, test } from 'bun:test';
import type { CalendarEvent as CalendarEventRecord } from '../../../generated/calendar/types.gen';
import { MacroError } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { CalendarEvent } from './event';

const client = new Proxy({} as MacroClient, {
  get() {
    throw new Error('Seeded state access must not fetch');
  },
});

const record: CalendarEventRecord = {
  id: 'event-1',
  ownerId: 'macro|user@example.com',
  calendarId: 'calendar-1',
  icalUid: 'ical-1',
  title: 'Standup',
  description: 'Daily sync',
  location: 'Room 1',
  attendees: [],
  recurrenceLines: [],
  sequence: 0,
  status: 'confirmed',
  isReadOnly: false,
  time: {
    kind: 'timed',
    startsAt: '2026-01-01T09:00:00Z',
    endsAt: '2026-01-01T09:15:00Z',
  },
  transparency: 'opaque',
  visibility: 'default',
  guestPolicy: {
    canModify: false,
    canInviteOthers: true,
    canSeeOtherGuests: true,
  },
  isSnapshot: false,
  viewerCan: {
    editDetails: true,
    inviteGuests: true,
    removeGuests: true,
    setGuestPolicy: true,
    rsvp: false,
    organize: true,
  },
  createdAt: '2026-01-01T00:00:00Z',
  updatedAt: '2026-01-01T00:00:00Z',
};

describe('CalendarEvent', () => {
  test('a seeded handle reads fields without fetching', async () => {
    const event = CalendarEvent.fromRecord(client, record);
    expect(event.id).toBe('event-1');
    expect(await event.title()).toBe('Standup');
    expect(await event.description()).toBe('Daily sync');
    expect(await event.isReadOnly()).toBe(false);
    expect(await event.status()).toBe('confirmed');
    expect(await event.record()).toEqual(record);
  });

  test('calendarId is exposed as a Calendar handle', async () => {
    const event = CalendarEvent.fromRecord(client, record);
    const calendar = await event.calendar();
    expect(calendar?.id).toBe('calendar-1');
  });

  test('a bare byId handle has no fetch endpoint', async () => {
    const event = CalendarEvent.byId(client, 'event-2');
    expect(event.id).toBe('event-2');
    await expect(event.title()).rejects.toBeInstanceOf(MacroError);
  });
});

/** A client whose calendar mutations record their requests and echo `record`. */
function recordingClient() {
  const requests: { operation: string; options: unknown }[] = [];
  const echo =
    (operation: string) =>
    async (options: unknown): Promise<{ data: CalendarEventRecord }> => {
      requests.push({ operation, options });
      return { data: record };
    };
  const client = {
    calendar: {
      updateCalendarEvent: echo('update'),
      deleteCalendarEvent: echo('delete'),
      inviteCalendarEventGuests: echo('invite'),
    },
  } as unknown as MacroClient;
  return { client, requests };
}

describe('switching an event to a Macro call', () => {
  test('update asks the service for the call', async () => {
    const { client: recording, requests } = recordingClient();

    await CalendarEvent.byId(recording, 'event-1').update({ macroCall: true });

    expect(requests).toEqual([
      {
        operation: 'update',
        options: expect.objectContaining({
          body: expect.objectContaining({ macroCall: true }),
        }),
      },
    ]);
  });
});

describe('naming the copy of a meeting held by several inboxes', () => {
  test('update, delete and inviteGuests send the copy inbox', async () => {
    const { client: recording, requests } = recordingClient();
    const event = CalendarEvent.byId(recording, 'event-1');

    await event.update({ title: 'Renamed', inbox: 'owner@example.com' });
    await event.delete({ inbox: 'owner@example.com' });
    await event.inviteGuests({
      guests: [{ email: 'new@example.com' }],
      inbox: 'owner@example.com',
    });

    expect(requests).toEqual([
      {
        operation: 'update',
        options: expect.objectContaining({
          body: expect.objectContaining({
            title: 'Renamed',
            inbox: 'owner@example.com',
          }),
        }),
      },
      {
        operation: 'delete',
        options: expect.objectContaining({
          query: expect.objectContaining({ inbox: 'owner@example.com' }),
        }),
      },
      {
        operation: 'invite',
        options: expect.objectContaining({
          body: expect.objectContaining({ inbox: 'owner@example.com' }),
        }),
      },
    ]);
  });
});

describe('reading an event by id', () => {
  test('preview reads a bare handle through the mention preview route', async () => {
    const requests: unknown[] = [];
    const previewing = {
      storage: {
        mentionPreviews: async (options: unknown) => {
          requests.push(options);
          return {
            data: {
              items: [
                {
                  eventId: 'event-2',
                  type: 'access',
                  event: {
                    title: 'Partner sync',
                    description: 'Agenda',
                    location: 'Room 2',
                    time: {
                      kind: 'timed',
                      startsAt: '2026-12-08T15:00:00Z',
                      endsAt: '2026-12-08T15:30:00Z',
                    },
                    isRecurring: false,
                    attendeeCount: 3,
                    organizerName: 'Organizer',
                    organizerEmail: 'organizer@example.com',
                    occurrenceKey: 'occurrence-1',
                    updatedAt: '2026-12-01T00:00:00Z',
                    viewerCopy: 'invitation',
                    viewerEventId: 'event-3',
                    viewerCalendarIds: ['calendar-1'],
                    canRequestToJoin: false,
                    joinRequestStatus: null,
                  },
                },
              ],
            },
          };
        },
      },
    } as unknown as MacroClient;

    const preview = await CalendarEvent.byId(previewing, 'event-2').preview({
      occurrenceKey: 'occurrence-1',
    });

    expect(requests).toEqual([
      expect.objectContaining({
        body: {
          items: [{ eventId: 'event-2', occurrenceKey: 'occurrence-1' }],
        },
      }),
    ]);
    expect(preview.title).toBe('Partner sync');
    expect(preview.description).toBe('Agenda');
    expect(preview.attendeeCount).toBe(3);
    expect(preview.copy).toBe('invitation');
    expect(preview.ownCopy?.id).toBe('event-3');
    expect(preview.calendars.map((calendar) => calendar.id)).toEqual([
      'calendar-1',
    ]);
  });

  test('preview says when the event is missing or hidden', async () => {
    const answering = (type: string) =>
      ({
        storage: {
          mentionPreviews: async () => ({
            data: { items: [{ eventId: 'event-2', type }] },
          }),
        },
      }) as unknown as MacroClient;

    await expect(
      CalendarEvent.byId(answering('does_not_exist'), 'event-2').preview(),
    ).rejects.toThrow(/does not exist/);
    await expect(
      CalendarEvent.byId(answering('no_access'), 'event-2').preview(),
    ).rejects.toThrow(/cannot see/);
  });

  test('reading a field on a bare handle points at preview', async () => {
    await expect(CalendarEvent.byId(client, 'event-2').title()).rejects.toThrow(
      /preview\(\)/,
    );
  });
});
