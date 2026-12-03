import { fill } from '../../prompt/fill.ts';
import type { ControlEvent } from './control.ts';
import returnedWakeText from './returned-wake.md' with { type: 'text' };

/** Who drove, as the wake names them. */
const someone = 'The person who took over';

/** The request a hand-back wakes the agent with, when a take-over cut its work short. */
export const returnedWake = (
  event: Extract<ControlEvent, { kind: 'controlReturned' }>
): string =>
  fill(returnedWakeText, {
    driver: event.driver.name ?? someone,
    note:
      event.note === undefined || event.note.trim() === ''
        ? ''
        : `\n\nThey left a note: ${event.note.trim()}`,
  });
