import { fireAndForget } from '@core/util/fireAndForget';
import { type Accessor, createEffect, on, onCleanup } from 'solid-js';
import type { ComposerOpenRequest } from '../core/composer-session';
import type { CalendarEvent } from '../types';
import type { CalendarComposerSession } from './create-calendar-composer-session';

export type PinnedCalendarOccurrence = Pick<
  CalendarEvent,
  'eventId' | 'occurrenceKey'
>;

const matchesOccurrence = (
  event: PinnedCalendarOccurrence | undefined,
  pinned: PinnedCalendarOccurrence | undefined
) =>
  Boolean(
    event &&
      pinned &&
      event.eventId === pinned.eventId &&
      event.occurrenceKey === pinned.occurrenceKey
  );

/** Cards and editors share one sidebar slot and the editor's discard guard. */
export function createCalendarPanelState(options: {
  event: Accessor<CalendarEvent | undefined>;
  sessions: CalendarComposerSession;
  open: (request: ComposerOpenRequest) => Promise<number | undefined>;
  pinnedOccurrence: Accessor<PinnedCalendarOccurrence | undefined>;
  setPinnedOccurrence: (
    occurrence: PinnedCalendarOccurrence | undefined
  ) => void;
  invalidatedOccurrence: Accessor<PinnedCalendarOccurrence | undefined>;
}) {
  // A restored pin waits for its occurrence; after it matches, live selection follows normally.
  let followingSelection = false;
  let disposed = false;
  let pinRequest = 0;
  onCleanup(() => {
    disposed = true;
  });
  createEffect(
    on(options.event, (event) => {
      if (!event) return;
      if (followingSelection) {
        options.setPinnedOccurrence({
          eventId: event.eventId,
          occurrenceKey: event.occurrenceKey,
        });
      } else if (matchesOccurrence(event, options.pinnedOccurrence())) {
        followingSelection = true;
      }
    })
  );
  createEffect(
    on(
      options.invalidatedOccurrence,
      (invalidated) => {
        if (!matchesOccurrence(invalidated, options.pinnedOccurrence())) return;
        pinRequest++;
        followingSelection = false;
        options.setPinnedOccurrence(undefined);
      },
      { defer: true }
    )
  );
  const cardPinned = () =>
    matchesOccurrence(options.event(), options.pinnedOccurrence());

  const pinCard = async () => {
    const request = ++pinRequest;
    const event = options.event();
    if (!event || disposed) return false;
    const session = options.sessions.state.session;
    if (session && !(await options.sessions.close(session.key))) return false;
    // A discard dialog can outlive the card that requested the sidebar.
    if (
      disposed ||
      request !== pinRequest ||
      options.event()?.id !== event.id ||
      options.sessions.state.session
    )
      return false;
    followingSelection = true;
    options.setPinnedOccurrence({
      eventId: event.eventId,
      occurrenceKey: event.occurrenceKey,
    });
    return true;
  };
  const setCardPinned = (pinned: boolean) => {
    if (!pinned) {
      pinRequest++;
      followingSelection = false;
      options.setPinnedOccurrence(undefined);
    } else fireAndForget(pinCard(), 'calendar-pin-event-card');
  };
  const open = async (request: ComposerOpenRequest) => {
    const pinAfterOpen = cardPinned() && Boolean(request.event);
    const requestVersion = pinRequest;
    const key = await options.open(request);
    if (
      key !== undefined &&
      pinAfterOpen &&
      !disposed &&
      pinRequest === requestVersion
    ) {
      options.sessions.setPinned(key, true);
      followingSelection = false;
      options.setPinnedOccurrence(undefined);
    }
    return key;
  };
  return { cardPinned, setCardPinned, leftPanelPinned: cardPinned, open };
}
