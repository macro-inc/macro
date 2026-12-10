import { typedTimeOption } from '@app/components/date-time-range/time-options';
import { createRoot } from 'solid-js';
import { describe, expect, it, onTestFinished } from 'vitest';
import { createComposerWhen } from '../../primitives/create-composer-when';
import { createCalendarEventFormController } from './create-calendar-event-form-controller';
import {
  buildEventTime,
  calendarSelectionToEditorInitialValues,
  convertTimesForAllDay,
  defaultEditorInitialValues,
  type EventEditorInitialValues,
  eventDateValidationError,
  eventHasEnded,
} from './event-form-model';

const NOW = new Date('2026-08-25T12:00:00');

function values(
  overrides: Partial<EventEditorInitialValues>
): EventEditorInitialValues {
  return { ...defaultEditorInitialValues(NOW), ...overrides };
}

/** Local midnight of a `yyyy-MM-dd` date as a UTC ISO instant. */
function localMidnight(date: string): string {
  return new Date(`${date}T00:00`).toISOString();
}

describe('eventDateValidationError', () => {
  it('distinguishes incomplete and unparseable endpoints for timed and all-day drafts', () => {
    expect(eventDateValidationError(values({ start: '' }))).toContain('start');
    expect(eventDateValidationError(values({ end: '' }))).toContain('end');
    expect(eventDateValidationError(values({ start: 'not-a-date' }))).toContain(
      'start'
    );
    expect(
      eventDateValidationError(
        values({ allDay: true, start: '2026-02-30', end: '2026-03-01' })
      )
    ).toContain('start');
    expect(
      eventDateValidationError(
        values({ allDay: true, start: '2026-03-01', end: 'bad' })
      )
    ).toContain('end');
    expect(
      eventDateValidationError(
        values({ allDay: true, start: '2026-03-01', end: '2026-03-01' })
      )
    ).toBeUndefined();
  });
});

describe('new event conferencing', () => {
  it('starts new events without selecting a call even when Macro calls are available', () => {
    expect(defaultEditorInitialValues(NOW, true).conference).toBe('none');
    expect(
      calendarSelectionToEditorInitialValues(
        {
          start: NOW,
          end: new Date(NOW.getTime() + 60 * 60 * 1000),
          allDay: false,
        },
        true
      ).conference
    ).toBe('none');
  });

  it('defaults to no link when calls are unavailable', () => {
    expect(defaultEditorInitialValues(NOW).conference).toBe('none');
  });
});

describe('all-day clock restoration', () => {
  it('restores saved clocks on the selected dates and preserves invalid ranges', () => {
    const timed = values({
      start: '2026-08-25T12:45',
      end: '2026-08-25T14:15',
    });
    const allDay = {
      ...convertTimesForAllDay(timed, true),
      start: '2026-08-27',
      end: '2026-08-29',
    };
    expect(convertTimesForAllDay(allDay, false, timed)).toMatchObject({
      start: '2026-08-27T12:45',
      end: '2026-08-29T14:15',
      allDay: false,
    });
    expect(
      convertTimesForAllDay(
        values({ allDay: true, start: '2026-08-25', end: '2026-08-25' }),
        false,
        { start: '2026-08-25T15:00', end: '2026-08-25T14:00' }
      )
    ).toMatchObject({ start: '2026-08-25T15:00', end: '2026-08-25T14:00' });
  });
  it('uses a one-hour slot at the next half hour when no prior clocks exist', () => {
    expect(
      convertTimesForAllDay(
        values({ allDay: true, start: '2026-08-25', end: '2026-08-25' }),
        false,
        undefined,
        new Date('2026-08-25T10:40:00')
      )
    ).toMatchObject({ start: '2026-08-25T11:00', end: '2026-08-25T12:00' });
  });
});

