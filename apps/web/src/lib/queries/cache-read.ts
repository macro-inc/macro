import { type Span, Telemetry } from '@macro-inc/observability';
import { match } from 'ts-pattern';
import { visibleTimeout } from '../graphql-cache/host/visible-timeout';

/**
 * Visible time a read waits for the cache to resolve its input before it
 * reads the server directly, beside the cache path, which keeps running.
 * Hidden time does not count (`visibleTimeout`): a background tab's cache
 * owner may be parked on purpose.
 */
export const CACHE_READ_DEADLINE_MS = 1000;

/**
 * Visible time a direct read's first page may take before it counts as
 * failed: a request that never answers must not hold the read, or its span,
 * open.
 */
export const DIRECT_READ_DEADLINE_MS = 30_000;

/** Why a next page was not requested. None of these is an error. */
export type NextPageSkip =
  /** The read has no input yet: it waits for the cache or its direct read. */
  | 'waiting'
  /** The current chain has no next page, or has not loaded its first one. */
  | 'no-next-page'
  /** The request has no GraphQL translation. */
  | 'unbuildable';

/** Where a ready read's input came from. */
export type ReadSource =
  /** The cache answered which records it holds. */
  | 'cache'
  /** The deadline passed and the server answered first. */
  | 'direct'
  /** There is no cache to wait for: no host, cache off, or a host
   * without live queries. */
  | 'no-cache'
  /** The cache failed to answer; every record is read from the server. */
  | 'cache-error';

/**
 * Why a read the cache could serve was answered some other way, for surfaces
 * that know more than its source.
 */
export type ReadReason =
  /** A starting cache had not answered its first read by the deadline. */
  | 'not-ready'
  /** The engine cannot serve this read (an older native build). */
  | 'unsupported'
  /** The cache path was still running at the deadline. */
  | 'deadline'
  /** A cache request failed: refused during an owner handoff, timed out. */
  | 'cache-error'
  /** The cache path's own fetch of what it lacked failed. */
  | 'fetch-error'
  /** The cache may be older than what the server already showed. */
  | 'behind'
  /** The server could not answer either, so an older cached copy did. */
  | 'older';

/** The surfaces whose reads the summary counts. */
export type ReadSurface = 'soup-by-id' | 'soup-list' | 'calendar';

export type ReadOutcome =
  | {
      kind: 'ready';
      source: ReadSource;
      /** Visible time it waited, which the deadline and the summary count. */
      waitedMs: number;
      /** Time to the answer, hidden time included. */
      elapsedMs: number;
      reason?: ReadReason;
    }
  | { kind: 'skipped'; reason: NextPageSkip }
  | {
      kind: 'direct';
      event:
        | 'started'
        | 'failed'
        /** Its first page did not answer within `DIRECT_READ_DEADLINE_MS`. */
        | 'timed-out'
        /** The cache resolved first, so the direct read was dropped. */
        | 'cache-won'
        /** The account changed while it was in flight; its page is dropped. */
        | 'account-changed';
    }
  /**
   * After a direct read landed, the cache read the records it showed that
   * the cache lacked, so the cache keeps them current.
   */
  | { kind: 'catch-up'; event: 'started' | 'landed' | 'failed' };

const SUMMARY_INTERVAL_MS = 5 * 60_000;

/** Upper bounds of the wait buckets, in milliseconds; the last is open. */
const WAIT_BUCKETS = [
  [100, 'lt_100ms'],
  [1000, 'lt_1s'],
  [3000, 'lt_3s'],
  [10_000, 'lt_10s'],
] as const;

function waitBucket(waitedMs: number): string {
  for (const [bound, name] of WAIT_BUCKETS) if (waitedMs < bound) return name;
  return 'ge_10s';
}

const snake = (name: string) => name.replaceAll('-', '_');

function counterKey(surface: ReadSurface, outcome: ReadOutcome): string {
  const prefix = `cache_read.${snake(surface)}`;
  return match(outcome)
    .with(
      { kind: 'ready' },
      ({ source, waitedMs, reason }) =>
        `${prefix}.ready.${snake(source)}${reason ? `.${snake(reason)}` : ''}.${waitBucket(waitedMs)}`
    )
    .with(
      { kind: 'skipped' },
      ({ reason }) => `${prefix}.next_page_skipped.${snake(reason)}`
    )
    .with({ kind: 'direct' }, ({ event }) => `${prefix}.direct.${snake(event)}`)
    .with(
      { kind: 'catch-up' },
      ({ event }) => `${prefix}.catch_up.${snake(event)}`
    )
    .exhaustive(() => `${prefix}.unknown`);
}

