import { mapCalendarOccurrence } from '@queries/calendar/graphql/map';
import { describe, expect, it } from 'vitest';
import { organizedEvent } from './calendar-routes';
import {
  calendarOccurrencesAnswer,
  isCalendarOccurrencesRead,
} from './graphql-occurrences';

const fixture = () =>
  organizedEvent({
    id: 'event-1',
    title: 'Planning',
    startsAt: '2030-03-10T15:00:00Z',
    endsAt: '2030-03-10T16:00:00Z',
  });

const answered = (item: ReturnType<typeof fixture>) => {
  const [node] = calendarOccurrencesAnswer([item]).data.user.calendarOccurrences
    .nodes;
  if (!node) throw new Error('no occurrence answered');
  return mapCalendarOccurrence(node).event;
};

describe('calendarOccurrencesAnswer', () => {
  it('keeps a snapshot the fixture gives no calendar without one', () => {
    const item = fixture();
    item.event.calendarId = null;
    item.event.isSnapshot = true;
    expect(answered(item)).toMatchObject({
      calendarId: null,
      isSnapshot: true,
    });
  });

  it('puts an event the fixture leaves the calendar out of on the viewer’s calendar', () => {
    const item = fixture();
    delete item.event.calendarId;
    expect(answered(item).calendarId).toBe('calendar-1');
  });
});

const post = (body: object) => ({
  method: () => 'POST',
  postData: () => JSON.stringify(body),
});

describe('isCalendarOccurrencesRead', () => {
  it('matches the operation by name, or a document of it sent without one', () => {
    expect(
      isCalendarOccurrencesRead(
        post({ operationName: 'CalendarOccurrences', query: '' })
      )
    ).toBe(true);
    expect(
      isCalendarOccurrencesRead(
        post({ query: 'query CalendarOccurrences { user { id } }' })
      )
    ).toBe(true);
  });

  it('leaves another operation a document holds beside it to other routes', () => {
    expect(
      isCalendarOccurrencesRead(
        post({
          operationName: 'Soup',
          query:
            'query CalendarOccurrences { user { id } } query Soup { user { id } }',
        })
      )
    ).toBe(false);
  });
});
