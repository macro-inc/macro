/** The broadcast area's settings: routes, waits, files and names, in one place. */

/** The harness's routes, through the agent's relay (`context/relay.ts` `brainRoutes`). */
export const pullRoute = 'brain/broadcasts/pull';
export const ackRoute = 'brain/broadcasts/ack';

/** How long one pull may wait at the harness for a broadcast (it allows up to 25 s). */
export const waitMs = 25_000;

/** After a failed pull, wait this long, doubling up to `retryMostMs`. */
export const retryFirstMs = 1_000;
export const retryMostMs = 30_000;

/** The owner of the area's run state, and its one file: the fence and the stop. */
export const stateOwner = 'broadcast';
export const stateFile = 'state.json';

/** The log stream every broadcast is recorded in: ids, kinds and seqs, never the text. */
export const logStream = 'broadcast';

/** Spans: one pull round, one broadcast handled, one notice's wake. */
export const spans = {
  poll: 'agent.broadcast.poll',
  handle: 'agent.broadcast.handle',
  wake: 'agent.broadcast.wake',
} as const;

/** The event a notice's wake carries: the source the handler pushes notices to. */
export const wakeEvent = 'macro.broadcast';
