/**
 * Traces of the streamed cache sync.
 *
 * Each pass is one `graphql_cache.sync.pass` span, opened as the pass starts
 * and ended with its outcome, so a pass that never ends still shows that it
 * began. Each stream it opens is a `graphql_cache.sync.stream` client span
 * under it. The request carries the stream span's trace context, so the
 * server's request, `soup.sync_stream` and page spans join it: one trace per
 * pass, from its first request to the last page the cache wrote.
 * `cache.sync_session` is the same on every span of one sync, across its
 * stops; the request sends it with the stream's index and the platform
 * (`SyncStartArgs.client`), so the server's spans can be found from the
 * client's and back. A pass that follows a stop (`resume.ts`) says how many
 * stops came before it and what woke it.
 *
 * What a span says of its stream or pass:
 * - `cache.sync_outcome`: `complete`, `maxPages`, `deadline` (the server ended
 *   the stream early), a failure kind, or for a pass `interrupted`,
 *   `fallback`, `no_pages` (its streams kept ending without a page) or
 *   `defect` (the app's own sync code failed).
 * - `cache.sync_stop`: who stopped it, when it was stopped rather than failed:
 *   `timebox` (the second pass's own 30 s limit), `interrupt` (the app: a
 *   user, leadership, flag or cache change), `host` (the cache host: an
 *   engine drain or reset, a suspended native app, a lost owner).
 * - `cache.sync_failure_class` for a `stream` failure: `network`, `decode`,
 *   `truncated`, `server_end` (from the host), or `app` (an exception in the
 *   app's own code).
 * - `cache.sync_fallback_reason` on a pass that handed over to paging, with
 *   `cache.sync_refused_status` when the server refused the stream.
 * - `cache.sync_judged*` on a stream whose listings judged the cached records
 *   no scope lane recorded, the first time each ran whole on this cache: how
 *   many, how many each reason kept, and how many it deleted
 *   (`cache.sync_judged_deleted`), with `cache.sync_judged_lane_ids` and
 *   each lane's deletions (`cache.sync_judged_deleted_by_lane`).
 * Only failures and defects are errors: a stop, a busy answer, a refusal and
 * a fallback are not.
 *
 * Attributes are counts, durations, fixed classes and catalog lane ids. Lane
 * errors and failure messages never leave this module. A failure to record
 * never reaches the sync: a stream then runs untraced.
 */
import type {
  SyncFailure,
  SyncJudgment,
  SyncLaneRunSummary,
  SyncPass,
  SyncRunOutcome,
} from '@graphql-cache/sync-protocol';
import { type Span, Telemetry } from '@macro-inc/observability';
import { isServerBusy, type SyncFallback } from './policy';
import type { SyncResume } from './resume';

/**
 * The span attribute of each count a listing's judgment of unrecorded
 * records reports, summed over the stream's listings.
 */
const JUDGMENT_ATTRIBUTES = {
  judged: 'cache.sync_judged',
  keptListed: 'cache.sync_judged_kept_listed',
  keptOutsideFilter: 'cache.sync_judged_kept_outside_filter',
  keptQueuedWrite: 'cache.sync_judged_kept_queued_write',
  keptRecent: 'cache.sync_judged_kept_recent',
  keptSharedEmail: 'cache.sync_judged_kept_shared_email',
  keptFenced: 'cache.sync_judged_kept_fenced',
  deleted: 'cache.sync_judged_deleted',
} as const satisfies Record<keyof SyncJudgment, string>;

/** Records what the stream's listings judged, with the lanes that did. */
function recordJudgments(
  span: Span | undefined,
  lanes: readonly SyncLaneRunSummary[]
): void {
  const judged = lanes.filter((lane) => lane.judgment !== undefined);
  if (judged.length === 0) return;
  span?.setAttr(
    'cache.sync_judged_lane_ids',
    judged.map((lane) => lane.id)
  );
  span?.setAttr(
    'cache.sync_judged_deleted_by_lane',
    judged.map((lane) => lane.judgment?.deleted ?? 0)
  );
  for (const [count, attribute] of Object.entries(JUDGMENT_ATTRIBUTES)) {
    span?.setAttr(
      attribute,
      judged.reduce(
        (sum, lane) =>
          sum + (lane.judgment?.[count as keyof SyncJudgment] ?? 0),
        0
      )
    );
  }
}

