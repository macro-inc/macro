import type {
  CalendarFocusOccurrence,
  CalendarFocusTarget,
} from '@app/features/calendar-view/calendar-focus-target';
import type {
  TeamCalendarReset,
  TeamOutOfOfficeAnswer,
} from '@queries/calendar/team-cache';
import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import type { CalendarEvent } from '../types';
import { createTeamCardReopen } from './create-team-card-reopen';

const TRIP = {
  id: '["trip","single"]',
  eventId: 'trip',
  occurrenceKey: 'single',
  title: 'Olive Open: Hiking trip',
  allDay: true,
  start: '2030-01-03',
  end: '2030-01-05',
  calendar: { id: 'team-ooo:olive', name: 'Olive Open', color: '#888888' },
} as CalendarEvent;
const RANGE = {
  start: '2029-10-08T00:00:00.000Z',
  end: '2030-01-06T00:00:00.000Z',
  startDate: '2029-10-08',
  endDate: '2030-01-06',
};
const listed = (
  occurrences: { eventId: string; occurrenceKey: string }[],
  whileHidden = false
): TeamOutOfOfficeAnswer => ({
  range: RANGE,
  items: occurrences.map(({ eventId, occurrenceKey }) => ({
    eventId,
    occurrenceKey,
    ownerId: 'macro|olive@example.com',
    time: { kind: 'allDay', startDate: TRIP.start, endDate: TRIP.end },
  })),
  whileHidden,
});
const WITH_TRIP = listed([{ eventId: 'trip', occurrenceKey: 'single' }]);

/** One calendar with a teammate's card open, over team data the test drives. */
function openTeammateCard() {
  let reset: ((reset: TeamCalendarReset) => void) | undefined;
  let answer: ((answer: TeamOutOfOfficeAnswer) => void) | undefined;
  const requests: CalendarFocusOccurrence[] = [];
  const [pending, setPending] = createSignal<CalendarFocusTarget>();
  const [selected, setSelected] = createSignal<CalendarEvent | undefined>(TRIP);
  const { cards, dispose } = createRoot((dispose) => ({
    dispose,
    cards: createTeamCardReopen({
      selected,
      close: () => setSelected(undefined),
      focus: {
        pendingTarget: pending,
        focusOccurrence: (occurrence) => requests.push(occurrence),
        cancelOccurrence: () => setPending(undefined),
      },
      sources: {
        subscribeToReset: (listener) => {
          reset = listener;
          return () => {};
        },
        subscribeToAnswers: (listener) => {
          answer = listener;
          return () => {};
        },
      },
    }),
  }));
  return {
    cards,
    dispose,
    requests,
    selected,
    setPending,
    reset: (expired: boolean) => reset?.({ expired }),
    answer: (next: TeamOutOfOfficeAnswer) => answer?.(next),
  };
}

describe('a teammate card closed by a team data reset', () => {
  it('asks to reopen in place once a visible answer lists it again', () => {
    const calendar = openTeammateCard();
    calendar.reset(true);
    expect(calendar.selected()).toBeUndefined();

    calendar.answer(WITH_TRIP);
    calendar.answer(WITH_TRIP);
    expect(calendar.requests).toEqual([
      {
        eventId: 'trip',
        occurrenceKey: 'single',
        date: new Date(2030, 0, 3),
        inPlace: true,
      },
    ]);
    calendar.dispose();
  });

  // A sync can refresh the list in a background tab; the card waits for the
  // person to come back rather than spending the reopen where nobody sees it.
  it('waits through answers that land while the page is hidden', () => {
    const calendar = openTeammateCard();
    calendar.reset(true);
    calendar.answer(listed([], true));
    calendar.answer(
      listed([{ eventId: 'trip', occurrenceKey: 'single' }], true)
    );
    expect(calendar.requests).toEqual([]);

    calendar.answer(WITH_TRIP);
    expect(calendar.requests).toHaveLength(1);
    calendar.dispose();
  });

  it('stays closed when its dates come back without it, even if it returns later', () => {
    const calendar = openTeammateCard();
    calendar.reset(true);
    calendar.answer(listed([]));
    calendar.answer(WITH_TRIP);
    expect(calendar.requests).toEqual([]);
    calendar.dispose();
  });

  it('stays closed after a reset that is not the lease running out', () => {
    const calendar = openTeammateCard();
    calendar.reset(false);
    expect(calendar.selected()).toBeUndefined();
    calendar.answer(WITH_TRIP);
    expect(calendar.requests).toEqual([]);
    calendar.dispose();
  });

  it('forgets the card once the person opens or closes something', () => {
    const calendar = openTeammateCard();
    calendar.reset(true);
    calendar.cards.forget();
    calendar.answer(WITH_TRIP);
    expect(calendar.requests).toEqual([]);
    calendar.dispose();
  });

  // An Upcoming row the overlay draws, or a link, opens through a request; the
  // person's request wins, and the card is not reopened behind it later.
  it('forgets the card when something else asked to be shown first', () => {
    const calendar = openTeammateCard();
    calendar.reset(true);
    calendar.setPending({
      eventId: 'other',
      occurrenceKey: 'single',
      date: new Date(2030, 0, 4),
      requestId: -1,
      requestedAt: 0,
    });
    calendar.answer(WITH_TRIP);
    calendar.setPending(undefined);
    calendar.answer(WITH_TRIP);
    expect(calendar.requests).toEqual([]);
    calendar.dispose();
  });
});
