import { describe, expect, it } from 'vitest';
import { teamCardAfterAnswer } from './team-card-reopen';

// Two adjacent request windows; the boundary is midnight UTC on Jan 6.
const FIRST = {
  start: '2029-10-08T00:00:00.000Z',
  end: '2030-01-06T00:00:00.000Z',
  startDate: '2029-10-08',
  endDate: '2030-01-06',
};
const SECOND = {
  start: '2030-01-06T00:00:00.000Z',
  end: '2030-04-07T00:00:00.000Z',
  startDate: '2030-01-06',
  endDate: '2030-04-07',
};
const TRIP = {
  eventId: 'trip',
  occurrenceKey: 'single',
  allDay: true,
  start: '2030-01-03',
  end: '2030-01-05',
};
const SICK_AFTERNOON = {
  eventId: 'sick',
  occurrenceKey: '2030-01-07',
  allDay: false,
  start: '2030-01-07T13:00:00.000Z',
  end: '2030-01-07T17:00:00.000Z',
};
const listing = (
  ...occurrences: { eventId: string; occurrenceKey: string }[]
) =>
  occurrences.map(({ eventId, occurrenceKey }) => ({ eventId, occurrenceKey }));

describe('a teammate card the data lease closed, after a refreshed answer', () => {
  it('reopens when the answer lists its occurrence again', () => {
    expect(
      teamCardAfterAnswer(TRIP, { range: FIRST, items: listing(TRIP) })
    ).toBe('reopen');
  });

  it('stays closed when an answer for its dates leaves it out', () => {
    expect(teamCardAfterAnswer(TRIP, { range: FIRST, items: [] })).toBe(
      'stay-closed'
    );
    expect(
      teamCardAfterAnswer(SICK_AFTERNOON, { range: SECOND, items: [] })
    ).toBe('stay-closed');
  });

  // An answer for other dates, which lands first as often as not, says
  // nothing about this absence; it must not drop the reopen.
  it('waits through an answer for other dates', () => {
    expect(teamCardAfterAnswer(TRIP, { range: SECOND, items: [] })).toBe(
      'wait'
    );
    expect(
      teamCardAfterAnswer(SICK_AFTERNOON, {
        range: FIRST,
        items: listing({ eventId: 'trip', occurrenceKey: 'single' }),
      })
    ).toBe('wait');
  });
});
