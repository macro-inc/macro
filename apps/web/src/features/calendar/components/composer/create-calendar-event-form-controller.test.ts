import { TZDateMini } from '@date-fns/tz';
import { format } from 'date-fns';
import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, onTestFinished } from 'vitest';
import {
  organizerKeptGuests,
  shownComposerGuests,
} from '../../core/composer-guests';
import { createComposerOptionalFields } from '../../primitives/create-composer-optional-fields';
import {
  eventRecurrenceZone,
  recurrenceZoneName,
} from '../../utils/recurrence';
import {
  type CreateCalendarEventFormControllerOptions,
  createCalendarEventFormController,
} from './create-calendar-event-form-controller';
import {
  defaultEditorInitialValues,
  type EventEditorInitialValues,
  pastEventGuestsWarning,
  type SelectedEventEditorGuest,
} from './event-form-model';

const DATETIME_VALUE = "yyyy-MM-dd'T'HH:mm";
const HOUR_MS = 60 * 60 * 1000;

/** A timed range offset from now, in hours, running for one hour. */
function timedRange(startHoursFromNow: number) {
  const start = new Date(Date.now() + startHoursFromNow * HOUR_MS);
  return {
    start: format(start, DATETIME_VALUE),
    end: format(new Date(start.getTime() + HOUR_MS), DATETIME_VALUE),
  };
}

function guest(email: string): SelectedEventEditorGuest {
  return {
    kind: 'custom',
    id: `macro|${email}`,
    data: { id: `macro|${email}`, email, invalid: false },
  };
}

const disposers: (() => void)[] = [];

afterEach(() => {
  for (const dispose of disposers.splice(0)) dispose();
});

/**
 * Builds a controller outside any batch, so later edits reach its memos the way
 * a user's edits do.
 */
function controllerFor(
  initialValue: Partial<EventEditorInitialValues>,
  options?: Partial<
    Pick<
      CreateCalendarEventFormControllerOptions,
      | 'isEdit'
      | 'calendarOptions'
      | 'defaultCalendarId'
      | 'recurrenceTimeZone'
      | 'clockInRecurrenceTimeZone'
      | 'clockTimeZone'
      | 'recurrenceZone'
      | 'conferenceIsDefault'
      | 'conferencePreference'
    >
  >
) {
  return createRoot((dispose) => {
    disposers.push(dispose);
    return createCalendarEventFormController({
      initialValue: {
        ...defaultEditorInitialValues(new Date(), true),
        ...initialValue,
      },
      calendarOptions: () => [
        { id: 'calendar-1', label: 'Calendar', color: '#000000' },
      ],
      guestOptions: () => [],
      ...options,
    });
  });
}

it('replaces and removes a saved provider call only in the submitted draft', () => {
  const controller = controllerFor(
    { title: 'Saved event', conference: 'google_meet' },
    { isEdit: true }
  );
  expect(controller.submitValues()?.conference).toBeUndefined();
  controller.setField('conference', 'macro');
  expect(controller.initialConferenceChoice()).toBe('google_meet');
  expect(controller.submitValues()?.conference).toBe('none');
  expect(controller.submitValues()?.conferenceChoice).toBe('macro');
  controller.setField('conference', 'none');
  expect(controller.submitValues()?.conference).toBe('none');
  controller.setField('conference', 'google_meet');
  expect(controller.submitValues()?.conference).toBeUndefined();
});
it('never uses an imported point baseline to create a new zero-duration event', () => {
  const controller = controllerFor({
    title: 'New point',
    allDay: false,
    start: '2026-10-10T12:00',
    end: '2026-10-10T12:00',
    importedPointTime: {
      kind: 'timed',
      startsAt: '2026-10-10T12:00:00Z',
      endsAt: '2026-10-10T12:00:00Z',
      timeZone: 'UTC',
    },
  });
  expect(controller.canSave()).toBe(false);
  expect(controller.submitValues()).toBeUndefined();
});

describe('calendar account selection', () => {
  it('waits for the primary account instead of silently using another inbox', () => {
    const [primary, setPrimary] = createSignal<string>();
    const controller = controllerFor(
      { title: 'Customer demo', ...timedRange(24) },
      { defaultCalendarId: primary }
    );
    expect(controller.effectiveCalendarId()).toBeUndefined();
    expect(controller.selectedCalendarOption()).toBeUndefined();
    expect(controller.canSave()).toBe(false);
    expect(controller.submitValues()).toBeUndefined();
    setPrimary('calendar-1');
    expect(controller.canSave()).toBe(true);
    expect(controller.submitValues()?.calendarId).toBe('calendar-1');
  });

  it('allows an explicitly selected alternate calendar while primary is unavailable', () => {
    const controller = controllerFor(
      { title: 'Customer demo', ...timedRange(24) },
      { defaultCalendarId: () => undefined }
    );
    controller.setField('calendarId', 'calendar-1');
    expect(controller.canSave()).toBe(true);
    expect(controller.submitValues()?.calendarId).toBe('calendar-1');
  });

  it('does not switch to another account when the proposed calendar disappears', () => {
    const controller = controllerFor(
      {
        title: 'Customer demo',
        ...timedRange(24),
        calendarId: 'missing-work-calendar',
      },
      { defaultCalendarId: () => 'calendar-1' }
    );
    expect(controller.effectiveCalendarId()).toBe('missing-work-calendar');
    expect(controller.selectedCalendarOption()).toBeUndefined();
    expect(controller.canSave()).toBe(false);
    expect(controller.submitValues()).toBeUndefined();
  });
});

describe('title submission', () => {
  it('saves a typed title on one line', () => {
    const controller = controllerFor({
      ...timedRange(24),
      calendarId: 'calendar-1',
    });
    controller.setField('title', 'Lunch \n\n with Sam\r\nand Ana\u2028today');
    expect(controller.submitValues()?.title).toBe(
      'Lunch with Sam and Ana today'
    );
  });

  it('saves the title a new event was given on one line', () => {
    const controller = controllerFor({
      title: '\nPlan the launch \n',
      ...timedRange(24),
      calendarId: 'calendar-1',
    });
    expect(controller.submitValues()?.title).toBe('Plan the launch');
  });

  it("keeps an edited event's untouched title as its calendar has it", () => {
    const controller = controllerFor(
      { title: 'Board\nmeeting', ...timedRange(24), calendarId: 'calendar-1' },
      { isEdit: true }
    );
    controller.setField('location', 'Room 4');
    expect(controller.submitValues()?.title).toBe('Board\nmeeting');
    controller.setField('title', 'Board\nmeeting moved');
    expect(controller.submitValues()?.title).toBe('Board meeting moved');
  });
});