describe('calendar reminder defaults', () => {
  it('follows the chosen calendar until the reminders are customized', () => {
    const controller = createRoot((dispose) => {
      onTestFinished(dispose);
      return createCalendarEventFormController({
        initialValue: values({ calendarId: 'first' }),
        calendarOptions: () => [
          {
            id: 'first',
            label: 'First',
            color: '#000000',
            defaultReminders: [{ method: 'popup', minutes: 10 }],
          },
          {
            id: 'second',
            label: 'Second',
            color: '#000000',
            defaultReminders: [{ method: 'popup', minutes: 30 }],
          },
        ],
        guestOptions: () => [],
      });
    });
    expect(controller.reminderMinutes()).toEqual([10]);
    controller.setField('calendarId', 'second');
    expect(controller.reminderMinutes()).toEqual([30]);
    controller.setReminderMinutes([120]);
    controller.setField('calendarId', 'first');
    expect(controller.reminderMinutes()).toEqual([120]);
    expect(controller.submitValues()?.reminders).toEqual({
      useDefault: false,
      overrides: [{ method: 'popup', minutes: 120 }],
    });
  });
});
describe('composer end selection', () => {
  it('preserves invalid end values until the user corrects the range', () => {
    const { controller, when } = createRoot((dispose) => {
      onTestFinished(dispose);
      const controller = createCalendarEventFormController({
        initialValue: {
          ...defaultEditorInitialValues(NOW),
          title: 'Timed event',
          calendarId: 'calendar-1',
          start: '2026-08-25T09:00',
          end: '2026-08-25T10:00',
        },
        calendarOptions: () => [
          { id: 'calendar-1', label: 'Calendar', color: '#000000' },
        ],
        guestOptions: () => [],
      });
      const when = createComposerWhen({
        range: {
          subject: 'event',
          get start() {
            return controller.state().start;
          },
          get end() {
            return controller.state().end;
          },
          get allDay() {
            return controller.state().allDay;
          },
          onStartChange: controller.setStart,
          onEndChange: controller.setEnd,
        },
        setRange: controller.setRange,
        setAllDay: controller.setAllDay,
      });
      return { controller, when };
    });

    when.end('2026-08-25T08:00');
    expect(controller.state().end).toBe('2026-08-25T08:00');
    expect(controller.dateRangeError()).toBeDefined();
    expect(controller.canSave()).toBe(false);

    when.end('2026-08-25T09:00');
    expect(controller.state().end).toBe('2026-08-25T09:00');
    expect(controller.dateRangeError()).toBeDefined();
    expect(controller.canSave()).toBe(false);

    when.chooseDate('end', new Date(2026, 7, 26));
    expect(controller.state().end).toBe('2026-08-26T09:00');
    expect(controller.dateRangeError()).toBeUndefined();
    expect(controller.canSave()).toBe(true);

    when.range('2026-08-25T09:00', '2026-08-25T10:30');
    when.start('2026-08-25T10:00');
    expect(controller.state()).toMatchObject({
      start: '2026-08-25T10:00',
      end: '2026-08-25T11:30',
    });
  });

  it('rolls an off-grid end time typed before the start onto the next day', () => {
    const { controller, when } = createRoot((dispose) => {
      onTestFinished(dispose);
      const controller = createCalendarEventFormController({
        initialValue: {
          ...defaultEditorInitialValues(NOW),
          title: 'Evening event',
          calendarId: 'calendar-1',
          start: '2026-08-25T21:00',
          end: '2026-08-25T21:30',
        },
        calendarOptions: () => [
          { id: 'calendar-1', label: 'Calendar', color: '#000000' },
        ],
        guestOptions: () => [],
      });
      const when = createComposerWhen({
        range: {
          subject: 'event',
          get start() {
            return controller.state().start;
          },
          get end() {
            return controller.state().end;
          },
          get allDay() {
            return controller.state().allDay;
          },
          timeFormat: '12-hour',
          onStartChange: controller.setStart,
          onEndChange: controller.setEnd,
        },
        setRange: controller.setRange,
        setAllDay: controller.setAllDay,
      });
      return { controller, when };
    });

    const offGridBeforeStart = typedTimeOption(
      when.timeOptions('end'),
      '810p',
      '12-hour'
    );
    expect(offGridBeforeStart).toBeDefined();
    if (!offGridBeforeStart) throw new Error('expected parsed end time');
    when.chooseTime('end', offGridBeforeStart);
    expect(controller.state().end).toBe('2026-08-26T20:10');
    expect(controller.dateRangeError()).toBeUndefined();
    expect(controller.canSave()).toBe(true);

    // Even a raw same-day option before the start rolls to the next day.
    when.chooseTime('end', {
      id: '0|20:05',
      value: '20:05',
      label: '8:05pm',
      dayOffset: 0,
    });
    expect(controller.state().end).toBe('2026-08-26T20:05');
    expect(controller.dateRangeError()).toBeUndefined();
    expect(controller.canSave()).toBe(true);

    // An off-grid end time after the start stays on the start's day.
    const offGridAfterStart = typedTimeOption(
      when.timeOptions('end'),
      '910p',
      '12-hour'
    );
    expect(offGridAfterStart).toBeDefined();
    if (!offGridAfterStart) throw new Error('expected parsed end time');
    when.chooseTime('end', offGridAfterStart);
    expect(controller.state().end).toBe('2026-08-25T21:10');
    expect(controller.dateRangeError()).toBeUndefined();
    expect(controller.canSave()).toBe(true);

    // A multi-day span keeps its own end date when an off-grid end time is typed.
    when.range('2026-08-25T21:00', '2026-08-28T15:00');
    when.chooseTime('end', {
      id: '0|16:10',
      value: '16:10',
      label: '4:10pm',
      dayOffset: 0,
    });
    expect(controller.state().end).toBe('2026-08-28T16:10');
    expect(controller.dateRangeError()).toBeUndefined();
    expect(controller.canSave()).toBe(true);
  });
});