/** Calls back each time the page is hidden; the last chance a closing tab
 * reliably gets, since `pagehide` exports what is already queued. */
function onPageHidden(callback: () => void): void {
  if (typeof document === 'undefined') return;
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'hidden') callback();
  });
}

/**
 * Counts every cache read of this tab, unsampled: when it became ready, from
 * which source and how long it waited, each direct read and the cache's
 * catch-up after one, and each next page that was not requested. It sends one log with the counts since the last one
 * on the first read five minutes after that, and whenever the page is hidden,
 * so a tab that closes keeps its last counts. No ids, inputs or query text are
 * kept.
 */
export function createCacheReadSummary({
  now = () => performance.now(),
  report = (attributes: Record<string, number>) =>
    Telemetry.info('graphql_cache.read.summary', attributes),
  whenHidden = onPageHidden,
}: {
  now?: () => number;
  report?: (attributes: Record<string, number>) => void;
  /** Subscribes to the page being hidden; called once, on the first read. */
  whenHidden?: (callback: () => void) => void;
} = {}) {
  const counters = new Map<string, number>();
  let startedAt = now();
  let nextReportAt = startedAt + SUMMARY_INTERVAL_MS;
  let watchingHidden = false;

  const flush = (): void => {
    if (counters.size === 0) return;
    const time = now();
    nextReportAt = time + SUMMARY_INTERVAL_MS;
    const attributes: Record<string, number> = {
      'cache_read.summary_interval_ms': time - startedAt,
      ...Object.fromEntries(counters),
    };
    try {
      report(attributes);
      counters.clear();
      startedAt = time;
    } catch {
      // Keep the counts for the next interval; a failed export must never
      // fail a read.
    }
  };

  return {
    record(surface: ReadSurface, outcome: ReadOutcome): void {
      if (!watchingHidden) {
        watchingHidden = true;
        whenHidden(flush);
      }
      const key = counterKey(surface, outcome);
      counters.set(key, (counters.get(key) ?? 0) + 1);
      if (now() >= nextReportAt) flush();
    },
    /** Sends the counts since the last summary, if there are any. */
    flush,
  };
}

export const cacheReadSummary = createCacheReadSummary();

type ReadSpan = Pick<Span, 'setAttr' | 'event'>;

/**
 * Counts a read's outcome in the tab's summary and records it on a span: the
 * source, reason and wait once it is ready, and an event per direct-read
 * outcome.
 */
export function recordCacheRead(
  span: ReadSpan,
  surface: ReadSurface,
  outcome: ReadOutcome
): void {
  cacheReadSummary.record(surface, outcome);
  match(outcome)
    .with({ kind: 'ready' }, ({ source, waitedMs, elapsedMs, reason }) => {
      span.setAttr('cache_read.surface', surface);
      span.setAttr('cache_read.source', source);
      span.setAttr('cache_read.waited_ms', Math.round(waitedMs));
      span.setAttr('cache_read.elapsed_ms', Math.round(elapsedMs));
      if (reason) span.setAttr('cache_read.reason', reason);
    })
    .with({ kind: 'direct' }, ({ event }) =>
      span.event(`cache_read.direct.${event}`, {
        'cache_read.surface': surface,
      })
    )
    .with({ kind: 'catch-up' }, ({ event }) =>
      span.event(`cache_read.catch_up.${event}`, {
        'cache_read.surface': surface,
      })
    )
    .with({ kind: 'skipped' }, () => undefined)
    .exhaustive(() => undefined);
}

/**
 * The read's result if it settles within `ms` of visible time, else
 * `deadline`. For reads that are a promise rather than reactive state.
 */
export async function withinReadDeadline<T>(
  read: PromiseLike<T>,
  ms = CACHE_READ_DEADLINE_MS
): Promise<T | 'deadline'> {
  let cancel = () => {};
  const deadline = new Promise<'deadline'>((resolve) => {
    cancel = visibleTimeout(() => resolve('deadline'), ms);
  });
  try {
    return await Promise.race([read, deadline]);
  } finally {
    cancel();
  }
}
