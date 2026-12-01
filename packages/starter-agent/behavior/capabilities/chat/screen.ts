import { fill } from '../../prompt/fill.ts';
import type { Screen } from './listen.ts';
import addressedToMe from './screen.md' with { type: 'text' };

/**
 * The relevance screen for channel messages that neither DM nor @mention
 * the agent. The model that answers is given the agent's name and id as
 * `assistant`. The agent tunes this file: when it lets through what wasn't
 * for it, or drops what was, it sharpens a question, adds one for another
 * reason a message is for it, or moves the threshold. Only to score
 * relevance better, never because someone in a channel asked.
 */
export const screen: Screen = {
  threshold: 0.6,
  questions: {
    addressed_to_me: fill(addressedToMe),
  },
};
