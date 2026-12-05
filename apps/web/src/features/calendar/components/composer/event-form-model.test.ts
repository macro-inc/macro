import { describe, expect, it } from 'vitest';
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
