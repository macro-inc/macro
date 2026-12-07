import { deepEqual } from '@core/util/compareUtils';
import type { CalendarEvent } from '../types';

/**
 * `next`, with each event equal to the one `previous` held under its id kept
 * as that earlier object, and `previous` itself when nothing changed. A read
 * maps every occurrence anew, so without this one changed event gives every
 * chip in the week a new event to render.
 */
export function keepUnchangedEvents(
  previous: CalendarEvent[],
  next: CalendarEvent[]
): CalendarEvent[] {
  const shown = new Map(previous.map((event) => [event.id, event]));
  const kept = next.map((event) => {
    const before = shown.get(event.id);
    return before && deepEqual(before, event) ? before : event;
  });
  return kept.length === previous.length &&
    kept.every((event, index) => event === previous[index])
    ? previous
    : kept;
}
