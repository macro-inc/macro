import { createRoot } from 'solid-js';
import { afterEach, expect, it } from 'vitest';
import { createCalendarEventFormController } from '../components/composer/create-calendar-event-form-controller';
import {
  defaultEditorInitialValues,
  type EventEditorConferenceChoice,
} from '../components/composer/event-form-model';
import type { CalendarEvent } from '../types';
import { createCalendarComposer } from './create-calendar-composer';

const disposers: (() => void)[] = [];

afterEach(() => {
  for (const dispose of disposers.splice(0)) dispose();
});

function composer(options: { isEdit: boolean; eventColor?: string }) {
  return createRoot((dispose) => {
    disposers.push(dispose);
    const controller = createCalendarEventFormController({
      initialValue: {
        ...defaultEditorInitialValues(new Date(), true),
        calendarId: 'work',
      },
      isEdit: options.isEdit,
      calendarOptions: () => [
        { id: 'work', label: 'Work', color: '#039be5' },
        { id: 'home', label: 'Home', color: '#0b8043' },
      ],
      guestOptions: () => [],
    });
    const model = createCalendarComposer({
      controller,
      pending: false,
      isEdit: options.isEdit,
      eventColor: options.eventColor,
      onSubmit: () => {},
    });
    return { controller, model };
  });
}

it("shows a saved event's own color over its calendar's", () => {
  const { model } = composer({ isEdit: true, eventColor: '#f4511e' });
  expect(model.eventColor()).toBe('#f4511e');
});

it("shows the calendar's color for a saved event without its own", () => {
  const { model } = composer({ isEdit: true });
  expect(model.eventColor()).toBe('#039be5');
});

// A save moves an edited series into a zone picked here, so its rule is
// saved in that zone's days.
it('counts a zone picked in the composer, not one it moves to with the device', () => {
  const { model } = composer({ isEdit: true });
  expect(model.timeZoneChanged()).toBe(false);
  model.setTimeZone('Asia/Tokyo');
  expect(model.timeZoneChanged()).toBe(true);
  model.replaceTimeZone('Asia/Tokyo');
  expect(model.timeZoneChanged()).toBe(false);
});

it('follows the calendar a new event is saved to', () => {
  const { controller, model } = composer({ isEdit: false });
  controller.setField('calendarId', 'home');
  expect(model.eventColor()).toBe('#0b8043');
});

function outlookComposer(
  conference: EventEditorConferenceChoice,
  provider: CalendarEvent['conferenceProvider']
) {
  return createRoot((dispose) => {
    disposers.push(dispose);
    const controller = createCalendarEventFormController({
      initialValue: {
        ...defaultEditorInitialValues(new Date(), true),
        calendarId: 'outlook',
        conference,
      },
      isEdit: true,
      calendarOptions: () => [
        {
          id: 'outlook',
          label: 'Outlook',
          color: '#0078d4',
          provider: 'outlook',
          capabilities: {
            autoDecline: true,
            emailReminders: true,
            customRecurrence: false,
            removeConference: false,
            resetRsvp: false,
            guestPolicy: false,
            conferenceProvider: 'microsoft_teams',
          },
        },
      ],
      guestOptions: () => [],
    });
    const model = createCalendarComposer({
      controller,
      pending: false,
      isEdit: true,
      existingConference: { url: 'https://teams.microsoft.com/l/x', provider },
      onSubmit: () => {},
    });
    return { controller, model };
  });
}

it('holds turning off the Teams meeting Outlook keeps on an event that also has a Macro call', () => {
  const { controller, model } = outlookComposer('macro', 'microsoft_teams');
  expect(model.conferenceLocked()).toBe(false);
  expect(model.conferenceRemovalPending()).toBe(false);
  controller.setField('conference', 'microsoft_teams');
  expect(model.conferenceRemovalPending()).toBe(false);
  controller.setField('conference', 'none');
  expect(model.conferenceRemovalPending()).toBe(true);
  model.undoConferenceRemoval();
  expect(controller.state().conference).toBe('macro');
});

it('lets an Outlook event with only a Macro call drop it', () => {
  const { controller, model } = outlookComposer('macro', undefined);
  controller.setField('conference', 'none');
  expect(model.conferenceRemovalPending()).toBe(false);
});

it('lets an Outlook event save when its Teams link opened as no call', () => {
  const { model } = outlookComposer('none', 'microsoft_teams');
  expect(model.conferenceRemovalPending()).toBe(false);
});

it('keeps the Teams-only event on Outlook to keeping or replacing its meeting', () => {
  const { controller, model } = outlookComposer(
    'microsoft_teams',
    'microsoft_teams'
  );
  expect(model.conferenceLocked()).toBe(true);
  controller.setField('conference', 'none');
  expect(model.conferenceRemovalPending()).toBe(true);
});
