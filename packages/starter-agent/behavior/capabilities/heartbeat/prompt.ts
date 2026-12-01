import { fill } from '../../prompt/fill.ts';
import tickText from './tick.md' with { type: 'text' };

/**
 * What the agent is asked on a heartbeat wake. It names capabilities, not
 * commands, and every path comes in as a variable. It says what the wake is
 * for and what must not happen, not how to sound: that is the owner's to set.
 */
export const tickRequest = ({
  notes,
}: {
  /** The agent's notes, in its shared memory. */
  readonly notes: string;
}): string => fill(tickText, { notes });
