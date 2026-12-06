/** The credentials area's settings: names, limits and timings, in one place. */

/** The owner of the area's state: the listeners it keeps across restarts. */
export const owner = 'credentials';

/** The listeners the agent declared, in its memory: they hold no value, and outlive a restart. */
export const listenersFile = 'listeners.json';

/** How many times each listener woke the agent today (UTC), in the run bucket: per computer, never committed. */
export const wakeCountsFile = 'wake-counts.json';

/** The log stream every credential use is recorded in: opaque ids and outcomes, never a value, URL or name. */
export const logStream = 'credentials';

/** The name the agent's process serves this area under (`/local/credentials`). */
export const routeName = 'credentials';

/** How long a fetched value is kept in the agent's memory at most. */
export const cacheMs = 60_000;

/** A request's limits: how long it may take, and how much of its answer comes back. */
export const request = { timeoutMs: 30_000, mostBodyBytes: 1_048_576 };

/**
 * Listeners. These are defaults Wolf can change: at most `most` per agent, and
 * at most `wakesPerDay` wakes from each one per day (UTC); past that its
 * messages are still acked, but no longer wake the agent.
 */
export const listeners = { most: 3, wakesPerDay: 200 };

/** A dead listener's socket is opened again after this long, doubling up to `mostMs`. */
export const backoff = { firstMs: 1_000, mostMs: 60_000 };

/** A listener's socket that stayed up this long starts its backoff over. */
export const healthyMs = 60_000;

/** The most of one message a wake shows. */
export const summaryChars = 1_000;
