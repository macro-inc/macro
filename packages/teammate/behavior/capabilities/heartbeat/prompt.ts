import { fill } from '../../prompt/fill.ts';
import repositoryText from './repository.md' with { type: 'text' };
import tickText from './tick.md' with { type: 'text' };

/**
 * What the agent is asked on a heartbeat wake. It names capabilities, not
 * commands, and every path comes in as a variable. It says what the wake is
 * for and what must not happen, not how to sound: that is the owner's to set.
 */
export const tickRequest = ({
  notes,
  repository,
}: {
  /** The agent's notes, in its shared memory. */
  readonly notes: string;
  /** Whether the snapshot has a section about the repository, which gets its recipes. */
  readonly repository: boolean;
}): string =>
  fill(tickText, {
    notes,
    repository: repository ? `${fill(repositoryText)}\n\n` : '',
  });
