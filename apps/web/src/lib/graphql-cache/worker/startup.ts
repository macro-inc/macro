/** Startup budgets are independent of the 10s cache-read deadline. Loading the
 * worker module graph and the WASM binary must not look like a wedged database.
 */
export const COORDINATOR_CONNECT_TIMEOUT_MS = 60_000;
/** For a page that was connected before, whose browser has the script: what is
 * left is a SharedWorker that starts, or one that never does. */
export const COORDINATOR_RECONNECT_TIMEOUT_MS = 10_000;
/** How often a page that waits for an answer looks whether the others found
 * another coordinator. */
export const COORDINATOR_WATCH_INTERVAL_MS = 1_000;
export const LOCK_QUERY_TIMEOUT_MS = 5_000;
export const ENGINE_ASSET_LOAD_TIMEOUT_MS = 5 * 60_000;
/** A hidden tab starting an engine for a queue head still out, before it
 * reaches storage, while another tab could start one. Nothing tells a frozen
 * page from a slow one, so this trades the time a frozen one leaves the lock
 * free against giving up a slow one: well past the 10 s prefetch offer wait
 * and a compile, after which another tab tries. */
export const HIDDEN_SETTLEMENT_STARTUP_TIMEOUT_MS = 30_000;
export const ENGINE_DATABASE_OPEN_TIMEOUT_MS = 20_000;
/** Delays between attempts to take a busy database owner lock. The engine
 * never queues for it: a handoff between owners of one build frees it within
 * milliseconds, and after these ~10s the engine gives up without touching
 * storage, so pages use the network while the coordinator tries again.
 */
export const OWNER_LOCK_RETRY_DELAYS_MS: readonly number[] = [
  25, 50, 100, 200, 400, 800, 1_600, 3_200, 3_200,
];
/** When another build has live tabs, a busy lock is almost certainly theirs.
 * The coordinator asks that build to hand the database over and asks again
 * this often until it answers or the engine's own lock wait ends; builds from
 * before handover never answer, so their holders cost that whole wait. */
export const TAKEOVER_REPLY_TIMEOUT_MS = 1_000;
/** Coordinator backstop for an engine that stops reporting while it waits. */
export const OWNER_LOCK_WAIT_TIMEOUT_MS =
  OWNER_LOCK_RETRY_DELAYS_MS.reduce((total, delay) => total + delay, 0) + 5_000;
/** Lets the coordinator's phase timeout/retry reach a page before its guard fires. */
export const STARTUP_RESPONSE_GRACE_MS = 5_000;
/** Safari can briefly reuse a failed SharedWorker startup after its creator
 * leaves during download. Let that entry retire before consuming another try. */
export const COORDINATOR_CONNECT_RETRY_DELAYS_MS: readonly number[] = [
  100, 200,
];
export const COORDINATOR_CONNECT_ATTEMPTS =
  COORDINATOR_CONNECT_RETRY_DELAYS_MS.length + 1;
/** How long a coordinator connection must last before its restarts count
 * afresh, as a restarted cache must stay up in the page's own recovery. */
export const COORDINATOR_HEALTHY_MS = 60_000;
/** The longest a page waits to reconnect to a coordinator that keeps
 * restarting: the page's own cache recovery backs off as far. */
export const COORDINATOR_RESTART_MAX_DELAY_MS = 30_000;

/**
 * How long a page waits to reconnect after the `restarts`th coordinator
 * restart since a connection last lasted `COORDINATOR_HEALTHY_MS`. The first
 * reconnects at once; each repeat waits twice as long, from a second up to
 * `COORDINATOR_RESTART_MAX_DELAY_MS`.
 */
export function coordinatorRestartDelayMs(restarts: number): number {
  if (restarts <= 1) return 0;
  return Math.min(
    COORDINATOR_RESTART_MAX_DELAY_MS,
    1_000 * 2 ** (restarts - 2)
  );
}