describe('recurrence submission', () => {
  const originalRule =
    'RRULE:FREQ=WEEKLY;WKST=SU;INTERVAL=1;BYDAY=MO,TU,WE,TH,FR';
  const recurringValue = {
    title: 'Prod Deploy',
    start: '2026-10-01T18:00',
    end: '2026-10-01T18:30',
    recurrenceLines: [originalRule],
  };

  it('preserves the original rule when a recurrence edit is reverted', () => {
    const controller = controllerFor(recurringValue, { isEdit: true });
    controller.changeRecurrenceChoice('daily');
    expect(controller.submitValues()?.recurrenceLines).toEqual([
      'RRULE:FREQ=DAILY',
    ]);
    controller.changeRecurrenceChoice('weekdays');
    expect(controller.submitValues()?.recurrenceLines).toEqual([originalRule]);
  });

  // An agent's Tokyo series, shown on Tokyo's clock on a Los Angeles device.
  it('keeps an edited rule’s end date in its zone when the clock is already there', () => {
    const device = process.env.TZ;
    process.env.TZ = 'America/Los_Angeles';
    onTestFinished(() => {
      if (device === undefined) delete process.env.TZ;
      else process.env.TZ = device;
    });
    const controller = controllerFor(
      {
        title: 'Standup',
        start: '2030-03-04T10:00',
        end: '2030-03-04T10:30',
        recurrenceLines: ['RRULE:FREQ=WEEKLY;BYDAY=MO;UNTIL=20300310T145959Z'],
      },
      { recurrenceTimeZone: 'Asia/Tokyo', clockInRecurrenceTimeZone: true }
    );
    expect(controller.recurrenceChoice()).toBe('custom');
    controller.setCustomConfig((config) => ({ ...config, interval: 2 }));
    expect(controller.submitValues()?.recurrenceLines).toEqual([
      'RRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=MO;UNTIL=20300310T145959Z',
    ]);
  });

  it('still submits recurrence removal', () => {
    const controller = controllerFor(recurringValue, { isEdit: true });
    controller.changeRecurrenceChoice('none');
    expect(controller.submitValues()?.recurrenceLines).toEqual([]);
  });

  it('still submits custom recurrence edits', () => {
    const controller = controllerFor(recurringValue, { isEdit: true });
    controller.changeRecurrenceChoice('custom');
    controller.setCustomConfig((config) => ({ ...config, interval: 2 }));
    expect(controller.submitValues()?.recurrenceLines).toEqual([
      'RRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,TU,WE,TH,FR',
    ]);
  });

  it('updates a date-dependent preset when the start day changes', () => {
    const controller = controllerFor(
      { ...recurringValue, recurrenceLines: ['RRULE:FREQ=WEEKLY;BYDAY=TH'] },
      { isEdit: true }
    );
    controller.setStart('2026-10-02T18:00');
    controller.setField('end', '2026-10-02T18:30');
    expect(controller.submitValues()?.recurrenceLines).toEqual([
      'RRULE:FREQ=WEEKLY;BYDAY=FR',
    ]);
  });

  // October 1, 2026 is a Thursday.
  it('reads a weekly rule without weekdays as the weekly preset and keeps its text', () => {
    const controller = controllerFor(
      { ...recurringValue, recurrenceLines: ['RRULE:FREQ=WEEKLY'] },
      { isEdit: true }
    );
    expect(controller.recurrenceChoice()).toBe('weekly');
    expect(controller.submitValues()?.recurrenceLines).toEqual([
      'RRULE:FREQ=WEEKLY',
    ]);

    // The rule follows the start, as the preset does.
    controller.setStart('2026-10-02T18:00');
    controller.setField('end', '2026-10-02T18:30');
    expect(controller.submitValues()?.recurrenceLines).toEqual([
      'RRULE:FREQ=WEEKLY',
    ]);
  });

  it('opens a weekly rule with an end but no weekdays on the start’s weekday', () => {
    const controller = controllerFor(
      { ...recurringValue, recurrenceLines: ['RRULE:FREQ=WEEKLY;COUNT=3'] },
      { isEdit: true }
    );
    expect(controller.recurrenceChoice()).toBe('custom');
    expect(controller.customConfig().byDay).toEqual(['TH']);
    expect(controller.submitValues()?.recurrenceLines).toEqual([
      'RRULE:FREQ=WEEKLY;COUNT=3',
    ]);

    // Moved to Friday, the series keeps the Thursday the editor shows.
    controller.setStart('2026-10-02T18:00');
    controller.setField('end', '2026-10-02T18:30');
    expect(controller.submitValues()?.recurrenceLines).toEqual([
      'RRULE:FREQ=WEEKLY;BYDAY=TH;COUNT=3',
    ]);
  });

  it('converts UNTIL when changing a timed event to all-day', () => {
    const controller = controllerFor(
      {
        ...recurringValue,
        recurrenceLines: ['RRULE:FREQ=DAILY;UNTIL=20261231T180000Z'],
      },
      { isEdit: true }
    );
    controller.setAllDay(true);
    expect(controller.submitValues()?.recurrenceLines).toEqual([
      'RRULE:FREQ=DAILY;UNTIL=20261231',
    ]);
  });

  it('uses the new original rule after replacing external values', () => {
    const controller = controllerFor(recurringValue, { isEdit: true });
    controller.changeRecurrenceChoice('daily');
    const nextRule = 'RRULE:INTERVAL=1;FREQ=DAILY;UNTIL=20261231T180000Z';
    controller.replaceFromExternal({
      ...controller.state(),
      recurrenceLines: [nextRule],
    });
    expect(controller.submitValues()?.recurrenceLines).toEqual([nextRule]);
  });
});

/** Runs the rest of the test on a device in `timeZone`. */
function onDeviceIn(timeZone: string) {
  const device = process.env.TZ;
  process.env.TZ = timeZone;
  onTestFinished(() => {
    if (device === undefined) delete process.env.TZ;
    else process.env.TZ = device;
  });
}

