import { CalendarMutationError } from '@queries/calendar/graphql/mutations';
import { createRoot, createSignal } from 'solid-js';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createCalendarEventFormController } from '../components/composer/create-calendar-event-form-controller';
import {
  calendarEventToEditorInitialValues,
  type EventEditorSubmitValues,
} from '../components/composer/event-form-model';
import { type CalendarEvent, DEFAULT_GUEST_POLICY } from '../types';
import { useEventEditor } from './use-event-editor';

const mocks = vi.hoisted(() => ({
  createEvent: vi.fn(),
  createMeeting: vi.fn(),
  failure: vi.fn(),
  alert: vi.fn(),
  updateEvent: vi.fn(),
  inviteGuests: vi.fn(),
  updateMeeting: vi.fn(),
  fetchMeeting: vi.fn(),
  quickCalls: true,
  quickCallsLoading: false,
  queuedIds: new Set<string>(),
  calendars: [] as unknown[],
}));

vi.mock('@core/util/webOrigin', () => ({
  getWebOrigin: () => 'https://macro.com',
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { failure: mocks.failure, alert: mocks.alert },
}));
vi.mock('@core/user', () => ({
  recipientEntityMapper: () => (value: unknown) => value,
}));
vi.mock('@queries/calendar/calendars', () => ({
  useVisibleCalendarsQuery: () => ({
    get data() {
      return mocks.calendars;
    },
    isSuccess: true,
  }),
}));
vi.mock('@queries/calendar/mutations', () => ({
  useCreateCalendarEventMutation: () => ({
    mutateAsync: mocks.createEvent,
    isPending: false,
  }),
  useUpdateCalendarEventMutation: () => ({
    mutateAsync: mocks.updateEvent,
    isPending: false,
  }),
  useInviteCalendarEventGuestsMutation: () => ({
    mutateAsync: mocks.inviteGuests,
    isPending: false,
  }),
  isCalendarEventGone: (error: unknown) =>
    ['not_found', 'occurrence_not_found'].includes(
      (error as { code?: string }).code ?? ''
    ),
  isGuestEditRefused: (error: unknown) =>
    (error as { code?: string }).code === 'guests_cannot_modify',
  serverIssuedEventId: (id: string) =>
    mocks.queuedIds.has(id) ? undefined : id,
}));
vi.mock('@queries/call/meetings', () => ({
  useCreateMeetingMutation: () => ({ mutateAsync: mocks.createMeeting }),
  useUpdateMeetingMutation: () => ({ mutateAsync: mocks.updateMeeting }),
  fetchMeeting: mocks.fetchMeeting,
}));

const values: EventEditorSubmitValues = {
  title: 'Planning',
  time: {
    kind: 'timed',
    startsAt: '2026-09-22T14:00:00Z',
    endsAt: '2026-09-22T15:00:00Z',
    timeZone: 'America/New_York',
  },
  location: 'Meeting room',
  description: '<p>Roadmap discussion</p>',
  conferenceChoice: 'macro',
  guestEmails: ['guest@example.com'],
};

const savedEvent: CalendarEvent = {
  id: 'event-1',
  eventId: 'event-1',
  occurrenceKey: '2026-09-22T14:00:00Z',
  isCancelled: false,
  isReadOnly: false,
  guestPolicy: DEFAULT_GUEST_POLICY,
  // The viewer's own event with no guests yet: they organize it.
  viewerCan: {
    editDetails: true,
    inviteGuests: true,
    removeGuests: true,
    setGuestPolicy: true,
    rsvp: false,
    organize: true,
  },
  attendees: [],
  recurrenceLines: [],
  title: 'Planning',
  start: '2026-09-22T14:00:00Z',
  end: '2026-09-22T15:00:00Z',
  allDay: false,
  sourceCalendarIds: ['calendar-1'],
  calendarId: 'calendar-1',
  calendar: { id: 'calendar-1', name: 'Calendar', color: '#336699' },
  visibleCalendars: [],
  location: 'https://macro.com/app/meet/8m8mGwzHqxzYjeIN5-nJRquRbzyTEhGF',
  description:
    '<p>Join Macro call: <a href="https://macro.com/app/meet/8m8mGwzHqxzYjeIN5-nJRquRbzyTEhGF">https://macro.com/app/meet/8m8mGwzHqxzYjeIN5-nJRquRbzyTEhGF</a></p>',
};

beforeEach(() => {
  vi.clearAllMocks();
  mocks.calendars = [];
  mocks.quickCalls = true;
  mocks.quickCallsLoading = false;
  mocks.createEvent.mockResolvedValue({
    id: 'event-1',
    calendarId: 'calendar-1',
  });
  mocks.updateEvent.mockResolvedValue({ id: 'event-1' });
  mocks.inviteGuests.mockResolvedValue({ id: 'event-1' });
  mocks.createMeeting.mockResolvedValue({
    shareToken: '8m8mGwzHqxzYjeIN5-nJRquRbzyTEhGF',
  });
  mocks.fetchMeeting.mockResolvedValue({ id: 'meeting-1' });
  mocks.updateMeeting.mockResolvedValue({ id: 'meeting-1' });
});

