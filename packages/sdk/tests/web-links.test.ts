import { expect, test } from 'bun:test';
import { CalendarEvent } from '../src/entities/calendar/event';
import { Macro } from '../src/macro';

const macro = new Macro({ token: 'token', webAppUrl: 'https://web.test' });

test('a calendar event links to the calendar focused on it, without a fetch', () => {
  const event = CalendarEvent.byId(macro._client, 'event 1');
  expect(event.webUrl()).toBe(
    'https://web.test/app/calendar/week?s0.calendar.eventId=event+1',
  );
  expect(event.toJSON()).toEqual({
    id: 'event 1',
    url: 'https://web.test/app/calendar/week?s0.calendar.eventId=event+1',
  });
});