// Class web-cal-form-device-zone: when this fails, the event form reads the
// times of an event in another zone on the device's clock, refusing a valid
// time or saving another moment than the one shown.
describe('a form whose clock is in another zone than the device’s', () => {
  const inNewYork = { clockTimeZone: () => 'America/New_York' };

  it('saves a time the device skips but the event’s zone keeps', () => {
    // London skips 01:00–02:00 on March 31, 2030; New York does not.
    onDeviceIn('Europe/London');
    const controller = controllerFor(
      {
        title: 'Standup',
        start: '2030-03-31T01:30',
        end: '2030-03-31T02:00',
      },
      inNewYork
    );
    expect(controller.dateRangeError()).toBeUndefined();
    expect(controller.canSave()).toBe(true);
    expect(controller.submitValues()?.time).toEqual({
      kind: 'timed',
      startsAt: '2030-03-31T05:30:00.000Z',
      endsAt: '2030-03-31T06:00:00.000Z',
      timeZone: 'America/New_York',
    });
  });

  it('refuses a time the event’s zone skips', () => {
    // New York skips 02:00–03:00 on March 10, 2030; London does not.
    onDeviceIn('Europe/London');
    const controller = controllerFor(
      {
        title: 'Standup',
        start: '2030-03-10T02:30',
        end: '2030-03-10T03:30',
      },
      inNewYork
    );
    expect(controller.dateRangeError()).toBe(
      'These times do not form a valid range in the selected time zone.'
    );
    expect(controller.canSave()).toBe(false);
  });

  it('keeps the event’s length in its zone when the start moves', () => {
    // London skips 01:00–02:00 on March 31, 2030: 2.5 hours in New York are
    // 90 minutes on the device's clock.
    onDeviceIn('Europe/London');
    const controller = controllerFor(
      {
        title: 'Offsite',
        start: '2030-03-31T00:30',
        end: '2030-03-31T03:00',
      },
      inNewYork
    );
    controller.setStart('2030-04-01T00:30');
    expect(controller.state()).toMatchObject({
      start: '2030-04-01T00:30',
      end: '2030-04-01T03:00',
    });
  });

  it('warns about guests once the event ended in its own zone', () => {
    // An hour ago in Kiritimati is tomorrow on a New York device's clock.
    onDeviceIn('America/New_York');
    const clockInKiritimati = (hoursFromNow: number) =>
      format(
        TZDateMini.tz(
          'Pacific/Kiritimati',
          new Date(Date.now() + hoursFromNow * HOUR_MS)
        ),
        DATETIME_VALUE
      );
    const controller = controllerFor(
      {
        title: 'Retro',
        start: clockInKiritimati(-2),
        end: clockInKiritimati(-1),
        guests: 'guest@example.com',
      },
      { clockTimeZone: () => 'Pacific/Kiritimati' }
    );
    expect(controller.pastEventWarning()).toBe(pastEventGuestsWarning());
  });
});

describe('pastEventWarning', () => {
  it('warns when a new event with guests already ended', () => {
    const controller = controllerFor({
      ...timedRange(-3),
      title: 'Retro',
      guests: 'guest@example.com',
    });
    expect(controller.pastEventWarning()).toBe(pastEventGuestsWarning());
  });

  it('warns once a guest is added to a past event', () => {
    const controller = controllerFor(timedRange(-3));
    expect(controller.pastEventWarning()).toBeUndefined();

    controller.setSelectedGuests([guest('guest@example.com')]);
    expect(controller.pastEventWarning()).toBe(pastEventGuestsWarning());
  });

  it('stays quiet for an upcoming event with guests', () => {
    const controller = controllerFor({
      ...timedRange(3),
      guests: 'guest@example.com',
    });
    expect(controller.pastEventWarning()).toBeUndefined();
  });

  it('stays quiet for a past event nobody is invited to', () => {
    expect(controllerFor(timedRange(-3)).pastEventWarning()).toBeUndefined();
  });

  it('stays quiet while the event is still running', () => {
    const controller = controllerFor({
      start: format(new Date(Date.now() - HOUR_MS / 2), DATETIME_VALUE),
      end: format(new Date(Date.now() + HOUR_MS), DATETIME_VALUE),
      guests: 'guest@example.com',
    });
    expect(controller.pastEventWarning()).toBeUndefined();
  });

  it('stays quiet when a finished event is edited without re-inviting', () => {
    const controller = controllerFor(
      { ...timedRange(-3), guests: 'guest@example.com' },
      { isEdit: true }
    );
    controller.setField('title', 'Retro notes');
    expect(controller.pastEventWarning()).toBeUndefined();
  });

  it('warns when a guest joins a finished event that is being edited', () => {
    const controller = controllerFor(
      { ...timedRange(-3), guests: 'guest@example.com' },
      { isEdit: true }
    );
    controller.setSelectedGuests([
      guest('guest@example.com'),
      guest('late@example.com'),
    ]);
    expect(controller.pastEventWarning()).toBe(pastEventGuestsWarning());
  });

  it('warns when an event with guests is moved into the past', () => {
    const controller = controllerFor(
      { ...timedRange(3), guests: 'guest@example.com' },
      { isEdit: true }
    );
    const past = timedRange(-3);
    controller.setStart(past.start);
    controller.setField('end', past.end);
    expect(controller.pastEventWarning()).toBe(pastEventGuestsWarning());
  });

  it('warns for an all-day event on a day that has passed', () => {
    const yesterday = format(new Date(Date.now() - 24 * HOUR_MS), 'yyyy-MM-dd');
    const today = format(new Date(), 'yyyy-MM-dd');
    const past = controllerFor({
      allDay: true,
      start: yesterday,
      end: yesterday,
      guests: 'guest@example.com',
    });
    expect(past.pastEventWarning()).toBe(pastEventGuestsWarning());

    const ongoing = controllerFor({
      allDay: true,
      start: today,
      end: today,
      guests: 'guest@example.com',
    });
    expect(ongoing.pastEventWarning()).toBeUndefined();
  });
});

it('restores the last edited clocks after toggling all-day and moving dates', () => {
  const controller = controllerFor({
    title: 'Planning',
    start: '2030-01-01T12:45',
    end: '2030-01-01T14:15',
  });
  controller.setEnd('2030-01-01T15:30');
  controller.setAllDay(true);
  controller.setStart('2030-01-03');
  controller.setAllDay(false);
  expect(controller.state()).toMatchObject({
    allDay: false,
    start: '2030-01-03T12:45',
    end: '2030-01-03T15:30',
  });
  controller.setAllDay(true);
  controller.setAllDay(false);
  expect(controller.state().end).toBe('2030-01-03T15:30');
});

