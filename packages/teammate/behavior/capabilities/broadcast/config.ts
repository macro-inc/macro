/** The broadcast area's settings: routes, waits, files and names, in one place. */

/**
 * The harness's routes under its brain address (`Base.brain`), called from
 * the agent's own process only: a script never reaches them.
 */
export const pullRoute = 'broadcasts/pull';
export const ackRoute = 'broadcasts/ack';

/** The most ids one acknowledgement takes. */
export const ackBatch = 100;

/** How long one pull may wait at the harness for a broadcast (it allows up to 25 s). */
export const waitMs = 25_000;

/** After a failed pull, wait this long, doubling up to `retryMostMs`. */
export const retryFirstMs = 1_000;
export const retryMostMs = 30_000;

/** The owner of the area's run state, and its one file: the fence and the stop. */
export const stateOwner = 'broadcast';
export const stateFile = 'state.json';

/**
 * How many times a notice's wake may fail (for any reason but a stop)
 * before it is dropped: each failure keeps it pending for the next boot or
 * resume, so a provider outage loses nothing, and one that can never run
 * isn't retried forever.
 */
export const noticeAttempts = 3;

/** The log stream every broadcast is recorded in: ids, kinds and seqs, never the text. */
export const logStream = 'broadcast';

/** Spans: one pull round, the standing it reported changing, one broadcast handled, one notice's wake. */
export const spans = {
  poll: 'agent.broadcast.poll',
  standing: 'agent.broadcast.standing',
  handle: 'agent.broadcast.handle',
  wake: 'agent.broadcast.wake',
} as const;

/**
 * The event a notice's wake carries, and the name of the one source that
 * produces it (the broadcast context's channel, fed only from Macro's own
 * broadcast stream). The event alone marks a wake as Macro's, so no other
 * source may take this name; muppet refuses a second source under a name.
 * The verified-sender PR (#12615) exports the same constant from
 * `behavior/agent/origin.ts`; it moves there when that lands.
 */
export const macroNoticeEvent = 'macroNotices';
