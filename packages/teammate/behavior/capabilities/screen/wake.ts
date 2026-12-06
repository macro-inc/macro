import { fill } from '../../prompt/fill.ts';
import type { ControlEvent } from './control.ts';
import askedText from './returned-asked.md' with { type: 'text' };
import carryOnText from './returned-carry-on.md' with { type: 'text' };
import nothingText from './returned-nothing.md' with { type: 'text' };
import refusedText from './returned-refused.md' with { type: 'text' };
import returnedWakeText from './returned-wake.md' with { type: 'text' };

/** Who drove, as the wake names them. */
const someone = 'The person who took over';

/** What the hand-back's wake says about the drive, besides who drove. */
export type Returned = {
  /** A desktop or browser step of the agent's was refused while they drove. */
  readonly refused: boolean;
  /** The agent had asked for the take-over (a human check it couldn't clear). */
  readonly asked: boolean;
};

/**
 * The request every hand-back wakes the agent with: control is back, whether
 * its steps were refused while a person drove, and whether it had asked for
 * the take-over. It may well have nothing to do.
 */
export const returnedWake = (
  event: Extract<ControlEvent, { kind: 'controlReturned' }>,
  returned: Returned
): string =>
  fill(returnedWakeText, {
    driver: event.driver.name ?? someone,
    asked: returned.asked ? ` ${fill(askedText)}` : '',
    refused: returned.refused ? ` ${fill(refusedText)}` : '',
    note:
      event.note === undefined || event.note.trim() === ''
        ? ''
        : `\n\nThey left a note: ${event.note.trim()}`,
    next: fill(returned.refused || returned.asked ? carryOnText : nothingText),
  });