describe('conferencing selection', () => {
  it('leaves the call unset on first use without requesting provider conferencing', () => {
    const controller = controllerFor({ title: 'Planning' });
    expect(controller.state().conference).toBe('none');
    expect(controller.submitValues()?.conferenceChoice).toBe('none');
    expect(controller.submitValues()?.conference).toBeUndefined();
  });

  it('carries changes between Macro, no link, and Google Meet through submission', () => {
    const controller = controllerFor({ title: 'Planning' });
    controller.setField('conference', 'none');
    expect(controller.submitValues()?.conferenceChoice).toBe('none');
    expect(controller.submitValues()?.conference).toBeUndefined();
    controller.setField('conference', 'google_meet');
    expect(controller.submitValues()?.conferenceChoice).toBe('google_meet');
    expect(controller.submitValues()?.conference).toBe('google_meet');
    controller.setField('conference', 'macro');
    expect(controller.submitValues()?.conferenceChoice).toBe('macro');
    expect(controller.submitValues()?.conference).toBeUndefined();
  });

  it('clears existing provider conferencing when switching to Macro', () => {
    const controller = controllerFor(
      { title: 'Planning', conference: 'google_meet' },
      { isEdit: true }
    );
    controller.setField('conference', 'macro');
    expect(controller.submitValues()?.conferenceChoice).toBe('macro');
    expect(controller.submitValues()?.conference).toBe('none');
  });

  it('keeps an edited event with no meeting link opted out', () => {
    const controller = controllerFor(
      { title: 'Planning', conference: 'none' },
      { isEdit: true }
    );
    expect(controller.submitValues()?.conferenceChoice).toBe('none');
    expect(controller.submitValues()?.conference).toBeUndefined();
  });

  it('submits preselected Google Meet on new events', () => {
    const controller = controllerFor({
      title: 'Planning',
      conference: 'google_meet',
    });
    expect(controller.submitValues()?.conference).toBe('google_meet');
  });

  // A failed create reopens with the call it was saved with.
  it.each(['google_meet', 'microsoft_teams'] as const)(
    'sends no provider conferencing when a new event opened with %s switches to Macro or no call',
    (provider) => {
      const controller = controllerFor({
        title: 'Planning',
        conference: provider,
      });
      controller.setField('conference', 'macro');
      expect(controller.submitValues()?.conferenceChoice).toBe('macro');
      expect(controller.submitValues()).not.toHaveProperty('conference');
      controller.setField('conference', 'none');
      expect(controller.submitValues()).not.toHaveProperty('conference');
    }
  );

  // The grid, search, phone month view and an email's event open this way.
  it.each([
    ['google_meet', 'google'],
    ['microsoft_teams', 'outlook'],
  ] as const)(
    'sends no provider conferencing when a new event leaves its remembered %s for Macro',
    (provider, accountId) => {
      const controller = controllerFor(
        { title: 'Planning', calendarId: 'work' },
        {
          conferenceIsDefault: true,
          calendarOptions: () => [
            {
              id: 'work',
              accountId,
              label: 'Work',
              color: '#000000',
              capabilities: {
                conferenceProvider: provider,
                autoDecline: true,
                customRecurrence: true,
                emailReminders: true,
                guestPolicy: true,
                removeConference: true,
                resetRsvp: true,
              },
            },
          ],
          conferencePreference: {
            value: (account) => (account === accountId ? provider : undefined),
            remember: () => {},
          },
        }
      );
      expect(controller.initialConferenceChoice()).toBe(provider);
      expect(controller.submitValues()?.conference).toBe(provider);
      controller.setField('conference', 'macro');
      expect(controller.submitValues()?.conferenceChoice).toBe('macro');
      expect(controller.submitValues()).not.toHaveProperty('conference');
    }
  );
});

const MIXED_CALENDARS = () => [
  { id: 'shared-1', label: 'Team', color: '#000000', isPrimary: false },
  { id: 'primary-1', label: 'Mine', color: '#000000', isPrimary: true },
];

describe('out of office', () => {
  it('keeps the all-day range on switch and defaults the decline mode', () => {
    const today = format(new Date(), 'yyyy-MM-dd');
    const controller = controllerFor({
      allDay: true,
      start: today,
      end: today,
      title: 'Away',
    });
    controller.setEventKind('out_of_office');

    expect(controller.isOutOfOffice()).toBe(true);
    // The switch keeps all-day; an all-day out-of-office save is encoded as a
    // full-day timed span, since Google has no date-based out-of-office event.
    expect(controller.state().allDay).toBe(true);
    expect(controller.submitValues()?.time.kind).toBe('timed');
    expect(controller.state().outOfOffice).toEqual({
      autoDeclineMode: 'decline_none',
      declineMessage: '',
    });
  });

  it('offers only primary calendars and steers the selection onto one', () => {
    const controller = controllerFor(
      { ...timedRange(3), title: 'Away', calendarId: 'shared-1' },
      { calendarOptions: MIXED_CALENDARS }
    );
    controller.setEventKind('out_of_office');

    expect(controller.calendarOptions().map((option) => option.id)).toEqual([
      'primary-1',
    ]);
    expect(controller.effectiveCalendarId()).toBe('primary-1');

    controller.setEventKind('default');
    expect(controller.effectiveCalendarId()).toBe('shared-1');
  });

  it('creates with the decline settings and without hidden fields', () => {
    const controller = controllerFor(
      {
        ...timedRange(3),
        title: 'Away',
        guests: 'guest@example.com',
        location: 'HQ',
        description: 'Send help',
        conference: 'google_meet',
      },
      { calendarOptions: MIXED_CALENDARS }
    );
    controller.setEventKind('out_of_office');
    controller.setOutOfOffice({
      autoDeclineMode: 'decline_all_conflicting_invitations',
      declineMessage: '  Back Monday  ',
    });

    const values = controller.submitValues();
    expect(values?.outOfOffice).toEqual({
      autoDeclineMode: 'decline_all_conflicting_invitations',
      declineMessage: 'Back Monday',
    });
    expect(values?.guestEmails).toEqual([]);
    expect(values?.location).toBe('');
    expect(values?.description).toBe('');
    expect(values?.conference).toBeUndefined();
    expect(values?.conferenceChoice).toBe('none');
    expect(values?.calendarId).toBe('primary-1');
  });

  it('switching back to a regular event restores the hidden fields', () => {
    const controller = controllerFor({
      ...timedRange(3),
      title: 'Sync',
      guests: 'guest@example.com',
      location: 'HQ',
      description: 'Initial notes',
    });
    controller.setField('description', 'Edited notes');
    controller.setEventKind('out_of_office');
    controller.setOutOfOffice({
      autoDeclineMode: 'decline_all_conflicting_invitations',
      declineMessage: 'Away',
    });
    controller.setEventKind('default');

    const values = controller.submitValues();
    expect(values?.outOfOffice).toBeUndefined();
    expect(values?.guestEmails).toEqual(['guest@example.com']);
    expect(values?.location).toBe('HQ');
    expect(values?.description).toBe('Edited notes');
    controller.setEventKind('out_of_office');
    expect(controller.state().outOfOffice?.declineMessage).toBe('Away');
    expect(controller.submitValues()?.description).toBe('');
    controller.setEventKind('default');
    controller.setField('description', 'Initial notes');
    expect(controller.isDirty()).toBe(false);
  });

  it('edits pass the hidden guest and location values through untouched', () => {
    const controller = controllerFor(
      {
        ...timedRange(3),
        title: 'Away',
        eventType: 'out_of_office',
        guests: 'guest@example.com',
        location: 'HQ',
      },
      { isEdit: true }
    );

    expect(controller.isDirty()).toBe(false);
    const values = controller.submitValues();
    expect(values?.guestEmails).toEqual(['guest@example.com']);
    expect(values?.location).toBe('HQ');
  });

  it('edits only patch decline settings the user actually picked', () => {
    const controller = controllerFor(
      { ...timedRange(3), title: 'Away', eventType: 'out_of_office' },
      { isEdit: true }
    );
    expect(controller.isDirty()).toBe(false);
    expect(controller.submitValues()?.outOfOffice).toBeUndefined();

    controller.setOutOfOffice({
      autoDeclineMode: 'decline_only_new_conflicting_invitations',
      declineMessage: '',
    });
    expect(controller.isDirty()).toBe(true);
    expect(controller.submitValues()?.outOfOffice).toEqual({
      autoDeclineMode: 'decline_only_new_conflicting_invitations',
    });
  });
});

