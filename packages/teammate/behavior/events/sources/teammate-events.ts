import { behavior } from '@macro-inc/muppet/core/behavior';
import {
  fileCursor,
  serverEvents,
} from '@macro-inc/muppet/utilities/server-events';
import { instant } from '@macro-inc/muppet/utilities/time';
import type { Macro } from '@macro-inc/sdk';
import type { LoggedEvent } from '@macro-inc/sdk/generated/agent-harness';
import type { Base } from '../../context/index.ts';
import { errorClass } from '../../context/log.ts';

/** The owner of the teammate events' state: the receipt, in its `run` bucket (never committed). */
export const teammateEventsOwner = 'server-events';
const cursorFile = 'cursor.json';
/** The log stream a failed read, ack or receipt write goes to. */
export const teammateEventsLog = 'teammate-events';
const ackSpan = 'teammate.event.ack';

/** What the source uses of the context. */
export type TeammateEventsNeeds = Pick<
  Base,
  'files' | 'join' | 'state' | 'clock' | 'trace' | 'log'
> & {
  readonly macro: () => Promise<{
    readonly me: Pick<Macro['me'], 'teammateEvents' | 'ackTeammateEvents'>;
  }>;
};

/**
 * Where the server's events for this agent come from (`teammateEvents`): its
 * per-agent log in Macro (a message, mail, a person taking control of its
 * computer, credits back), in log order, at least once. The receipt of the
 * last one handled is in `state/run/server-events/cursor.json`.
 */
export const teammateEventsSources = ({
  macro,
  files,
  join,
  state,
  clock,
  trace,
  log,
}: TeammateEventsNeeds) =>
  behavior().source({
    teammateEvents: serverEvents<LoggedEvent>({
      list: async (after, waitSeconds) =>
        (await macro()).me.teammateEvents({ after, waitSeconds }),
      ack: ({ seq, occurredAt }) =>
        trace(ackSpan, async (span) => {
          span.set('teammate.event.seq', seq);
          span.set(
            'teammate.event.lag_ms',
            clock.now().epochMilliseconds -
              instant(occurredAt).epochMilliseconds
          );
          await (await macro()).me.ackTeammateEvents(seq);
        }),
      cursor: fileCursor({
        files,
        file: join(state.run(teammateEventsOwner), cursorFile),
      }),
      clock,
      onError: ({ phase, error }) =>
        void log.event(teammateEventsLog, {
          failed: phase,
          error: errorClass(error),
        }),
    }),
  });
