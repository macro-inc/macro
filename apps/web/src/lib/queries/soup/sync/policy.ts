/**
 * How the streamed sync reads a host's answers and sizes its streams: which
 * HTTP statuses mean wait, retry or page instead, and how many pages each
 * second-pass stream asks for.
 */
import type {
  SyncFailure,
  SyncHost,
  SyncRunResult,
} from '@graphql-cache/sync-protocol';

/**
 * Statuses that tell this client to wait, not that the stream failed: the
 * user already has a stream open (409), or the server holds its most open
 * streams or asks for fewer requests (503, 429).
 */
const SYNC_BUSY_STATUSES: readonly number[] = [409, 429, 503];

export const isServerBusy = (failure: SyncFailure): boolean =>
  failure.kind === 'http' && SYNC_BUSY_STATUSES.includes(failure.status);

/**
 * Client errors this client may outlast: an expired session (401: the cookie
 * is refreshed before the next attempt, `start-stream.ts`), a request the
 * server or a proxy timed out (408), and a busy server
 * (`SYNC_BUSY_STATUSES`).
 */
const SYNC_TRANSIENT_CLIENT_STATUSES: readonly number[] = [
  401,
  408,
  ...SYNC_BUSY_STATUSES,
];

/**
 * Whether this client cannot stream however often it asks: any other 4xx. The
 * server does not speak its sync protocol (426: the cache engine is older
 * than the oldest the server supports, or newer than the newest), has no
 * stream endpoint (404, 405, 410: not deployed, or rolled back), or rejects
 * the request itself (400, and whatever a proxy in front of it refuses).
 */
const isRefused = (status: number): boolean =>
  status >= 400 &&
  status < 500 &&
  !SYNC_TRANSIENT_CLIENT_STATUSES.includes(status);

/** Why a sync pages instead of streaming, until the next sync starts. */
export type SyncFallback =
  /** The host cannot stream (an older native build, a retired host). */
  | { fallback: 'host_unsupported' }
  /** The server refused the stream with `status` (`isRefused`). */
  | { fallback: 'server_refused'; status: number }
  /** The sync stopped after its retries this many times in a row. */
  | { fallback: 'repeated_stops' }
  /** The server stayed busy longer than the sync waits. */
  | { fallback: 'busy_too_long' };

/**
 * A host that cannot stream, or a server that refuses this client's stream,
 * leaves it unable to stream however often it asks: the paged backfill takes
 * over instead of retrying. Network errors, 5xx, 401, 408 and a busy server
 * (`isServerBusy`) stay failures the sync retries.
 */
export function fallbackFor(failure: SyncFailure): SyncFallback | undefined {
  if (failure.kind === 'unsupported') return { fallback: 'host_unsupported' };
  if (failure.kind === 'http' && isRefused(failure.status))
    return { fallback: 'server_refused', status: failure.status };
  return undefined;
}

/**
 * Second-pass streams are sized by time and bytes, not a fixed page count:
 * pages range from 5 email threads to 500 documents, so 20 pages took 0.3 s
 * or 7 s. Each stream asks for as many pages as the previous one's rate says
 * fit `targetMs` and `maxBytes` (decoded response bytes), within
 * `minPages`..`maxPages`, and is stopped at `stopAfterMs` whatever it asked
 * for. Every page is still one write at hydration priority, so foreground
 * reads go first during a stream; the pause between streams leaves the
 * network and the cache idle for a moment.
 */
export const SECOND_PASS_STREAM = {
  targetMs: 15_000,
  maxBytes: 32 * 1024 * 1024,
  minPages: 10,
  maxPages: 2_000,
  stopAfterMs: 30_000,
  pauseMs: 2_000,
} as const;

/** Pages the first second-pass stream asks for (no rate known yet). */
const SECOND_PASS_MAX_PAGES = 20;

/**
 * Pages the next second-pass stream asks for, from the previous stream's
 * pages, duration and bytes; `undefined` (no stream yet) or a stream stopped
 * at `stopAfterMs` (`stopped`) halves the previous size.
 */
export function nextSecondPassPages(
  previous: { pages: number; result?: SyncRunResult } | undefined
): number {
  const { minPages, maxPages, targetMs, maxBytes } = SECOND_PASS_STREAM;
  if (!previous) return SECOND_PASS_MAX_PAGES;
  const clamp = (pages: number) =>
    Math.min(maxPages, Math.max(minPages, Math.floor(pages)));
  const { result } = previous;
  if (!result) return clamp(previous.pages / 2);
  const pages = result.lanes.reduce((sum, lane) => sum + lane.pages, 0);
  if (pages === 0 || result.durationMs <= 0) return clamp(previous.pages);
  const byTime = (pages / result.durationMs) * targetMs;
  const byBytes =
    result.bytes > 0 ? (pages / result.bytes) * maxBytes : Infinity;
  return clamp(Math.min(byTime, byBytes));
}

/** Hosts built before the sync capability lack these methods. */
export function isSyncHost<H extends object>(host: H): host is H & SyncHost {
  return (
    'syncStart' in host &&
    typeof host.syncStart === 'function' &&
    'syncStop' in host &&
    typeof host.syncStop === 'function' &&
    'syncState' in host &&
    typeof host.syncState === 'function'
  );
}