it('submits guest permissions only when they change', () => {
  const controller = controllerFor(
    {
      ...timedRange(3),
      title: 'Planning',
      guestPolicy: {
        canModify: false,
        canInviteOthers: false,
        canSeeOtherGuests: true,
      },
    },
    { isEdit: true }
  );
  expect(controller.isDirty()).toBe(false);
  expect(controller.submitValues()?.guestPolicy).toBeUndefined();

  controller.setGuestPolicy({
    canModify: false,
    canInviteOthers: true,
    canSeeOtherGuests: true,
  });
  expect(controller.isDirty()).toBe(true);
  expect(controller.submitValues()?.guestPolicy).toEqual({
    canModify: false,
    canInviteOthers: true,
    canSeeOtherGuests: true,
  });

  controller.setGuestPolicy({
    canModify: false,
    canInviteOthers: false,
    canSeeOtherGuests: true,
  });
  expect(controller.isDirty()).toBe(false);
  expect(controller.submitValues()?.guestPolicy).toBeUndefined();
});

it('returns locked details to the event’s own and keeps the viewer’s reminders', () => {
  const controller = controllerFor(
    {
      start: '2030-01-01T12:00',
      end: '2030-01-01T13:00',
      title: 'Planning',
      location: 'Room 1',
      description: 'Agenda',
      recurrenceLines: ['RRULE:FREQ=DAILY'],
      reminders: { useDefault: false, overrides: [] },
    },
    { isEdit: true }
  );
  controller.setField('title', 'Planning review');
  controller.setField('location', 'Room 4');
  controller.setField('description', 'Agenda and notes');
  controller.setStart('2030-01-01T15:00');
  controller.changeRecurrenceChoice('none');
  controller.setReminderMinutes([30]);

  controller.resetDetails();

  expect(controller.submitValues()).toMatchObject({
    title: 'Planning',
    location: 'Room 1',
    description: 'Agenda',
    time: { kind: 'timed' },
    reminders: {
      useDefault: false,
      overrides: [{ method: 'popup', minutes: 30 }],
    },
  });
  expect(controller.state().start).toBe('2030-01-01T12:00');
  expect(controller.recurrenceLines()).toEqual(['RRULE:FREQ=DAILY']);
  expect(controller.isDirty()).toBe(true);

  controller.setReminderMinutes([]);
  expect(controller.isDirty()).toBe(false);
});

it('drops guest permissions picked before switching to a calendar without them', () => {
  const google = {
    id: 'work',
    label: 'Work',
    color: '#123456',
    provider: 'google' as const,
    isPrimary: true,
    capabilities: {
      autoDecline: true,
      emailReminders: true,
      customRecurrence: true,
      removeConference: true,
      resetRsvp: true,
      guestPolicy: true,
    },
  };
  const outlook = {
    ...google,
    id: 'personal',
    label: 'Personal Outlook',
    provider: 'outlook' as const,
    capabilities: { ...google.capabilities, guestPolicy: false },
  };
  const controller = controllerFor(
    { ...timedRange(3), title: 'Planning', calendarId: 'work' },
    { calendarOptions: () => [google, outlook] }
  );
  controller.setGuestPolicy({
    canModify: true,
    canInviteOthers: true,
    canSeeOtherGuests: true,
  });
  expect(controller.submitValues()?.guestPolicy).toBeDefined();

  controller.setField('calendarId', 'personal');
  expect(controller.submitValues()?.guestPolicy).toBeUndefined();
});

it('clears an unsupported call when switching to an account without a remembered choice', () => {
  const controller = controllerFor(
    { ...timedRange(3), title: 'Meeting', conference: 'google_meet' },
    {
      calendarOptions: () => [
        {
          id: 'personal',
          label: 'Personal Outlook',
          color: '#0078d4',
          provider: 'outlook',
          isPrimary: true,
          capabilities: {
            autoDecline: true,
            emailReminders: true,
            customRecurrence: false,
            removeConference: false,
            resetRsvp: false,
            guestPolicy: false,
          },
        },
      ],
    }
  );
  controller.setField('calendarId', 'personal');
  expect(controller.state().conference).toBe('none');
  expect(controller.conferenceError()).toBeUndefined();
  expect(controller.canSave()).toBe(true);
  expect(controller.submitValues()).toBeDefined();
});

