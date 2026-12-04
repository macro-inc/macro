import type { CalendarFocusOccurrence } from '@app/features/calendar-view/calendar-focus-target';
import { parseLocalDate } from '@core/util/local-date';
import {
  subscribeToTeamCalendarReset,
  subscribeToTeamOutOfOfficeAnswers,
} from '@queries/calendar/team-cache';
import { type Accessor, onCleanup } from 'solid-js';
import { teamCardAfterAnswer } from '../core/team-card-reopen';
import type { CalendarEvent } from '../types';

const isTeamCard = (event: CalendarEvent) =>
  event.teamProjection !== undefined ||
  event.calendar.id.startsWith('team-ooo:');

/**
 * The day to open a closed card on: the grid day its chip was drawn in, so a
 * long absence reopens on the page the person was looking at, else its start.
 */
function reopenDate(event: CalendarEvent, anchor: HTMLElement | undefined) {
  const day = anchor?.closest<HTMLElement>('[data-date]')?.dataset.date;
  const drawnOn = day ? parseLocalDate(day) : undefined;
  if (drawnOn) return drawnOn;
  return event.allDay ? parseLocalDate(event.start) : new Date(event.start);
}

/**
 * Closes a teammate's card when team data resets. One the data lease closed,
 * because no refresh renewed it in time (the page was hidden), reopens once a
 * refreshed answer lists its occurrence again, where it shows. Opening or
 * closing anything else forgets it.
 */
export function createTeamCardReopen(options: {
  selected: Accessor<CalendarEvent | undefined>;
  anchor: Accessor<HTMLElement | undefined>;
  close: () => void;
  focus: {
    focusOccurrence: (
      occurrence: CalendarFocusOccurrence,
      onTimeout: () => void
    ) => void;
    cancelOccurrence: () => void;
  };
}) {
  let closedByLease:
    | { event: CalendarEvent; occurrence: CalendarFocusOccurrence }
    | undefined;
  // A revoked OOO agenda entry can lie outside every mounted viewport.
  // Close detached selections synchronously when authorization resets data.
  onCleanup(
    subscribeToTeamCalendarReset(({ expired }) => {
      options.focus.cancelOccurrence();
      // Only the lease's own resets may reopen: a failure, a pause or a
      // change of access keeps the card closed.
      if (!expired) closedByLease = undefined;
      const selected = options.selected();
      if (!selected || !isTeamCard(selected)) return;
      const date = expired ? reopenDate(selected, options.anchor()) : undefined;
      if (date)
        closedByLease = {
          event: selected,
          occurrence: {
            eventId: selected.eventId,
            occurrenceKey: selected.occurrenceKey,
            date,
          },
        };
      options.close();
    })
  );
  onCleanup(
    subscribeToTeamOutOfOfficeAnswers((answer) => {
      const closed = closedByLease;
      if (!closed) return;
      const next = teamCardAfterAnswer(closed.event, answer);
      if (next === 'wait') return;
      closedByLease = undefined;
      // Opens on the chip or row the page draws for it, as a sidebar row's
      // click does; nothing opens if no surface shows it.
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
