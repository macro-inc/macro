import { trackCalendarEventCreating } from '@queries/calendar/graphql/mutations';
import { type Accessor, createMemo } from 'solid-js';
import type { CalendarEvent } from '../types';

/**
 * The ids of `events` whose create the server has not answered yet. A move of
 * such an event is refused, as the server has not issued its id, so a grid
 * keeps their chips in place. The set changes only when one of `events`
 * starts or stops being created, so a grid without a new event never draws
 * its chips again for another's create.
 */
export function useCreatingEventIds(
  events: Accessor<readonly Pick<CalendarEvent, 'eventId'>[]>
): Accessor<ReadonlySet<string>> {
  return createMemo<ReadonlySet<string>>(
    () =>
      new Set(
        events()
          .filter((event) => trackCalendarEventCreating(event.eventId))
          .map((event) => event.eventId)
      ),
    new Set<string>(),
    {
      equals: (previous, next) =>
        previous.size === next.size &&
        [...next].every((id) => previous.has(id)),
    }
  );
}