/** Who stopped a stream that was stopped rather than failed. */
export type SyncStop = 'timebox' | 'interrupt' | 'host';

/**
 * How a pass ended: `complete`, stopped by the app (`interrupted`), handed to
 * the paged backfill (`fallback`), stopped because its streams kept ending
 * without writing a page (`no_pages`), ended by a defect in the app's own
 * sync code (`defect`, which then pages), or the failure it gave up on.
 */
export type SyncPassOutcome =
  | 'complete'
  | 'interrupted'
  | 'fallback'
  | 'no_pages'
  | 'defect'
  | SyncFailure['kind'];

export type SyncPassTrace = {
  /**
   * Runs stream `index` of the sync inside its span; `run` sends
   * `traceHeaders` with it. `stoppedBy` says, once it ended, who stopped it.
   */
  stream(
    index: number,
    run: (traceHeaders: Record<string, string>) => Promise<SyncRunOutcome>,
    stoppedBy: () => SyncStop | undefined
  ): Promise<SyncRunOutcome>;
  /** Ends the pass with what its streams did. */
  end(outcome: SyncPassOutcome, fallback?: SyncFallback): void;
};

type PassTotals = {
  streams: number;
  /** Streams the server or the cache asked to retry later. */
  busyStreams: number;
  failedStreams: number;
  stoppedStreams: number;
  bytes: number;
  pages: number;
  items: number;
  writeMs: number;
  laneFailures: number;
};

/** Failure kinds that are failures; the others are waits or stops. */
const FAILURE_KINDS: readonly SyncFailure['kind'][] = [
  'http',
  'stream',
  'stalled',
  'write',
];

/** Lane ids a stream span lists at most. */
const MAX_FAILED_LANE_IDS = 32;

const isFailure = (failure: SyncFailure) =>
  FAILURE_KINDS.includes(failure.kind) && !isServerBusy(failure);

/**
 * Starts tracing one pass of the sync `session`; `resumed` when the sync
 * follows a stop.
 */
export function traceSyncPass(
  session: string,
  pass: SyncPass,
  resumed?: SyncResume
): SyncPassTrace {
  const startedAt = Date.now();
  const totals: PassTotals = {
    streams: 0,
    busyStreams: 0,
    failedStreams: 0,
    stoppedStreams: 0,
    bytes: 0,
    pages: 0,
    items: 0,
    writeMs: 0,
    laneFailures: 0,
  };
  const passSpan = untraced(() => {
    const span = Telemetry.span('graphql_cache.sync.pass', {
      startTime: startedAt,
    });
    span.setAttr('cache.sync_session', session);
    span.setAttr('cache.sync_pass', pass);
    span.setAttr('cache.sync_mode', 'streamed');
    span.setAttr('cache.sync_resumes', resumed?.count ?? 0);
    if (resumed) span.setAttr('cache.sync_resumed_by', resumed.by);
    return span;
  });

  return {
    async stream(index, run, stoppedBy) {
      totals.streams += 1;
      const traceHeaders: Record<string, string> = {};
      const span = untraced(() => {
        const open = () =>
          Telemetry.span('graphql_cache.sync.stream', { kind: 'client' });
        const span = passSpan ? passSpan.run(open) : open();
        span.setAttr('cache.sync_session', session);
        span.setAttr('cache.sync_pass', pass);
        span.setAttr('cache.sync_stream', index);
        span.injectTraceHeaders(traceHeaders);
        return span;
      });

      let outcome: SyncRunOutcome | undefined;
      try {
        outcome = await run(traceHeaders);
        return outcome;
      } finally {
        const ended = outcome;
        untraced(() => recordStream(span, totals, ended, stoppedBy()));
        untraced(() => span?.end());
      }
    },

    end(outcome, fallback) {
      untraced(() => {
        const span = passSpan;
        if (!span) return;
        span.setAttr('cache.sync_outcome', outcome);
        if (outcome === 'interrupted')
          span.setAttr('cache.sync_stop', 'interrupt');
        if (outcome === 'aborted') span.setAttr('cache.sync_stop', 'host');
        if (fallback) {
          span.setAttr('cache.sync_fallback_reason', fallback.fallback);
          if (fallback.fallback === 'server_refused')
            span.setAttr('cache.sync_refused_status', fallback.status);
        }
        span.setAttr('cache.sync_streams', totals.streams);
        span.setAttr('cache.sync_busy_streams', totals.busyStreams);
        span.setAttr('cache.sync_failed_streams', totals.failedStreams);
        span.setAttr('cache.sync_stopped_streams', totals.stoppedStreams);
        span.setAttr('cache.sync_bytes', totals.bytes);
        span.setAttr('cache.sync_pages', totals.pages);
        span.setAttr('cache.sync_items', totals.items);
        span.setAttr('cache.sync_write_ms', totals.writeMs);
        span.setAttr('cache.sync_failed_lanes', totals.laneFailures);
        if (
          outcome === 'defect' ||
          (FAILURE_KINDS as readonly string[]).includes(outcome)
        )
          span.error(outcome);
        span.end();
      });
    },
  };
}