it('allows unrelated edits to an existing Teams meeting on a calendar without conference creation', () => {
  const controller = controllerFor(
    {
      ...timedRange(3),
      title: 'Received meeting',
      calendarId: 'personal',
      conference: 'microsoft_teams',
    },
    {
      isEdit: true,
      calendarOptions: () => [
        {
          id: 'personal',
          label: 'Personal Outlook',
          color: '#0078d4',
          provider: 'outlook',
          isPrimary: true,
          capabilities: {
            autoDecline: true,
            emailReminders: true,
            customRecurrence: false,
            removeConference: false,
            resetRsvp: false,
            guestPolicy: false,
          },
        },
      ],
    }
  );
  controller.setField('title', 'Updated notes');
  expect(controller.conferenceError()).toBeUndefined();
  expect(controller.canSave()).toBe(true);
  expect(controller.submitValues()?.conference).toBeUndefined();
});

describe('moving the start', () => {
  const timed = {
    allDay: false,
    start: '2030-01-01T10:00',
    end: '2030-01-01T11:30',
  };

  it('carries the end along, keeping the event’s length', () => {
    const controller = controllerFor(timed);
    controller.setStart('2030-01-01T14:00');
    expect(controller.state()).toMatchObject({
      start: '2030-01-01T14:00',
      end: '2030-01-01T15:30',
    });
    controller.setStart('2030-01-02T23:00');
    expect(controller.state().end).toBe('2030-01-03T00:30');
    expect(controller.dateRangeError()).toBeUndefined();
  });

  it('keeps the edited length when the start changes after picking an end', () => {
    const controller = controllerFor(timed);
    controller.setEnd('2030-01-01T17:00');
    controller.setStart('2030-01-01T15:00');
    expect(controller.state()).toMatchObject({
      start: '2030-01-01T15:00',
      end: '2030-01-01T22:00',
    });
  });

  it('does the same for all-day dates', () => {
    const allDay = { allDay: true, start: '2030-01-01', end: '2030-01-02' };
    const following = controllerFor(allDay);
    following.setStart('2030-01-05');
    expect(following.state().end).toBe('2030-01-06');

    const picked = controllerFor(allDay);
    picked.setEnd('2030-01-04');
    picked.setStart('2030-01-03');
    expect(picked.state().end).toBe('2030-01-06');
  });

  it('follows the start again once the times are rewritten', () => {
    const toggled = controllerFor(timed);
    toggled.setEnd('2030-01-01T17:00');
    toggled.setAllDay(true);
    toggled.setStart('2030-01-03');
    expect(toggled.state()).toMatchObject({
      start: '2030-01-03',
      end: '2030-01-03',
    });

    const reset = controllerFor(timed, { isEdit: true });
    reset.setEnd('2030-01-01T17:00');
    reset.resetDetails();
    reset.setStart('2030-01-01T12:00');
    expect(reset.state().end).toBe('2030-01-01T13:30');
  });

  it('keeps the end of a range that has no length to keep', () => {
    const controller = controllerFor({
      allDay: false,
      start: '2030-01-01T12:00',
      end: '2030-01-01T09:00',
    });
    controller.setStart('2030-01-01T08:00');
    expect(controller.state().end).toBe('2030-01-01T09:00');
  });
});

it('keeps optional values in summaries until their editor is requested', () => {
  createRoot((dispose) => {
    const [value, setValue] = createSignal('Saved notes');
    const fields = createComposerOptionalFields({
      value,
      disabled: () => false,
    });
    expect(fields.initiallyVisible('description')).toBe(true);
    expect(fields.visible('description')).toBe(false);
    expect(fields.reveal('description')).toBe(true);
    expect(fields.visible('description')).toBe(true);
    setValue('Edited notes');
    expect(fields.visible('description')).toBe(true);
    expect(value()).toBe('Edited notes');
    expect(fields.remove('description')).toBe(false);
    setValue('');
    expect(fields.remove('description')).toBe(true);
    expect(fields.visible('description')).toBe(false);
    dispose();
  });
});

it('does not open a disabled optional editor or discard its saved value', () => {
  createRoot((dispose) => {
    const value = () => 'Saved location';
    const fields = createComposerOptionalFields({
      value,
      disabled: () => true,
    });
    expect(fields.reveal('location')).toBe(false);
    expect(fields.visible('location')).toBe(false);
    expect(fields.remove('location')).toBe(false);
    expect(value()).toBe('Saved location');
    dispose();
  });
});

describe('composer guest picker selection', () => {
  it('never offers the organizer and keeps them when every guest is unchecked', () => {
    const organizer = guest('host@example.com');
    const attendee = guest('person@example.com');
    let saved = [organizer, attendee];
    const picker = organizerKeptGuests(saved, 'HOST@example.com', (next) => {
      saved = next;
    });
    expect(picker.pickable).toEqual([attendee]);
    picker.change([]);
    expect(saved).toEqual([organizer]);
  });
});

describe('the guests the composer lists', () => {
  const attendee = (
    email: string,
    flags: { isOrganizer?: boolean; isSelf?: boolean } = {}
  ) => ({
    email,
    isOptional: false,
    isOrganizer: flags.isOrganizer ?? false,
    isSelf: flags.isSelf ?? false,
    responseStatus: 'accepted' as const,
  });
  const emails = (guests: SelectedEventEditorGuest[]) =>
    guests.map((item) => item.data.email);

  it('lists the viewer invited by someone else, as the only guest', () => {
    const attendees = [
      attendee('host@example.com', { isOrganizer: true }),
      attendee('me@example.com', { isSelf: true }),
    ];
    // The editable list leaves out the viewer: only the organizer is chosen.
    const chosen = [guest('host@example.com')];
    const shown = shownComposerGuests(chosen, chosen, attendees, []);
    expect(emails(shown)).toEqual(['host@example.com', 'me@example.com']);
  });

  it('lists the viewer beside another guest', () => {
    const attendees = [
      attendee('host@example.com', { isOrganizer: true }),
      attendee('me@example.com', { isSelf: true }),
      attendee('person@example.com'),
    ];
    const chosen = [guest('host@example.com'), guest('person@example.com')];
    const shown = shownComposerGuests(chosen, chosen, attendees, []);
    expect(emails(shown)).toEqual([
      'host@example.com',
      'person@example.com',
      'me@example.com',
    ]);
  });

  it('adds no one when the viewer is already chosen or organizes', () => {
    const chosen = [guest('host@example.com'), guest('ME@example.com')];
    expect(
      shownComposerGuests(
        chosen,
        chosen,
        [
          attendee('host@example.com', { isOrganizer: true }),
          attendee('me@example.com', { isSelf: true }),
        ],
        []
      )
    ).toBe(chosen);
    const organized = [guest('me@example.com'), guest('person@example.com')];
    expect(
      shownComposerGuests(
        organized,
        organized,
        [
          attendee('me@example.com', { isOrganizer: true, isSelf: true }),
          attendee('person@example.com'),
        ],
        []
      )
    ).toBe(organized);
  });

  it('keeps a viewer removed from the guests they started among', () => {
    // A meeting their writable secondary calendar organizes lists the viewer
    // as a guest they may remove.
    const attendees = [
      attendee('team@group.example.com', { isOrganizer: true }),
      attendee('me@example.com', { isSelf: true }),
      attendee('person@example.com'),
    ];
    const started = [
      guest('team@group.example.com'),
      guest('me@example.com'),
      guest('person@example.com'),
    ];
    const removed = [started[0], started[2]];
    expect(
      emails(shownComposerGuests(removed, started, attendees, []))
    ).toEqual(['team@group.example.com', 'person@example.com']);
  });
});

