import type {
  CalendarFocusOccurrence,
  CalendarFocusTarget,
} from '@app/features/calendar-view/calendar-focus-target';
import { parseLocalDate } from '@core/util/local-date';
import type {
  TeamCalendarReset,
  TeamOutOfOfficeAnswer,
} from '@queries/calendar/team-cache';
import { type Accessor, onCleanup } from 'solid-js';
import { teamCardAfterAnswer } from '../core/team-card-reopen';
import type { CalendarEvent } from '../types';

const isTeamCard = (event: CalendarEvent) =>
  event.teamProjection !== undefined ||
  event.calendar.id.startsWith('team-ooo:');

/** Where team calendar data tells a calendar it reset or answered again. */
export interface TeamCardSources {
  subscribeToReset: (onReset: (reset: TeamCalendarReset) => void) => () => void;
  subscribeToAnswers: (
    onAnswer: (answer: TeamOutOfOfficeAnswer) => void
  ) => () => void;
}

/**
 * Closes a teammate's card when team data resets. One the data lease closed,
 * because no refresh renewed it in time (the page was hidden), reopens where
 * the calendar draws it once an answer after the page is visible again lists
 * its occurrence. Opening or closing anything else, or asking the calendar to
 * show something, forgets it.
 */
export function createTeamCardReopen(options: {
  selected: Accessor<CalendarEvent | undefined>;
  close: () => void;
  focus: {
    pendingTarget: () => CalendarFocusTarget | undefined;
    focusOccurrence: (
      occurrence: CalendarFocusOccurrence,
      onTimeout: () => void
    ) => void;
    cancelOccurrence: () => void;
  };
  sources: TeamCardSources;
}) {
  let closedByLease:
    | { event: CalendarEvent; occurrence: CalendarFocusOccurrence }
    | undefined;
  // A revoked OOO agenda entry can lie outside every mounted viewport.
  // Close detached selections synchronously when authorization resets data.
  onCleanup(
    options.sources.subscribeToReset(({ expired }) => {
      options.focus.cancelOccurrence();
      // Only the lease's own resets may reopen: a failure, a pause or a
      // change of access keeps the card closed.
      if (!expired) closedByLease = undefined;
      const selected = options.selected();
      if (!selected || !isTeamCard(selected)) return;
      const date = expired
        ? selected.allDay
          ? parseLocalDate(selected.start)
          : new Date(selected.start)
        : undefined;
      if (date)
        closedByLease = {
          event: selected,
          occurrence: {
            eventId: selected.eventId,
            occurrenceKey: selected.occurrenceKey,
            date,
            inPlace: true,
          },
        };
      options.close();
    })
  );
  onCleanup(
    options.sources.subscribeToAnswers((answer) => {
      const closed = closedByLease;
      // A sync can refresh the list while the page is still hidden; the card
      // waits for the person to come back.
      if (!closed || answer.whileHidden) return;
      // The person, or a link, asked the calendar to show something else.
      if (options.focus.pendingTarget()) {
        closedByLease = undefined;
        return;
      }
      const next = teamCardAfterAnswer(closed.event, answer);
      if (next === 'wait') return;
      closedByLease = undefined;
      // Opens on the chip or row the page on screen draws for it, as a
      // sidebar row's click does; nothing opens if no surface shows it.
      if (next === 'reopen')
        options.focus.focusOccurrence(closed.occurrence, () => {});
    })
  );
  return {
    /** The person opened or closed something themselves. */
    forget: () => {
      closedByLease = undefined;
    },
  };
}
