import { Telemetry } from '@macro-inc/observability';

/**
 * Visible time a read waits for the cache to resolve its input before it
 * reads the server directly, beside the cache path, which keeps running.
 * Hidden time does not count (`visibleTimeout`): a background tab's cache
 * owner may be parked on purpose.
 */
export const CACHE_READ_DEADLINE_MS = 1000;

/** Why a next page was not requested. None of these is an error. */
export type NextPageSkip =
  /** The read has no input yet: it waits for the cache or its direct read. */
  | 'waiting'
  /** The pages on screen belong to a scope, account or cache generation
   * that is no longer current; the new chain starts from its first page. */
  | 'chain-ended'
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

/** The surfaces whose reads the summary counts. */
export type ReadSurface = 'soup-by-id' | 'soup-list';

export type ReadOutcome =
  | { kind: 'ready'; source: ReadSource; waitedMs: number }
  | { kind: 'skipped'; reason: NextPageSkip }
  | {
      kind: 'direct';
      event:
        | 'started'
        | 'failed'
        /** The cache resolved first, so the direct read was dropped. */
        | 'cache-won'
        /** The account changed while it was in flight; its page is dropped. */
        | 'account-changed';
    };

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

function counterKey(surface: ReadSurface, outcome: ReadOutcome): string {
  const prefix = `cache_read.${surface.replaceAll('-', '_')}`;
  if (outcome.kind === 'ready')
    return `${prefix}.ready.${outcome.source.replaceAll('-', '_')}.${waitBucket(outcome.waitedMs)}`;
  if (outcome.kind === 'skipped')
    return `${prefix}.next_page_skipped.${outcome.reason.replaceAll('-', '_')}`;
  return `${prefix}.direct.${outcome.event.replaceAll('-', '_')}`;
}

/**
 * Counts every cache read of this tab, unsampled: when it became ready, from
 * which source and how long it waited, each direct read, and each next page
 * that was not requested. The first read after five minutes sends one log with
 * the counts since the last one. No ids, inputs or query text are kept.
 */
export function createCacheReadSummary({
  now = () => performance.now(),
  report = (attributes: Record<string, number>) =>
    Telemetry.info('graphql_cache.read.summary', attributes),
}: {
  now?: () => number;
  report?: (attributes: Record<string, number>) => void;
} = {}) {
  const counters = new Map<string, number>();
  let startedAt = now();
  let nextReportAt = startedAt + SUMMARY_INTERVAL_MS;

  return {
    record(surface: ReadSurface, outcome: ReadOutcome): void {
      const key = counterKey(surface, outcome);
      counters.set(key, (counters.get(key) ?? 0) + 1);
      const time = now();
      if (time < nextReportAt) return;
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
    },
  };
}

export const cacheReadSummary = createCacheReadSummary();