/**
 * Runs `record` and drops whatever it throws: observability must never
 * affect cache sync.
 */
function untraced<T>(record: () => T): T | undefined {
  try {
    return record();
  } catch {
    return undefined;
  }
}

/**
 * `span` is `undefined` when the stream runs untraced, `outcome` when the
 * stream threw before it had one. The pass totals count either way.
 */
function recordStream(
  span: Span | undefined,
  totals: PassTotals,
  outcome: SyncRunOutcome | undefined,
  stop: SyncStop | undefined
): void {
  if (outcome === undefined) {
    totals.failedStreams += 1;
    span?.setAttr('cache.sync_outcome', 'stream');
    span?.setAttr('cache.sync_failure_class', 'app');
    span?.error('stream');
    return;
  }

  const result = outcome.ok ? outcome.result : outcome.partial;
  if (result) {
    const pages = result.lanes.reduce((sum, lane) => sum + lane.pages, 0);
    const items = result.lanes.reduce((sum, lane) => sum + lane.items, 0);
    const writeMs = result.lanes.reduce((sum, lane) => sum + lane.writeMs, 0);
    const failedLanes = result.lanes
      .filter((lane) => lane.error !== undefined)
      .map((lane) => lane.id);
    span?.setAttr('cache.duration_ms', result.durationMs);
    span?.setAttr('cache.sync_bytes', result.bytes);
    span?.setAttr('cache.sync_lanes', result.lanes.length);
    span?.setAttr('cache.sync_pages', pages);
    span?.setAttr('cache.sync_items', items);
    span?.setAttr('cache.sync_write_ms', writeMs);
    span?.setAttr('cache.sync_failed_lanes', failedLanes.length);
    if (failedLanes.length > 0)
      span?.setAttr(
        'cache.sync_failed_lane_ids',
        failedLanes.slice(0, MAX_FAILED_LANE_IDS)
      );
    if (result.refetch) span?.setAttr('cache.sync_refetch', true);
    recordJudgments(span, result.lanes);
    totals.bytes += result.bytes;
    totals.pages += pages;
    totals.items += items;
    totals.writeMs += writeMs;
    totals.laneFailures += failedLanes.length;
  }

  if (outcome.ok) {
    span?.setAttr('cache.sync_outcome', outcome.result.reason);
    return;
  }

  const { failure } = outcome;
  span?.setAttr('cache.sync_outcome', failure.kind);
  if (failure.kind === 'http') {
    span?.setAttr('http.response.status_code', failure.status);
    // A busy server's wait, which holds the pass back up to five minutes.
    if (failure.retryAfterMs !== undefined)
      span?.setAttr('cache.sync_retry_after_ms', failure.retryAfterMs);
  }
  if (failure.kind === 'stream' && failure.class)
    span?.setAttr('cache.sync_failure_class', failure.class);
  if (failure.kind === 'unsupported')
    span?.setAttr('cache.sync_unsupported_reason', 'host');
  if (failure.kind === 'aborted') {
    totals.stoppedStreams += 1;
    span?.setAttr('cache.sync_stop', stop ?? 'host');
    return;
  }
  if (failure.kind === 'busy' || isServerBusy(failure)) {
    totals.busyStreams += 1;
    return;
  }
  if (!isFailure(failure)) return;
  totals.failedStreams += 1;
  span?.error(failure.kind);
}