describe('eventHasEnded', () => {
  it('treats a finished timed range as past', () => {
    expect(
      eventHasEnded(
        values({ start: '2026-08-25T09:00', end: '2026-08-25T10:00' }),
        NOW
      )
    ).toBe(true);
  });

  it('does not flag a range that is still running', () => {
    expect(
      eventHasEnded(
        values({ start: '2026-08-25T11:30', end: '2026-08-25T12:30' }),
        NOW
      )
    ).toBe(false);
  });

  it('does not flag a range that has not started', () => {
    expect(
      eventHasEnded(
        values({ start: '2026-08-26T09:00', end: '2026-08-26T10:00' }),
        NOW
      )
    ).toBe(false);
  });

  it('keeps an all-day event current until its last day is over', () => {
    const today = values({
      allDay: true,
      start: '2026-08-25',
      end: '2026-08-25',
    });
    expect(eventHasEnded(today, NOW)).toBe(false);
    expect(eventHasEnded({ ...today, end: '2026-08-24' }, NOW)).toBe(true);
  });

  it('reports nothing while the range is unparseable', () => {
    expect(eventHasEnded(values({ start: '', end: '' }), NOW)).toBe(false);
    expect(
      eventHasEnded(values({ allDay: true, start: '', end: '' }), NOW)
    ).toBe(false);
  });
});

describe('buildEventTime', () => {
  it('keeps an all-day regular event date-based', () => {
    expect(
      buildEventTime(
        values({ allDay: true, start: '2026-09-17', end: '2026-09-17' })
      )
    ).toEqual({
      kind: 'allDay',
      startDate: '2026-09-17',
      endDate: '2026-09-18',
    });
  });

  it('encodes an all-day out-of-office event as a full-day timed span', () => {
    const time = buildEventTime(
      values({
        allDay: true,
        start: '2026-09-17',
        end: '2026-09-17',
        eventType: 'out_of_office',
      })
    );
    expect(time?.kind).toBe('timed');
    if (time?.kind !== 'timed') throw new Error('expected a timed range');
    expect(time.startsAt).toBe(localMidnight('2026-09-17'));
    expect(time.endsAt).toBe(localMidnight('2026-09-18'));
    expect(time.timeZone).toBe(
      Intl.DateTimeFormat().resolvedOptions().timeZone
    );
  });

  it('spans every day of a multi-day all-day out-of-office event', () => {
    const time = buildEventTime(
      values({
        allDay: true,
        start: '2026-09-17',
        end: '2026-09-19',
        eventType: 'out_of_office',
      })
    );
    if (time?.kind !== 'timed') throw new Error('expected a timed range');
    expect(time.startsAt).toBe(localMidnight('2026-09-17'));
    expect(time.endsAt).toBe(localMidnight('2026-09-20'));
  });
});