describe('a series whose zone puts it on another day than the device’s', () => {
  const device = process.env.TZ;
  afterEach(() => {
    if (device === undefined) delete process.env.TZ;
    else process.env.TZ = device;
  });

  /**
   * The series' occurrence as the composer opens it, on the device's clock,
   * with the zone its rule counts days in taken from the occurrence as event
   * details take it.
   */
  function seriesFor(options: {
    device: string;
    clock?: string;
    timeZone: string;
    occurrenceKey: string;
    start: string;
    end: string;
    rule: string;
  }) {
    process.env.TZ = options.device;
    const event = {
      allDay: false,
      timeZone: options.timeZone,
      occurrenceKey: options.occurrenceKey,
    };
    return controllerFor(
      {
        title: 'Series',
        allDay: false,
        start: options.start,
        end: options.end,
        recurrenceLines: [`RRULE:${options.rule}`],
      },
      {
        isEdit: true,
        clockTimeZone: () => options.clock,
        recurrenceZone: (clock) => eventRecurrenceZone(event, clock),
      }
    );
  }
  const labels = (controller: ReturnType<typeof controllerFor>) =>
    controller.recurrenceOptions().map((option) => option.label);
  const saved = (
    controller: ReturnType<typeof controllerFor>,
    choice: string
  ) => {
    controller.changeRecurrenceChoice(choice);
    return controller.submitValues()?.recurrenceLines;
  };

  // Thursdays at 22:00 in New York are Fridays at 03:00 in UTC.
  const newYork = (rule: string) =>
    seriesFor({
      device: 'UTC',
      timeZone: 'America/New_York',
      occurrenceKey: '2026-12-18T03:00:00Z',
      start: '2026-12-18T03:00',
      end: '2026-12-18T03:15',
      rule,
    });
  const eastern = () =>
    recurrenceZoneName('America/New_York', new Date('2026-12-18T03:00:00Z'));

  it('words the series in the device’s days and keeps its rule on an untouched save', () => {
    const controller = newYork('FREQ=WEEKLY;BYDAY=TH');
    expect(controller.recurrenceChoice()).toBe('weekly');
    expect(controller.selectedRecurrenceOption().label).toBe(
      'Weekly on Friday'
    );
    expect(labels(controller)).toEqual([
      'Does not repeat',
      'Daily',
      'Weekly on Friday',
      `Monthly on the third Thursday (${eastern()})`,
      'Yearly on December 18',
      'Every weekday',
      'Custom',
    ]);
    expect(controller.submitValues()?.recurrenceLines).toEqual([
      'RRULE:FREQ=WEEKLY;BYDAY=TH',
    ]);
  });

  it('saves each preset in the series’ own days', () => {
    const controller = newYork('FREQ=DAILY');
    expect(saved(controller, 'weekly')).toEqual(['RRULE:FREQ=WEEKLY;BYDAY=TH']);
    expect(saved(controller, 'weekdays')).toEqual([
      'RRULE:FREQ=WEEKLY;BYDAY=SU,MO,TU,WE,TH',
    ]);
    expect(saved(controller, 'monthly')).toEqual([
      'RRULE:FREQ=MONTHLY;BYDAY=3TH',
    ]);
    expect(saved(controller, 'annually')).toEqual(['RRULE:FREQ=YEARLY']);
    expect(saved(controller, 'daily')).toEqual(['RRULE:FREQ=DAILY']);
  });

  it('opens the custom day chips on the device’s days and saves them in the series’', () => {
    const controller = newYork('FREQ=WEEKLY;BYDAY=TU,TH');
    expect(controller.recurrenceChoice()).toBe('custom');
    expect(controller.customConfig().byDay).toEqual(['WE', 'FR']);
    expect(controller.describeRecurrence(controller.customConfig())).toBe(
      'Weekly on Wednesday and Friday'
    );
    expect(controller.submitValues()?.recurrenceLines).toEqual([
      'RRULE:FREQ=WEEKLY;BYDAY=TU,TH',
    ]);
    controller.setCustomConfig((config) => ({
      ...config,
      byDay: ['MO', 'FR'],
    }));
    expect(controller.submitValues()?.recurrenceLines).toEqual([
      'RRULE:FREQ=WEEKLY;BYDAY=SU,TH',
    ]);
  });

  it('reads a monthly nth weekday in the series’ zone and names it', () => {
    const controller = newYork('FREQ=MONTHLY;BYDAY=3TH');
    expect(controller.recurrenceChoice()).toBe('monthly');
    expect(controller.selectedRecurrenceOption().label).toBe(
      `Monthly on the third Thursday (${eastern()})`
    );
    expect(controller.submitValues()?.recurrenceLines).toEqual([
      'RRULE:FREQ=MONTHLY;BYDAY=3TH',
    ]);
  });

  // Moving its time moves the series into the composer's zone, the
  // device's, whose days the form shows.
  it('saves the rule in the device’s days once the series’ time moves', () => {
    const controller = newYork('FREQ=WEEKLY;BYDAY=TH');
    controller.setStart('2026-12-19T03:00');
    controller.setField('end', '2026-12-19T03:15');
    expect(controller.selectedRecurrenceOption().label).toBe(
      'Weekly on Saturday'
    );
    expect(controller.submitValues()?.recurrenceLines).toEqual([
      'RRULE:FREQ=WEEKLY;BYDAY=SA',
    ]);
    expect(saved(controller, 'monthly')).toEqual([
      'RRULE:FREQ=MONTHLY;BYDAY=3SA',
    ]);
    controller.changeRecurrenceChoice('weekly');
    controller.setStart('2026-12-18T03:00');
    controller.setField('end', '2026-12-18T03:15');
    expect(controller.submitValues()?.recurrenceLines).toEqual([
      'RRULE:FREQ=WEEKLY;BYDAY=TH',
    ]);
  });

  it('keeps the shown weekday when only the series’ end moves', () => {
    const controller = newYork('FREQ=WEEKLY;BYDAY=TU,TH');
    controller.setField('end', '2026-12-18T04:00');
    expect(controller.customConfig().byDay).toEqual(['WE', 'FR']);
    expect(controller.submitValues()?.recurrenceLines).toEqual([
      'RRULE:FREQ=WEEKLY;BYDAY=WE,FR',
    ]);
  });

  it('keeps the custom day chips when the series turns all-day', () => {
    const controller = newYork('FREQ=WEEKLY;BYDAY=TU,TH');
    controller.setAllDay(true);
    expect(controller.customConfig().byDay).toEqual(['WE', 'FR']);
    expect(controller.submitValues()?.recurrenceLines).toEqual([
      'RRULE:FREQ=WEEKLY;BYDAY=WE,FR',
    ]);
  });

  // The device moved on while the composer was being edited, so the
  // composer kept its clock.
  it('reads the days on the composer’s clock when the device is elsewhere', () => {
    const controller = seriesFor({
      device: 'America/Los_Angeles',
      clock: 'UTC',
      timeZone: 'America/New_York',
      occurrenceKey: '2026-12-18T03:00:00Z',
      start: '2026-12-18T03:00',
      end: '2026-12-18T03:15',
      rule: 'FREQ=WEEKLY;BYDAY=TH',
    });
    expect(controller.selectedRecurrenceOption().label).toBe(
      'Weekly on Friday'
    );
    controller.setField('title', 'Renamed');
    expect(controller.submitValues()?.recurrenceLines).toEqual([
      'RRULE:FREQ=WEEKLY;BYDAY=TH',
    ]);
    expect(saved(controller, 'weekdays')).toEqual([
      'RRULE:FREQ=WEEKLY;BYDAY=SU,MO,TU,WE,TH',
    ]);
  });

  it('words a month-day rule it can’t edit as event details do', () => {
    const tenth = newYork('FREQ=MONTHLY;BYMONTHDAY=10');
    expect(tenth.recurrenceChoice()).toBe('existing');
    expect(tenth.selectedRecurrenceOption().label).toBe(
      'Custom: Monthly on the 11th (unchanged)'
    );
    expect(tenth.submitValues()?.recurrenceLines).toBeUndefined();
    const late = newYork('FREQ=MONTHLY;BYMONTHDAY=28');
    expect(late.selectedRecurrenceOption().label).toBe(
      `Custom: Monthly on the 28th (${eastern()}) (unchanged)`
    );
    // Moved, the series counts its days on the device's clock.
    tenth.setField('end', '2026-12-18T04:00');
    expect(tenth.selectedRecurrenceOption().label).toBe(
      'Custom: Monthly on the 10th (unchanged)'
    );
  });

  // Mondays at 08:00 in Tokyo are Sundays at 23:00 in UTC.
  const tokyo = (rule: string) =>
    seriesFor({
      device: 'UTC',
      timeZone: 'Asia/Tokyo',
      occurrenceKey: '2026-12-13T23:00:00Z',
      start: '2026-12-13T23:00',
      end: '2026-12-13T23:30',
      rule,
    });

  it('moves the days the other way for a device behind the series’ zone', () => {
    const japan = recurrenceZoneName(
      'Asia/Tokyo',
      new Date('2026-12-13T23:00:00Z')
    );
    const controller = tokyo('FREQ=WEEKLY;BYDAY=MO');
    expect(controller.recurrenceChoice()).toBe('weekly');
    expect(labels(controller)).toEqual([
      'Does not repeat',
      'Daily',
      'Weekly on Sunday',
      `Monthly on the second Monday (${japan})`,
      'Yearly on December 13',
      'Every weekday',
      'Custom',
    ]);
    expect(controller.submitValues()?.recurrenceLines).toEqual([
      'RRULE:FREQ=WEEKLY;BYDAY=MO',
    ]);
    expect(saved(controller, 'weekdays')).toEqual([
      'RRULE:FREQ=WEEKLY;BYDAY=TU,WE,TH,FR,SA',
    ]);
    expect(saved(controller, 'monthly')).toEqual([
      'RRULE:FREQ=MONTHLY;BYDAY=2MO',
    ]);
    expect(saved(controller, 'weekly')).toEqual(['RRULE:FREQ=WEEKLY;BYDAY=MO']);
    controller.changeRecurrenceChoice('custom');
    expect(controller.customConfig().byDay).toEqual(['SU']);
    controller.setCustomConfig((config) => ({
      ...config,
      byDay: ['SU', 'SA'],
    }));
    expect(controller.submitValues()?.recurrenceLines).toEqual([
      'RRULE:FREQ=WEEKLY;BYDAY=SU,MO',
    ]);
  });

  // 13:30 on Thursdays in Tokyo is 23:30 on Wednesday in New York's winter
  // and 00:30 on Thursday in its summer.
  it('keeps the series’ own days, with its zone named, where the device’s day changes over the year', () => {
    const controller = seriesFor({
      device: 'America/New_York',
      timeZone: 'Asia/Tokyo',
      occurrenceKey: '2027-01-07T04:30:00Z',
      start: '2027-01-06T23:30',
      end: '2027-01-07T00:00',
      rule: 'FREQ=WEEKLY;BYDAY=TH',
    });
    const japan = recurrenceZoneName(
      'Asia/Tokyo',
      new Date('2027-01-07T04:30:00Z')
    );
    expect(controller.recurrenceChoice()).toBe('weekly');
    expect(controller.selectedRecurrenceOption().label).toBe(
      `Weekly on Thursday (${japan})`
    );
    expect(controller.startForRecurrence().getDay()).toBe(4);
    expect(controller.submitValues()?.recurrenceLines).toEqual([
      'RRULE:FREQ=WEEKLY;BYDAY=TH',
    ]);
    expect(saved(controller, 'weekdays')).toEqual([
      'RRULE:FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR',
    ]);
  });
});
