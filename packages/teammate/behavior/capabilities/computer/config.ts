/** The computer area's settings: routes, waits and names, in one place. */

/** The harness's routes, through the agent's relay (`context/relay.ts` `brainRoutes`). */
export const eventsRoute = 'brain/computer/events';
export const ackRoute = 'brain/computer/events/ack';

/** How long one pull may wait for an event at the harness (it allows up to 30 s). */
export const waitMs = 25_000;

/** After a failed pull, wait this long, doubling up to `retryMostMs`. */
export const retryFirstMs = 1_000;
export const retryMostMs = 30_000;

/** The log stream every event is recorded in: names and ids, never a note's text. */
export const logStream = 'computer';

/** Spans: one pull round, one event handled. */
export const spans = {
  poll: 'agent.computer.poll',
  event: 'agent.computer.event',
  /** A wake for a hand-back's note, when no task's run was there to tell. */
  wake: 'agent.computer.wake',
  /** The solver telling the other runs it took or gave back the browser. */
  solver: 'agent.computer.solver_note',
} as const;

/** The event a wake started for a computer event carries. */
export const wakeEvent = 'computer';