describe('editing event times', () => {
  function editorFor(
    overrides: Partial<CalendarEvent> = {},
    macroCallsEnabled = false
  ) {
    return createRoot((dispose) => {
      const event: CalendarEvent = {
        ...savedEvent,
        location: '',
        description: '',
        recurrenceLines: ['RRULE:FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR'],
        reminders: {
          useDefault: false,
          overrides: [{ method: 'popup', minutes: 10 }],
        },
        ...overrides,
      };
      const onSaved = vi.fn();
      const editor = useEventEditor({
        event: () => event,
        onSaved,
        macroCallsEnabled: () => macroCallsEnabled,
      });
      const form = createCalendarEventFormController({
        initialValue: calendarEventToEditorInitialValues(event),
        isEdit: true,
        calendarOptions: editor.calendarOptions,
        guestOptions: () => [],
      });
      return { editor, form, event, onSaved, dispose };
    });
  }

  it('preserves pasted Macro links when saving unrelated edits', async () => {
    const { editor, form, event, dispose } = editorFor({
      location: savedEvent.location,
      description: '<p>Meeting notes</p>',
    });
    try {
      expect(form.state().location).toBe(event.location);
      expect(form.state().conference).toBe('none');
      form.setField('title', 'Updated title');
      await editor.save(form.submitValues()!);
      expect(mocks.updateEvent.mock.lastCall?.[0].patch).toEqual({
        title: 'Updated title',
      });
    } finally {
      dispose();
    }
  });

  it('leaves detaching the previous provider conference to the Macro call write', async () => {
    const { editor, form, dispose } = editorFor(
      {
        conferenceProvider: 'google_meet',
        conferenceUrl: 'https://meet.google.com/abc-defg-hij',
      },
      true
    );
    try {
      form.setField('conference', 'macro');
      await editor.save(form.submitValues()!);
      const patch = mocks.updateEvent.mock.lastCall?.[0].patch;
      expect(patch).toMatchObject({ macroCall: true });
      expect(patch).not.toHaveProperty('conference');
    } finally {
      dispose();
    }
  });

  it('syncs an existing point call title without writing a zero-duration schedule', async () => {
    const { editor, form, dispose } = editorFor(
      {
        start: savedEvent.start,
        end: savedEvent.start,
        location: savedEvent.location,
        description: savedEvent.description,
      },
      true
    );
    try {
      form.setField('title', 'Updated point call');
      await editor.save(form.submitValues()!);
      expect(mocks.updateEvent.mock.lastCall?.[0].patch).toEqual({
        title: 'Updated point call',
      });
      expect(mocks.updateMeeting).toHaveBeenCalledWith({
        meetingId: 'meeting-1',
        title: 'Updated point call',
      });
      expect(editor.saveError()).toBeUndefined();
      expect(mocks.alert).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });

  it('syncs a positive schedule when an imported point gains duration', async () => {
    const { editor, form, dispose } = editorFor(
      {
        start: savedEvent.start,
        end: savedEvent.start,
        location: savedEvent.location,
        description: savedEvent.description,
      },
      true
    );
    try {
      form.setField('end', form.state().end.replace('14:00', '15:00'));
      const submitted = form.submitValues()!;
      expect(submitted.time.kind).toBe('timed');
      await editor.save(submitted);
      expect(mocks.updateMeeting).toHaveBeenCalledWith({
        meetingId: 'meeting-1',
        title: 'Planning',
        scheduledStart: '2026-09-22T14:00:00.000Z',
        scheduledEnd: '2026-09-22T15:00:00.000Z',
      });
    } finally {
      dispose();
    }
  });

  it('rejects adding a point call before any calendar or meeting mutation', async () => {
    const { editor, form, onSaved, dispose } = editorFor(
      {
        start: savedEvent.start,
        end: savedEvent.start,
      },
      true
    );
    try {
      form.setField('conference', 'macro');
      form.setField('title', 'A new point call');
      await editor.save(form.submitValues()!);
      expect(editor.saveError()).toBe(
        'Give this event a duration before adding a Macro call.'
      );
      expect(editor.pending()).toBe(false);
      expect(mocks.updateEvent).not.toHaveBeenCalled();
      expect(mocks.createMeeting).not.toHaveBeenCalled();
      expect(mocks.updateMeeting).not.toHaveBeenCalled();
      expect(onSaved).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });

  describe.each(['all', 'this_event'] as const)('%s scope', (scope) => {
    it('edits imported point metadata without sending a time patch', async () => {
      const { editor, form, dispose } = editorFor({
        start: '2026-09-22T10:00:37-04:00',
        end: '2026-09-22T10:00:37-04:00',
      });
      try {
        form.setField('title', 'Updated point title');
        expect(form.canSave()).toBe(true);
        expect(form.dateRangeError()).toBeUndefined();
        const submitted = form.submitValues();
        expect(submitted?.time).toMatchObject({
          startsAt: '2026-09-22T10:00:37-04:00',
          endsAt: '2026-09-22T10:00:37-04:00',
        });
        await editor.save(submitted!, scope);
        expect(mocks.updateEvent).toHaveBeenCalledOnce();
        expect(mocks.updateEvent.mock.lastCall?.[0].patch).toEqual({
          title: 'Updated point title',
        });
      } finally {
        dispose();
      }
    });

    it('requires positive duration when changing an imported point time', () => {
      const { form, dispose } = editorFor({
        start: '2026-09-22T14:00:00Z',
        end: '2026-09-22T14:00:00Z',
      });
      try {
        form.setField('start', '2026-09-23T14:00');
        form.setField('end', '2026-09-23T14:00');
        expect(form.canSave()).toBe(false);
        expect(form.submitValues()).toBeUndefined();
        expect(form.dateRangeError()).toBe(
          'End time must be after the start time.'
        );
        form.setField('end', '2026-09-23T14:30');
        expect(form.canSave()).toBe(true);
      } finally {
        dispose();
      }
    });

    it.each([
      'RRULE:FREQ=WEEKLY;WKST=SU;INTERVAL=1;BYDAY=MO,TU,WE,TH,FR',
      'RRULE:BYDAY=FR,TH,WE,TU,MO;FREQ=WEEKLY',
      'RRULE:FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR;UNTIL=20261231T180000Z',
    ])('removes only reminders without rewriting %s', async (rule) => {
      const { editor, form, onSaved, dispose } = editorFor({
        recurrenceLines: [rule],
      });
      try {
        form.setReminderMinutes([]);
        await editor.save(form.submitValues()!, scope);
        expect(mocks.updateEvent).toHaveBeenCalledOnce();
        expect(mocks.updateEvent.mock.lastCall?.[0].patch).toEqual({
          reminders: { useDefault: false, overrides: [] },
        });
        expect(onSaved).toHaveBeenCalledOnce();
      } finally {
        dispose();
      }
    });

    it.each([
      { label: 'timed', overrides: {} },
      {
        label: 'timed with seconds and an explicit offset',
        overrides: {
          start: '2026-09-22T10:00:37-04:00',
          end: '2026-09-22T11:00:42-04:00',
        },
      },
      {
        label: 'all-day',
        overrides: {
          allDay: true,
          start: '2026-09-22',
          end: '2026-09-24',
        },
      },
    ])(
      'preserves $label timing when only reminders change',
      async ({ overrides }) => {
        const { editor, form, event, onSaved, dispose } = editorFor(overrides);
        try {
          form.setReminderMinutes([5]);
          const submitted = form.submitValues();
          expect(submitted).toBeDefined();
          await editor.save(submitted!, scope);

          expect(mocks.updateEvent).toHaveBeenCalledOnce();
          const request = mocks.updateEvent.mock.lastCall?.[0];
          expect(request.scope).toBe(scope);
          expect(request.recurrenceId).toBe(
            scope === 'this_event' ? event.occurrenceKey : undefined
          );
          expect(request.patch).toEqual({
            reminders: {
              useDefault: false,
              overrides: [{ method: 'popup', minutes: 5 }],
            },
          });
          expect(onSaved).toHaveBeenCalledOnce();
          expect(mocks.failure).not.toHaveBeenCalled();
        } finally {
          dispose();
        }
      }
    );

    it.each(['start', 'end', 'allDay'] as const)(
      'still sends intentional %s changes',
      async (field) => {
        const { editor, form, dispose } = editorFor();
        try {
          if (field === 'allDay') form.setAllDay(true);
          else if (field === 'start') form.setStart('2026-09-21T18:00');
          else form.setField('end', '2026-10-01T18:30');
          const submitted = form.submitValues();
          expect(submitted).toBeDefined();
          await editor.save(submitted!, scope);
          expect(mocks.updateEvent.mock.lastCall?.[0].patch.time).toEqual(
            submitted!.time
          );
        } finally {
          dispose();
        }
      }
    );
  });

  it.each([
    {
      label: 'Google Meet',
      conferenceUrl: 'https://meet.google.com/abc-defg-hij',
      conferenceProvider: 'google_meet' as const,
      location: 'Meeting room',
      description: '<p>Deploy checklist</p>',
    },
    { label: 'Macro call', location: savedEvent.location },
  ])('sends only reminders on an invited $label event', async (overrides) => {
    const { editor, form, onSaved, dispose } = editorFor({
      ...overrides,
      attendees: [
        {
          email: 'organizer@example.com',
          isOrganizer: true,
          isSelf: false,
          isOptional: false,
          responseStatus: 'accepted',
        },
        {
          email: 'guest@example.com',
          isOrganizer: false,
          isSelf: true,
          isOptional: false,
          responseStatus: 'accepted',
        },
      ],
    });
    mocks.updateEvent.mockImplementationOnce(async ({ patch }) => {
      if (Object.keys(patch).some((field) => field !== 'reminders')) {
        throw new Error('Forbidden');
      }
      return { id: 'event-1' };
    });
    try {
      form.setReminderMinutes([5]);
      await editor.save(form.submitValues()!, 'all');
      expect(mocks.updateEvent).toHaveBeenCalledOnce();
      expect(onSaved).toHaveBeenCalledOnce();
      expect(mocks.failure).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });

  it('closes an unchanged event without sending an empty patch', async () => {
    const { editor, form, onSaved, dispose } = editorFor();
    try {
      await editor.save(form.submitValues()!, 'all');
      expect(mocks.updateEvent).not.toHaveBeenCalled();
      expect(onSaved).toHaveBeenCalledOnce();
    } finally {
      dispose();
    }
  });

  it.each(['title', 'location', 'description'] as const)(
    'still sends intentional %s edits and clearing',
    async (field) => {
      const { editor, form, dispose } = editorFor({
        title: 'Prod Deploy',
        location: 'Meeting room',
        description: '<p>Checklist</p>',
      });
      try {
        form.setField(field, field === 'title' ? 'Updated deploy' : '');
        await editor.save(form.submitValues()!, 'all');
        expect(mocks.updateEvent.mock.lastCall?.[0].patch).toEqual({
          [field]: field === 'title' ? 'Updated deploy' : '',
        });
      } finally {
        dispose();
      }
    }
  );
});

describe('scheduling a Macro call', () => {
  it.each(['off', 'loading'] as const)(
    'saves a calendar event without creating a call when the flag is %s',
    async (state) => {
      mocks.quickCalls = state === 'loading';
      mocks.quickCallsLoading = state === 'loading';
      const saved = vi.fn();
      const [editor, dispose] = createRoot(
        (dispose) =>
          [
            useEventEditor({
              macroCallsEnabled: () =>
                mocks.quickCalls && !mocks.quickCallsLoading,
              event: () => undefined,
              onSaved: saved,
            }),
            dispose,
          ] as const
      );
      try {
        await editor.save(values);
        expect(mocks.createEvent).toHaveBeenCalledOnce();
        expect(mocks.createEvent.mock.calls[0]?.[0]).not.toHaveProperty(
          'macroCall'
        );
        expect(mocks.createMeeting).not.toHaveBeenCalled();
        expect(mocks.updateMeeting).not.toHaveBeenCalled();
        expect(saved).toHaveBeenCalledOnce();
      } finally {
        dispose();
      }
    }
  );

  it('creates the event with its Macro call in a single write', async () => {
    const saved = vi.fn();
    const [editor, dispose] = createRoot(
      (dispose) =>
        [
          useEventEditor({
            macroCallsEnabled: () =>
              mocks.quickCalls && !mocks.quickCallsLoading,
            event: () => undefined,
            onSaved: saved,
          }),
          dispose,
        ] as const
    );
    try {
      await editor.save(values);
      expect(mocks.createEvent).toHaveBeenCalledOnce();
      expect(mocks.createEvent).toHaveBeenCalledWith(
        expect.objectContaining({
          title: 'Planning',
          location: 'Meeting room',
          description: '<p>Roadmap discussion</p>',
          macroCall: true,
        })
      );
      expect(mocks.createMeeting).not.toHaveBeenCalled();
      expect(mocks.updateEvent).not.toHaveBeenCalled();
      expect(editor.saveError()).toBeUndefined();
      expect(saved).toHaveBeenCalledOnce();
    } finally {
      dispose();
    }
  });

  it('closes a confirmed create without navigating when its identity is unavailable', async () => {
    mocks.createEvent.mockResolvedValue(undefined);
    const created = vi.fn();
    const saved = vi.fn();
    const [editor, dispose] = createRoot(
      (dispose) =>
        [
          useEventEditor({
            macroCallsEnabled: () => false,
            event: () => undefined,
            onCreated: created,
            onSaved: saved,
          }),
          dispose,
        ] as const
    );
    try {
      await editor.save(values);
      expect(mocks.createEvent).toHaveBeenCalledOnce();
      expect(created).not.toHaveBeenCalled();
      expect(saved).toHaveBeenCalledOnce();
      expect(mocks.failure).not.toHaveBeenCalled();
      expect(editor.saveError()).toBeUndefined();
    } finally {
      dispose();
    }
  });

  it('reports the created event before it closes', async () => {
    const order: string[] = [];
    const created = vi.fn(() => order.push('created'));
    const [editor, dispose] = createRoot(
      (dispose) =>
        [
          useEventEditor({
            macroCallsEnabled: () => false,
            event: () => undefined,
            onCreated: created,
            onSaved: () => order.push('saved'),
          }),
          dispose,
        ] as const
    );
    try {
      await editor.save(values);
      expect(created).toHaveBeenCalledExactlyOnceWith({
        eventId: 'event-1',
        time: values.time,
      });
      expect(order).toEqual(['created', 'saved']);
    } finally {
      dispose();
    }
  });

  it.each(['off', 'loading'] as const)(
    'preserves an existing Macro link without syncing it while %s',
    async (state) => {
      mocks.quickCalls = state === 'loading';
      mocks.quickCallsLoading = state === 'loading';
      const [editor, dispose] = createRoot(
        (dispose) =>
          [
            useEventEditor({
              macroCallsEnabled: () =>
                mocks.quickCalls && !mocks.quickCallsLoading,
              event: () => savedEvent,
              onSaved: vi.fn(),
            }),
            dispose,
          ] as const
      );
      try {
        await editor.save(values);
        expect(
          mocks.updateEvent.mock.lastCall?.[0].patch.description
        ).toContain(savedEvent.location);
        expect(mocks.createMeeting).not.toHaveBeenCalled();
        expect(mocks.updateMeeting).not.toHaveBeenCalled();
      } finally {
        dispose();
      }
    }
  );

  it('does not sync a call if the flag is disabled while fetching its details', async () => {
    mocks.fetchMeeting.mockImplementation(async () => {
      mocks.quickCalls = false;
      return { id: 'meeting-1' };
    });
    const [editor, dispose] = createRoot(
      (dispose) =>
        [
          useEventEditor({
            event: () => savedEvent,
            onSaved: vi.fn(),
            macroCallsEnabled: () =>
              mocks.quickCalls && !mocks.quickCallsLoading,
          }),
          dispose,
        ] as const
    );
    try {
      await editor.save(values);
      expect(mocks.fetchMeeting).toHaveBeenCalledOnce();
      expect(mocks.updateMeeting).not.toHaveBeenCalled();
      expect(mocks.updateEvent.mock.lastCall?.[0].patch.description).toContain(
        savedEvent.location
      );
    } finally {
      dispose();
    }
  });

  it('clears legacy provider conferencing when no call is chosen on an event carrying both links', async () => {
    const event = {
      ...savedEvent,
      conferenceUrl: 'https://meet.google.com/abc-defg-hij',
      conferenceProvider: 'google_meet' as const,
    };
    const [editor, dispose] = createRoot(
      (dispose) =>
        [
          useEventEditor({
            macroCallsEnabled: () =>
              mocks.quickCalls && !mocks.quickCallsLoading,
            event: () => event,
            onSaved: vi.fn(),
          }),
          dispose,
        ] as const
    );
    try {
      await editor.save({ ...values, conferenceChoice: 'none' });
      expect(mocks.updateEvent.mock.calls[0][0].patch.conference).toBe('none');
      expect(mocks.createMeeting).not.toHaveBeenCalled();
      expect(mocks.updateMeeting).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });

  it.each([
    ['google_meet', 'https://meet.google.com/abc-defg-hij'],
    ['microsoft_teams', 'https://teams.microsoft.com/l/meetup-join/abc'],
  ] as const)(
    'keeps the %s meeting of an event carrying both links when a save keeps its Macro call',
    async (conferenceProvider, conferenceUrl) => {
      const event = { ...savedEvent, conferenceUrl, conferenceProvider };
      const [editor, dispose] = createRoot(
        (dispose) =>
          [
            useEventEditor({
              macroCallsEnabled: () =>
                mocks.quickCalls && !mocks.quickCallsLoading,
              event: () => event,
              onSaved: vi.fn(),
            }),
            dispose,
          ] as const
      );
      try {
        await editor.save({ ...values, conferenceChoice: 'macro' });
        expect(mocks.updateEvent.mock.calls[0][0].patch).not.toHaveProperty(
          'conference'
        );
        expect(mocks.createMeeting).not.toHaveBeenCalled();
        expect(mocks.updateMeeting).toHaveBeenCalledTimes(1);
      } finally {
        dispose();
      }
    }
  );

  it('keeps hidden link content untouched when editing an out-of-office event', async () => {
    const event = { ...savedEvent, eventType: 'out_of_office' as const };
    const [editor, dispose] = createRoot(
      (dispose) =>
        [
          useEventEditor({
            macroCallsEnabled: () =>
              mocks.quickCalls && !mocks.quickCallsLoading,
            event: () => event,
            onSaved: vi.fn(),
          }),
          dispose,
        ] as const
    );
    try {
      const initial = calendarEventToEditorInitialValues(event);
      await editor.save({
        ...values,
        location: initial.location,
        description: initial.description,
        conferenceChoice: 'none',
      });
      expect(mocks.updateEvent.mock.lastCall?.[0].patch).not.toHaveProperty(
        'location'
      );
      expect(mocks.updateEvent.mock.lastCall?.[0].patch).not.toHaveProperty(
        'description'
      );
      expect(mocks.createMeeting).not.toHaveBeenCalled();
      expect(mocks.updateMeeting).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });

  it('creates a Macro call alone when the composer opened with a remembered Google Meet', async () => {
    const [editor, form, dispose] = createRoot(
      (dispose) =>
        [
          useEventEditor({
            macroCallsEnabled: () => true,
            event: () => undefined,
            onSaved: vi.fn(),
          }),
          createCalendarEventFormController({
            initialValue: {
              ...calendarEventToEditorInitialValues({
                ...savedEvent,
                location: '',
                description: '',
              }),
              conference: 'none',
            },
            conferenceIsDefault: true,
            calendarOptions: () => [
              {
                id: 'calendar-1',
                accountId: 'work',
                label: 'Work',
                color: '#000000',
                capabilities: {
                  conferenceProvider: 'google_meet',
                  autoDecline: true,
                  customRecurrence: true,
                  emailReminders: true,
                  guestPolicy: true,
                  removeConference: true,
                  resetRsvp: true,
                },
              },
            ],
            guestOptions: () => [],
            conferencePreference: {
              value: () => 'google_meet',
              remember: () => {},
            },
          }),
          dispose,
        ] as const
    );
    try {
      expect(form.state().conference).toBe('google_meet');
      form.setField('conference', 'macro');
      await editor.save(form.submitValues()!);
      const request = mocks.createEvent.mock.lastCall?.[0];
      expect(request).toMatchObject({ macroCall: true });
      expect(request).not.toHaveProperty('conference');
    } finally {
      dispose();
    }
  });

  it.each(['none', 'google_meet'] as const)(
    'does not attach a Macro call when %s is selected',
    async (conferenceChoice) => {
      const saved = vi.fn();
      const [editor, dispose] = createRoot(
        (dispose) =>
          [
            useEventEditor({
              macroCallsEnabled: () =>
                mocks.quickCalls && !mocks.quickCallsLoading,
              event: () => undefined,
              onSaved: saved,
            }),
            dispose,
          ] as const
      );
      try {
        await editor.save({
          ...values,
          conferenceChoice,
          ...(conferenceChoice === 'google_meet'
            ? { conference: 'google_meet' }
            : {}),
        });
        expect(mocks.createEvent).toHaveBeenCalledOnce();
        expect(mocks.createEvent.mock.lastCall?.[0].conference).toBe(
          conferenceChoice === 'google_meet' ? 'google_meet' : undefined
        );
        expect(mocks.createMeeting).not.toHaveBeenCalled();
        expect(mocks.updateEvent).not.toHaveBeenCalled();
        expect(saved).toHaveBeenCalledOnce();
      } finally {
        dispose();
      }
    }
  );

  it.each(['none', 'google_meet'] as const)(
    'removes a saved Macro link when changed to %s',
    async (conferenceChoice) => {
      const event = {
        ...savedEvent,
        description: `<p>Roadmap discussion</p><p>Join Macro call: <a href="${savedEvent.location}">${savedEvent.location}</a></p>`,
      };
      const [editor, dispose] = createRoot(
        (dispose) =>
          [
            useEventEditor({
              macroCallsEnabled: () =>
                mocks.quickCalls && !mocks.quickCallsLoading,
              event: () => event,
              onSaved: vi.fn(),
            }),
            dispose,
          ] as const
      );
      try {
        const initial = calendarEventToEditorInitialValues(event);
        expect(initial.conference).toBe('macro');
        await editor.save({
          ...values,
          location: initial.location,
          description: initial.description,
          conferenceChoice,
          conference: conferenceChoice,
        });
        expect(mocks.updateEvent.mock.lastCall?.[0].patch).toEqual(
          expect.objectContaining({
            location: '',
            description: '<p>Roadmap discussion</p>',
            conference: conferenceChoice,
          })
        );
        expect(mocks.createMeeting).not.toHaveBeenCalled();
        expect(mocks.updateMeeting).not.toHaveBeenCalled();
      } finally {
        dispose();
      }
    }
  );

  it('adds a Macro call when an event without a call switches to Macro', async () => {
    const event = { ...savedEvent, location: 'Meeting room', description: '' };
    const [editor, dispose] = createRoot(
      (dispose) =>
        [
          useEventEditor({
            macroCallsEnabled: () =>
              mocks.quickCalls && !mocks.quickCallsLoading,
            event: () => event,
            onSaved: vi.fn(),
          }),
          dispose,
        ] as const
    );
    try {
      expect(editor.initialValues()?.conference).toBe('none');
      await editor.save({ ...values, conferenceChoice: 'none' });
      expect(mocks.createMeeting).not.toHaveBeenCalled();
      await editor.save(values);
      expect(mocks.createMeeting).not.toHaveBeenCalled();
      expect(mocks.updateEvent).toHaveBeenCalledTimes(2);
      expect(mocks.updateEvent.mock.lastCall?.[0].patch).toMatchObject({
        macroCall: true,
        description: values.description,
      });
      expect(mocks.updateEvent.mock.lastCall?.[0].patch).not.toHaveProperty(
        'conference'
      );
    } finally {
      dispose();
    }
  });

  it('asks the server for an untimed call on an all-day event', async () => {
    const [editor, dispose] = createRoot(
      (dispose) =>
        [
          useEventEditor({
            macroCallsEnabled: () =>
              mocks.quickCalls && !mocks.quickCallsLoading,
            event: () => undefined,
            onSaved: vi.fn(),
          }),
          dispose,
        ] as const
    );
    try {
      await editor.save({
        ...values,
        time: {
          kind: 'allDay',
          startDate: '2026-09-22',
          endDate: '2026-09-24',
        },
      });
      expect(mocks.createEvent).toHaveBeenCalledWith(
        expect.objectContaining({
          macroCall: true,
          time: {
            kind: 'allDay',
            startDate: '2026-09-22',
            endDate: '2026-09-24',
          },
        })
      );
      expect(mocks.createMeeting).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });

  it('does not attach a call to an out-of-office entry', async () => {
    const [editor, dispose] = createRoot(
      (dispose) =>
        [
          useEventEditor({
            macroCallsEnabled: () =>
              mocks.quickCalls && !mocks.quickCallsLoading,
            event: () => undefined,
            onSaved: vi.fn(),
          }),
          dispose,
        ] as const
    );
    try {
      await editor.save({
        ...values,
        outOfOffice: { autoDeclineMode: 'decline_none' },
      });
      expect(mocks.createEvent).toHaveBeenCalledOnce();
      expect(mocks.createMeeting).not.toHaveBeenCalled();
      expect(mocks.updateEvent).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });

  it('retains an invited event link without managing another organizer’s call', async () => {
    const event = {
      ...savedEvent,
      // A guest the organizer lets modify the event.
      viewerCan: {
        editDetails: true,
        inviteGuests: true,
        removeGuests: false,
        setGuestPolicy: false,
        rsvp: true,
        organize: false,
      },
      attendees: [
        {
          email: 'host@example.com',
          isOrganizer: true,
          isOptional: false,
          isSelf: false,
          responseStatus: 'accepted' as const,
        },
      ],
    };
    const [editor, dispose] = createRoot(
      (dispose) =>
        [
          useEventEditor({
            macroCallsEnabled: () =>
              mocks.quickCalls && !mocks.quickCallsLoading,
            event: () => event,
            onSaved: vi.fn(),
          }),
          dispose,
        ] as const
    );
    try {
      expect(editor.disabledFields()?.conference).toBe(true);
      await editor.save(values);
      expect(mocks.updateEvent.mock.lastCall?.[0].patch.description).toContain(
        savedEvent.location
      );
      expect(mocks.createMeeting).not.toHaveBeenCalled();
      expect(mocks.updateMeeting).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });

  it('does not create a call when event creation fails', async () => {
    mocks.createEvent.mockRejectedValueOnce(new Error('Calendar unavailable'));
    const [editor, dispose] = createRoot(
      (dispose) =>
        [
          useEventEditor({
            macroCallsEnabled: () =>
              mocks.quickCalls && !mocks.quickCallsLoading,
            event: () => undefined,
            onSaved: vi.fn(),
          }),
          dispose,
        ] as const
    );
    try {
      await editor.save(values);
      expect(mocks.createMeeting).not.toHaveBeenCalled();
      expect(mocks.failure).toHaveBeenCalledWith('Failed to create event', {
        subtext: 'Calendar unavailable',
      });
    } finally {
      dispose();
    }
  });

  it('keeps the requested update intact after a generic provider rejection', async () => {
    mocks.updateEvent.mockRejectedValueOnce(
      new CalendarMutationError(
        'Conference unavailable',
        'provider_rejected',
        false
      )
    );
    let closed = false;
    const setup = createRoot((dispose) => ({
      dispose,
      editor: useEventEditor({
        event: () => ({ ...savedEvent, location: '' }),
        macroCallsEnabled: () => true,
        onSaved: () => {
          closed = true;
        },
      }),
    }));
    try {
      await setup.editor.save({
        ...values,
        title: 'Updated event',
        conferenceChoice: 'google_meet',
        conference: 'google_meet',
      });
      expect(closed).toBe(false);
      expect(mocks.updateEvent).toHaveBeenCalledOnce();
      expect(mocks.updateEvent.mock.lastCall?.[0].patch).toMatchObject({
        title: 'Updated event',
        conference: 'google_meet',
      });
      expect(mocks.failure).toHaveBeenCalledOnce();
    } finally {
      setup.dispose();
    }
  });
  it('reports a fallback failure after a queued create was already accepted', async () => {
    let refuse: ((error: Error) => void) | undefined;
    mocks.queuedIds.add('queued-call-create');
    mocks.createEvent.mockImplementationOnce(
      (request: { onRefused: (error: Error) => void }) => {
        refuse = request.onRefused;
        return Promise.resolve({ id: 'queued-call-create' });
      }
    );
    mocks.createEvent.mockRejectedValueOnce(new Error('Calendar unavailable'));
    const notice = Promise.withResolvers<void>();
    mocks.failure.mockImplementationOnce(() => notice.resolve());
    const setup = createRoot((dispose) => ({
      dispose,
      editor: useEventEditor({
        event: () => undefined,
        macroCallsEnabled: () => true,
        onSaved: () => {},
      }),
    }));
    try {
      await setup.editor.save(values);
      expect(refuse).toBeTypeOf('function');
      refuse?.(
        new CalendarMutationError('Call unavailable', 'macro_call_failed', true)
      );
      await notice.promise;
      expect(mocks.failure).toHaveBeenCalledOnce();
      expect(mocks.createEvent).toHaveBeenCalledTimes(2);
    } finally {
      mocks.queuedIds.delete('queued-call-create');
      setup.dispose();
    }
  });

  it('does not retry an event create without its call after a generic provider rejection', async () => {
    mocks.createEvent.mockRejectedValueOnce(
      new CalendarMutationError(
        'Invalid event details',
        'provider_rejected',
        false
      )
    );
    const saved = vi.fn();
    const setup = createRoot((dispose) => ({
      dispose,
      editor: useEventEditor({
        event: () => undefined,
        macroCallsEnabled: () => true,
        onSaved: saved,
      }),
    }));
    try {
      await setup.editor.save(values);
      expect(mocks.createEvent).toHaveBeenCalledOnce();
      expect(mocks.createEvent.mock.lastCall?.[0].macroCall).toBe(true);
      expect(saved).not.toHaveBeenCalled();
      expect(mocks.failure).toHaveBeenCalledOnce();
    } finally {
      setup.dispose();
    }
  });

  it('saves without a call after a definite call rejection and offers a retry', async () => {
    mocks.createEvent.mockRejectedValueOnce(
      new CalendarMutationError('Call unavailable', 'macro_call_failed', true)
    );
    let closed = false;
    const setup = createRoot((dispose) => ({
      dispose,
      editor: useEventEditor({
        event: () => undefined,
        macroCallsEnabled: () => true,
        onSaved: () => {
          closed = true;
        },
      }),
    }));
    try {
      await setup.editor.save(values);
      expect(closed).toBe(true);
      expect(mocks.createEvent.mock.calls).toHaveLength(2);
      expect(mocks.createEvent.mock.lastCall?.[0]).not.toHaveProperty(
        'macroCall'
      );
      expect(mocks.createEvent.mock.lastCall?.[0]).not.toHaveProperty(
        'conference'
      );
      expect(mocks.createEvent.mock.lastCall?.[0].title).toBe(values.title);
      expect(mocks.failure.mock.lastCall?.[1].actions).toHaveLength(1);
      expect(setup.editor.saveError()).toBeUndefined();
    } finally {
      setup.dispose();
    }
  });
  it('retries a failed create from scratch instead of patching a saved event', async () => {
    mocks.createEvent.mockRejectedValueOnce(
      new Error('the Macro call for the event could not be created')
    );
    const saved = vi.fn();
    const [editor, dispose] = createRoot(
      (dispose) =>
        [
          useEventEditor({
            macroCallsEnabled: () =>
              mocks.quickCalls && !mocks.quickCallsLoading,
            event: () => undefined,
            onSaved: saved,
          }),
          dispose,
        ] as const
    );
    try {
      await editor.save(values);
      expect(mocks.failure).toHaveBeenCalledWith('Failed to create event', {
        subtext: 'the Macro call for the event could not be created',
      });
      expect(editor.saveError()).toBeDefined();
      expect(saved).not.toHaveBeenCalled();
      await editor.save(values);
      expect(mocks.createEvent).toHaveBeenCalledTimes(2);
      expect(mocks.createEvent.mock.lastCall?.[0]).toMatchObject({
        macroCall: true,
      });
      expect(mocks.updateEvent).not.toHaveBeenCalled();
      expect(saved).toHaveBeenCalledOnce();
    } finally {
      dispose();
    }
  });

  it('guards the whole save flow against concurrent submissions', async () => {
    let finish!: (event: { id: string }) => void;
    mocks.createEvent.mockReturnValueOnce(
      new Promise((resolve) => {
        finish = resolve;
      })
    );
    const [editor, dispose] = createRoot(
      (dispose) =>
        [
          useEventEditor({
            macroCallsEnabled: () =>
              mocks.quickCalls && !mocks.quickCallsLoading,
            event: () => undefined,
            onSaved: vi.fn(),
          }),
          dispose,
        ] as const
    );
    try {
      const saving = editor.save(values);
      expect(editor.pending()).toBe(true);
      await editor.save(values);
      expect(mocks.createEvent).toHaveBeenCalledOnce();
      finish({ id: 'event-1' });
      await saving;
      expect(editor.pending()).toBe(false);
      expect(mocks.createEvent).toHaveBeenCalledOnce();
      expect(mocks.createMeeting).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });

  it.each(['all', 'this_event'] as const)(
    'keeps shared meeting metadata within the %s edit scope',
    async (scope) => {
      const setup = createRoot((dispose) => ({
        dispose,
        editor: useEventEditor({
          event: () => ({
            ...savedEvent,
            recurrenceLines: ['RRULE:FREQ=WEEKLY'],
          }),
          macroCallsEnabled: () => true,
          onSaved: vi.fn(),
        }),
      }));
      try {
        await setup.editor.save(
          { ...values, title: 'Updated occurrence' },
          scope
        );
        expect(mocks.updateEvent.mock.lastCall?.[0].scope).toBe(scope);
        expect(mocks.updateMeeting).toHaveBeenCalledTimes(
          scope === 'all' ? 1 : 0
        );
        expect(mocks.fetchMeeting).toHaveBeenCalledTimes(
          scope === 'all' ? 1 : 0
        );
      } finally {
        setup.dispose();
      }
    }
  );

  it('clears the existing meeting schedule when an event becomes all-day', async () => {
    const [editor, dispose] = createRoot(
      (dispose) =>
        [
          useEventEditor({
            event: () => savedEvent,
            onSaved: vi.fn(),
            macroCallsEnabled: () => true,
          }),
          dispose,
        ] as const
    );
    try {
      await editor.save({
        ...values,
        time: {
          kind: 'allDay',
          startDate: '2026-09-22',
          endDate: '2026-09-24',
        },
      });
      expect(mocks.updateMeeting).toHaveBeenCalledWith({
        meetingId: 'meeting-1',
        title: 'Planning',
        scheduledStart: null,
        scheduledEnd: null,
        clearSchedule: true,
      });
    } finally {
      dispose();
    }
  });

  it('updates an existing event before syncing its saved call', async () => {
    const saved = vi.fn();
    const [editor, dispose] = createRoot(
      (dispose) =>
        [
          useEventEditor({
            macroCallsEnabled: () =>
              mocks.quickCalls && !mocks.quickCallsLoading,
            event: () => savedEvent,
            onSaved: saved,
          }),
          dispose,
        ] as const
    );
    try {
      await editor.save({ ...values, title: 'Rescheduled planning' });
      expect(mocks.createMeeting).not.toHaveBeenCalled();
      expect(mocks.updateEvent.mock.invocationCallOrder[0]).toBeLessThan(
        mocks.updateMeeting.mock.invocationCallOrder[0]
      );
      expect(mocks.updateMeeting).toHaveBeenCalledWith({
        meetingId: 'meeting-1',
        title: 'Rescheduled planning',
        scheduledStart: '2026-09-22T14:00:00Z',
        scheduledEnd: '2026-09-22T15:00:00Z',
      });
      expect(saved).toHaveBeenCalledOnce();
    } finally {
      dispose();
    }
  });
});

describe('closing once a save is queued', () => {
  /** A next call that saves locally at once and answers when told to. */
  function queuedMutation(mock: typeof mocks.createEvent, local?: unknown) {
    let answer: (value: unknown) => void = () => {};
    let refuse: (error: Error) => void = () => {};
    let signalStarted = () => {};
    const started = new Promise<void>((resolve) => {
      signalStarted = resolve;
    });
    mock.mockImplementationOnce(
      (args: { onAccepted?: (event: unknown) => void }) =>
        new Promise((resolve, reject) => {
          signalStarted();
          args.onAccepted?.(local);
          answer = resolve;
          refuse = reject;
        })
    );
    return {
      started,
      answer: (value: unknown) => answer(value),
      refuse: (error: Error) => refuse(error),
    };
  }

  function editor(
    event?: CalendarEvent,
    macroCalls = false,
    onCreateFailed?: (error: string) => void
  ) {
    const saved = vi.fn();
    const created = vi.fn();
    const [hook, dispose] = createRoot(
      (dispose) =>
        [
          useEventEditor({
            macroCallsEnabled: () => macroCalls,
            event: () => event,
            onCreated: created,
            onSaved: saved,
            onCreateFailed,
          }),
          dispose,
        ] as const
    );
    return { hook, dispose, saved, created };
  }

  it('requests draft recovery when an optimistic create is refused after closing', async () => {
    const server = queuedMutation(mocks.createEvent, { id: 'local-recovery' });
    const recover = vi.fn();
    const setup = editor(undefined, false, recover);
    try {
      const saving = setup.hook.save(values);
      await server.started;
      expect(setup.saved).toHaveBeenCalledOnce();
      server.refuse(new Error('Calendar write refused'));
      await saving;
      expect(recover).toHaveBeenCalledExactlyOnceWith('Calendar write refused');
      expect(mocks.failure).not.toHaveBeenCalled();
    } finally {
      setup.dispose();
    }
  });
  it('closes a new event before the server answers, and reports it under the server’s id', async () => {
    const server = queuedMutation(mocks.createEvent, { id: 'local-1' });
    const { hook, dispose, saved, created } = editor();
    try {
      const saving = hook.save(values);
      await vi.waitFor(() => expect(saved).toHaveBeenCalledOnce());

      expect(hook.pending()).toBe(false);
      expect(created).not.toHaveBeenCalled();

      server.answer({ id: 'server-1' });
      await saving;
      expect(created).toHaveBeenCalledExactlyOnceWith({
        eventId: 'server-1',
        time: values.time,
      });
      expect(saved).toHaveBeenCalledOnce();
      expect(mocks.failure).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });

  it('hands the create the calendar the dialog shows, so it queues without reading the calendar list', async () => {
    const work = {
      id: 'calendar-2',
      emailLinkId: 'link-2',
      emailAddress: 'work@example.com',
      isWritable: true,
      isPrimary: true,
      name: 'Work',
      provider: 'google',
      defaultReminders: [],
      capabilities: { guestPolicy: true },
    };
    mocks.calendars = [work];
    const { hook, dispose } = editor();
    try {
      await hook.save({ ...values, calendarId: 'calendar-2' });
      await hook.save({ ...values, calendarId: 'calendar-3' });

      expect(mocks.createEvent).toHaveBeenNthCalledWith(
        1,
        expect.objectContaining({ calendarId: 'calendar-2', calendar: work })
      );
      expect(mocks.createEvent.mock.calls[1]?.[0]).not.toHaveProperty(
        'calendar'
      );
    } finally {
      dispose();
    }
  });

  it('closes a create still queued behind older writes without reporting its local id', async () => {
    mocks.queuedIds.add('local-2');
    mocks.createEvent.mockImplementationOnce(
      async (args: { onAccepted?: () => void }) => {
        args.onAccepted?.();
        return { id: 'local-2' };
      }
    );
    const { hook, dispose, saved, created } = editor();
    try {
      await hook.save(values);
      expect(saved).toHaveBeenCalledOnce();
      expect(created).not.toHaveBeenCalled();
    } finally {
      mocks.queuedIds.delete('local-2');
      dispose();
    }
  });

  it('reports a create the server refuses after the editor closed', async () => {
    const server = queuedMutation(mocks.createEvent, { id: 'local-1' });
    const { hook, dispose, saved, created } = editor();
    try {
      const saving = hook.save(values);
      await vi.waitFor(() => expect(saved).toHaveBeenCalledOnce());

      server.refuse(new Error('This calendar is read-only.'));
      await saving;
      expect(mocks.failure).toHaveBeenCalledExactlyOnceWith(
        'Failed to create event',
        { subtext: 'This calendar is read-only.' }
      );
      expect(saved).toHaveBeenCalledOnce();
      expect(created).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });

  it('keeps an edit and its error available when the server refuses it', async () => {
    const server = queuedMutation(mocks.updateEvent);
    const { hook, dispose, saved } = editor({ ...savedEvent, location: '' });
    try {
      const saving = hook.save({
        ...values,
        title: 'Planning review',
        location: '',
        description: '',
        conferenceChoice: 'none',
        guestEmails: [],
      });
      await server.started;
      expect(saved).not.toHaveBeenCalled();
      expect(hook.pending()).toBe(true);
      expect(mocks.updateEvent).toHaveBeenCalledWith(
        expect.objectContaining({
          patch: expect.objectContaining({ title: 'Planning review' }),
        })
      );

      server.refuse(new Error('Event not found'));
      await saving;
      expect(mocks.failure).toHaveBeenCalledExactlyOnceWith(
        'Failed to update event',
        { subtext: 'Event not found' }
      );
      expect(saved).not.toHaveBeenCalled();
      expect(hook.saveError()).toBeDefined();
      expect(hook.pending()).toBe(false);
    } finally {
      dispose();
    }
  });

  it('says plainly that an edited event is gone when it was removed elsewhere', async () => {
    const server = queuedMutation(mocks.updateEvent);
    const { hook, dispose, saved } = editor({ ...savedEvent, location: '' });
    try {
      const saving = hook.save({
        ...values,
        title: 'Planning review',
        location: '',
        description: '',
        conferenceChoice: 'none',
        guestEmails: [],
      });
      await server.started;

      server.refuse(
        Object.assign(
          new Error(
            'the targeted occurrence was not found on the recurring event; the calendar was out of date and has been refreshed'
          ),
          { code: 'occurrence_not_found' }
        )
      );
      await saving;
      expect(mocks.failure).toHaveBeenCalledExactlyOnceWith(
        'This event was deleted or cancelled.'
      );
      expect(hook.saveError()).toBe('This event was deleted or cancelled.');
      expect(saved).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });

  it('keeps an edit that adds a Macro call open until the call is linked', async () => {
    const server = queuedMutation(mocks.updateEvent);
    const { hook, dispose, saved } = editor(
      { ...savedEvent, location: '', description: '' },
      true
    );
    try {
      const saving = hook.save({
        ...values,
        title: 'Planning review',
        location: '',
        description: '',
        guestEmails: [],
      });
      await vi.waitFor(() => expect(mocks.updateEvent).toHaveBeenCalled());
      expect(saved).not.toHaveBeenCalled();
      server.answer({ id: 'event-1' });
      await saving;
      expect(saved).toHaveBeenCalledOnce();
    } finally {
      dispose();
    }
  });
});

describe('guests of an event the viewer was invited to', () => {
  const invitedEvent = (
    viewerCan: CalendarEvent['viewerCan'],
    overrides: Partial<CalendarEvent> = {}
  ): CalendarEvent => ({
    ...savedEvent,
    location: '',
    description: '',
    viewerCan,
    attendees: [
      {
        email: 'host@example.com',
        isOrganizer: true,
        isOptional: false,
        isSelf: false,
        responseStatus: 'accepted',
      },
      {
        email: 'me@example.com',
        isOrganizer: false,
        isOptional: false,
        isSelf: true,
        responseStatus: 'accepted',
      },
    ],
    ...overrides,
  });
  const mayInvite = {
    editDetails: false,
    inviteGuests: true,
    removeGuests: false,
    setGuestPolicy: false,
    rsvp: true,
    organize: false,
  };
  const mayNotInvite = { ...mayInvite, inviteGuests: false };
  const mayModify = { ...mayInvite, editDetails: true, removeGuests: true };
  const thirtyMinutes = {
    useDefault: false,
    overrides: [{ method: 'popup', minutes: 30 }],
  };
  const unchanged: EventEditorSubmitValues = {
    ...values,
    location: '',
    description: '',
    conferenceChoice: 'none',
    guestEmails: ['host@example.com'],
  };

  function editorFor(
    event: CalendarEvent,
    invitesEnabled: boolean,
    onDetailsLocked?: () => void,
    syncedEvent?: () => CalendarEvent | undefined,
    forwardEnabled = invitesEnabled
  ) {
    return createRoot((dispose) => ({
      editor: useEventEditor({
        event: () => event,
        syncedEvent,
        onSaved: vi.fn(),
        macroCallsEnabled: () => false,
        guestInvitesEnabled: () => invitesEnabled,
        invitationForwardEnabled: () => forwardEnabled,
        onDetailsLocked,
      }),
      dispose,
    }));
  }

  it('invites only the added guests instead of replacing the guest list', async () => {
    const { editor, dispose } = editorFor(invitedEvent(mayInvite), true);
    try {
      expect(editor.addOnlyGuests()).toBe(true);
      expect(editor.disabledFields()?.guests).toBe(false);
      expect(editor.disabledFields()?.conference).toBe(true);

      await editor.save({
        ...unchanged,
        reminders: thirtyMinutes,
        guestEmails: ['host@example.com', 'dana@example.com'],
      });

      expect(mocks.updateEvent).toHaveBeenCalledOnce();
      expect(mocks.updateEvent.mock.lastCall?.[0].patch).toEqual({
        reminders: thirtyMinutes,
      });
      expect(mocks.inviteGuests).toHaveBeenCalledWith({
        eventId: 'event-1',
        calendarId: 'calendar-1',
        guests: [{ email: 'dana@example.com' }],
        scope: 'all',
        recurrenceId: undefined,
        occurrenceKey: undefined,
      });
      expect(mocks.updateEvent.mock.invocationCallOrder[0]).toBeLessThan(
        mocks.inviteGuests.mock.invocationCallOrder[0]
      );
    } finally {
      dispose();
    }
  });

  it('sends no request when the guest added nobody', async () => {
    const { editor, dispose } = editorFor(invitedEvent(mayInvite), true);
    try {
      await editor.save(unchanged);
      expect(mocks.updateEvent).not.toHaveBeenCalled();
      expect(mocks.inviteGuests).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });

  it('invites to the one occurrence an edit is scoped to', async () => {
    const { editor, dispose } = editorFor(
      invitedEvent(mayInvite, {
        recurrenceLines: ['RRULE:FREQ=WEEKLY'],
        recurrenceId: '2026-09-22T14:00:00Z',
      }),
      true
    );
    try {
      await editor.save(
        {
          ...unchanged,
          recurrenceLines: ['RRULE:FREQ=WEEKLY'],
          guestEmails: ['host@example.com', 'dana@example.com'],
        },
        'this_event'
      );
      expect(mocks.inviteGuests).toHaveBeenCalledWith(
        expect.objectContaining({
          scope: 'this_event',
          recurrenceId: '2026-09-22T14:00:00Z',
          occurrenceKey: '2026-09-22T14:00:00Z',
        })
      );
    } finally {
      dispose();
    }
  });

  it('reports a refused invitation as a failed save', async () => {
    mocks.inviteGuests.mockRejectedValueOnce(
      new Error('Only the organizer can invite guests.')
    );
    const { editor, dispose } = editorFor(invitedEvent(mayInvite), true);
    try {
      await editor.save({
        ...unchanged,
        guestEmails: ['host@example.com', 'dana@example.com'],
      });
      expect(mocks.failure).toHaveBeenCalledWith('Failed to update event', {
        subtext: 'Only the organizer can invite guests.',
      });
    } finally {
      dispose();
    }
  });

  it('keeps the guest list read-only while guest invites are off', () => {
    const { editor, dispose } = editorFor(invitedEvent(mayInvite), false);
    try {
      expect(editor.addOnlyGuests()).toBe(false);
      expect(editor.disabledFields()?.guests).toBe(true);
      expect(editor.guestsReadOnlyReason()).toBeUndefined();
    } finally {
      dispose();
    }
  });

  it('explains why a guest the organizer does not let invite cannot add guests, and offers the forward', () => {
    const { editor, dispose } = editorFor(invitedEvent(mayNotInvite), true);
    try {
      expect(editor.disabledFields()?.guests).toBe(true);
      expect(editor.guestsReadOnlyReason()).toBe(
        "Only the organizer can invite guests. You can forward the invitation instead. The people you send it to get the event by email but won't be on the guest list."
      );
    } finally {
      dispose();
    }
  });

  it('explains without offering the forward while forwarding is off', () => {
    const { editor, dispose } = editorFor(invitedEvent(mayNotInvite), false);
    try {
      expect(editor.guestsReadOnlyReason()).toBe(
        'Only the organizer can invite guests.'
      );
    } finally {
      dispose();
    }
  });

  it('locks the details of a guest the organizer does not let modify, but not their reminders', () => {
    const { editor, dispose } = editorFor(invitedEvent(mayInvite), true);
    try {
      expect(editor.disabledFields()).toMatchObject({
        title: true,
        allDay: true,
        start: true,
        end: true,
        recurrence: true,
        location: true,
        description: true,
        conference: true,
        reminders: false,
      });
      expect(editor.detailsReadOnlyReason()).toBe(
        'Only the organizer can change this event.'
      );
    } finally {
      dispose();
    }
  });

  it('saves only the reminders of a guest the organizer does not let modify', async () => {
    const { editor, dispose } = editorFor(invitedEvent(mayInvite), true);
    try {
      await editor.save({
        ...unchanged,
        title: 'Planning review',
        location: 'Room 4',
        time: {
          kind: 'timed',
          startsAt: '2026-09-22T16:00:00Z',
          endsAt: '2026-09-22T17:00:00Z',
          timeZone: 'America/New_York',
        },
        reminders: thirtyMinutes,
      });
      expect(mocks.updateEvent).toHaveBeenCalledOnce();
      expect(mocks.updateEvent.mock.lastCall?.[0].patch).toEqual({
        reminders: thirtyMinutes,
      });
    } finally {
      dispose();
    }
  });

  it('saves only the reminders of a snapshot of a shared meeting', async () => {
    const snapshot = invitedEvent(
      { ...mayInvite, inviteGuests: false, rsvp: false },
      { isSnapshot: true }
    );
    const { editor, dispose } = editorFor(snapshot, true);
    try {
      expect(editor.disabledFields()).toMatchObject({
        title: true,
        start: true,
        description: true,
        location: true,
        guests: true,
        conference: true,
        reminders: false,
      });
      await editor.save({
        ...unchanged,
        title: 'Planning review',
        description: '<p>My notes</p>',
        reminders: thirtyMinutes,
      });
      expect(mocks.updateEvent).toHaveBeenCalledOnce();
      expect(mocks.updateEvent.mock.lastCall?.[0].patch).toEqual({
        reminders: thirtyMinutes,
      });
      expect(mocks.inviteGuests).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });

  it('leaves the details editable for a guest the organizer lets modify', async () => {
    const { editor, dispose } = editorFor(invitedEvent(mayModify), true);
    try {
      expect(editor.disabledFields()?.title).toBeUndefined();
      expect(editor.detailsReadOnlyReason()).toBeUndefined();
      await editor.save({ ...unchanged, title: 'Planning review' });
      expect(mocks.updateEvent.mock.lastCall?.[0].patch).toEqual({
        title: 'Planning review',
      });
    } finally {
      dispose();
    }
  });

  it('locks the details when the server refuses a guest’s change', async () => {
    mocks.updateEvent.mockRejectedValueOnce({ code: 'guests_cannot_modify' });
    const detailsLocked = vi.fn();
    const { editor, dispose } = editorFor(
      invitedEvent(mayModify),
      true,
      detailsLocked
    );
    try {
      await editor.save({ ...unchanged, title: 'Planning review' });
      expect(mocks.failure).toHaveBeenCalledWith(
        'Only the organizer can change this event.'
      );
      expect(mocks.alert).not.toHaveBeenCalled();
      expect(detailsLocked).toHaveBeenCalledOnce();
      expect(editor.disabledFields()?.title).toBe(true);
      expect(editor.detailsReadOnlyReason()).toBe(
        'Only the organizer can change this event.'
      );

      await editor.save({
        ...unchanged,
        title: 'Planning review',
        reminders: thirtyMinutes,
      });
      expect(mocks.updateEvent.mock.lastCall?.[0].patch).toEqual({
        reminders: thirtyMinutes,
      });
    } finally {
      dispose();
    }
  });

  it('locks the open editor once the synced event stops letting the guest modify it', async () => {
    const opened = invitedEvent(mayModify);
    const [synced, setSynced] = createSignal<CalendarEvent | undefined>();
    const detailsLocked = vi.fn();
    const { editor, dispose } = editorFor(opened, true, detailsLocked, synced);
    try {
      // The day loads with the copy the editor opened with.
      setSynced(opened);
      expect(editor.disabledFields()?.title).toBeUndefined();
      expect(detailsLocked).not.toHaveBeenCalled();

      // The organizer turns Modify event off and the guest's copy syncs.
      setSynced(invitedEvent(mayInvite));
      expect(editor.disabledFields()?.title).toBe(true);
      expect(editor.detailsReadOnlyReason()).toBe(
        'Only the organizer can change this event.'
      );
      expect(detailsLocked).toHaveBeenCalledOnce();
      expect(mocks.alert).toHaveBeenCalledWith(
        'Only the organizer can change this event.'
      );

      await editor.save({
        ...unchanged,
        title: 'Planning review',
        reminders: thirtyMinutes,
      });
      expect(mocks.updateEvent).toHaveBeenCalledOnce();
      expect(mocks.updateEvent.mock.lastCall?.[0].patch).toEqual({
        reminders: thirtyMinutes,
      });
    } finally {
      dispose();
    }
  });

  it('keeps the viewer on a meeting their secondary calendar organizes', async () => {
    // Google names the secondary calendar as the organizer and lists the
    // viewer's own address as a plain guest.
    const organized = invitedEvent(
      { ...mayModify, setGuestPolicy: true, organize: true },
      {
        organizerEmail: 'c_0123abcd@group.calendar.google.com',
        attendees: [
          {
            email: 'me@example.com',
            isOrganizer: false,
            isOptional: false,
            isSelf: true,
            responseStatus: 'accepted',
          },
        ],
      }
    );
    const { editor, dispose } = editorFor(organized, true);
    try {
      expect(editor.initialValues()?.guests).toBe('me@example.com');

      await editor.save({
        ...unchanged,
        guestEmails: ['me@example.com', 'dana@example.com'],
      });

      expect(mocks.updateEvent.mock.lastCall?.[0].patch.attendees).toEqual([
        { email: 'me@example.com' },
        { email: 'dana@example.com' },
      ]);
    } finally {
      dispose();
    }
  });
});

describe('guest permissions', () => {
  const noInvites = {
    canModify: false,
    canInviteOthers: false,
    canSeeOtherGuests: true,
  };

  function editorFor(event: CalendarEvent | undefined, invitesEnabled = true) {
    return createRoot((dispose) => ({
      editor: useEventEditor({
        event: () => event,
        onSaved: vi.fn(),
        macroCallsEnabled: () => false,
        guestInvitesEnabled: () => invitesEnabled,
      }),
      dispose,
    }));
  }

  it('offers guest permissions only with the guest-invites rollout', () => {
    const { editor, dispose } = editorFor(undefined, false);
    try {
      expect(editor.guestPolicyEditable()).toBe(false);
    } finally {
      dispose();
    }
  });

  it('creates an event with the guest permissions the organizer chose', async () => {
    const { editor, dispose } = editorFor(undefined);
    try {
      expect(editor.guestPolicyEditable()).toBe(true);
      await editor.save({
        ...values,
        conferenceChoice: 'none',
        guestPolicy: noInvites,
      });
      expect(mocks.createEvent.mock.lastCall?.[0].guestPolicy).toEqual(
        noInvites
      );
    } finally {
      dispose();
    }
  });

  it('sends the organizer’s changed guest permissions with the update', async () => {
    const { editor, dispose } = editorFor({
      ...savedEvent,
      location: '',
      description: '',
    });
    try {
      expect(editor.guestPolicyEditable()).toBe(true);
      await editor.save({
        ...values,
        location: '',
        description: '',
        conferenceChoice: 'none',
        guestEmails: [],
        guestPolicy: noInvites,
      });
      expect(mocks.updateEvent.mock.lastCall?.[0].patch).toEqual({
        guestPolicy: noInvites,
      });
    } finally {
      dispose();
    }
  });

  it('keeps guest permissions out of a change to one occurrence', async () => {
    const { editor, dispose } = editorFor({
      ...savedEvent,
      location: '',
      description: '',
      recurrenceLines: ['RRULE:FREQ=WEEKLY'],
      recurrenceId: '2026-09-22T14:00:00Z',
    });
    try {
      await editor.save(
        {
          ...values,
          location: '',
          description: '',
          conferenceChoice: 'none',
          guestEmails: [],
          recurrenceLines: ['RRULE:FREQ=WEEKLY'],
          guestPolicy: noInvites,
        },
        'this_event'
      );
      expect(mocks.updateEvent).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });

  it('leaves guest permissions to the organizer', () => {
    const { editor, dispose } = editorFor({
      ...savedEvent,
      viewerCan: {
        editDetails: true,
        inviteGuests: true,
        removeGuests: true,
        setGuestPolicy: false,
        rsvp: true,
        organize: false,
      },
    });
    try {
      expect(editor.guestPolicyEditable()).toBe(false);
    } finally {
      dispose();
    }
  });
});

describe('replacing an Outlook event without Teams', () => {
  it('carries the unsaved edits without the conference', () => {
    createRoot((dispose) => {
      const event: CalendarEvent = {
        ...savedEvent,
        location: 'Room 1',
        description: '<p>Agenda</p>',
        conferenceUrl: 'https://teams.microsoft.com/l/meetup-join/abc',
        conferenceProvider: 'microsoft_teams',
        calendar: { ...savedEvent.calendar, provider: 'outlook' },
        attendees: [
          {
            email: 'guest@example.com',
            responseStatus: 'accepted',
            isOrganizer: false,
            isSelf: false,
            isOptional: false,
          },
        ],
      };
      const editor = useEventEditor({
        event: () => event,
        onSaved: vi.fn(),
        macroCallsEnabled: () => false,
      });
      const form = createCalendarEventFormController({
        initialValue: calendarEventToEditorInitialValues(event),
        isEdit: true,
        calendarOptions: editor.calendarOptions,
        guestOptions: () => [],
      });
      form.setField('title', 'Planning, moved');
      form.setField('location', 'Room 2');
      form.setField('conference', 'none');
      form.setSelectedGuests([]);

      const request = editor.replacementRequest(form.submitValues()!, 'all');

      expect(request).toEqual({
        target: {
          eventId: 'event-1',
          calendarId: 'calendar-1',
          recurrenceId: undefined,
        },
        changes: {
          title: 'Planning, moved',
          location: 'Room 2',
          attendees: [],
        },
      });
      expect(JSON.stringify(request?.changes)).not.toContain('conference');
      dispose();
    });
  });

  it('replaces one occurrence when the edit is scoped to it', () => {
    createRoot((dispose) => {
      const event: CalendarEvent = {
        ...savedEvent,
        location: '',
        recurrenceId: '2026-09-22T14:00:00Z',
        recurrenceLines: [],
      };
      const editor = useEventEditor({
        event: () => event,
        onSaved: vi.fn(),
        macroCallsEnabled: () => false,
      });

      const request = editor.replacementRequest(
        {
          ...values,
          title: 'Planning',
          location: '',
          conferenceChoice: 'none',
        },
        'this_event'
      );

      expect(request?.target.recurrenceId).toBe('2026-09-22T14:00:00Z');
      expect(request?.changes.recurrenceLines).toBeUndefined();
      dispose();
    });
  });
});
