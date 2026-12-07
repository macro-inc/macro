/**
 * The streamed cache sync's run loop. `backfill.ts` chooses between it and
 * the paged backfill (`runCacheSync`). The first pass also keeps the channel
 * lane's checkpoint the channel directory reads (`channel-checkpoint.ts`).
 *
 * A sync runs the first pass, then the second; each pass is streams until
 * one completes. Each layer below stops one kind of trouble and hands the
 * rest to the layer under it:
 *
 * | Layer | Where | Policy | Stops |
 * | --- | --- | --- | --- |
 * | host | `sync-driver.ts`, native plugin | 90 s without bytes | a silent connection, as `stalled` |
 * | busy | `runStream` | wait the server's `Retry-After` (else 30 s), spending no retry; page instead once busy for over 5 minutes | 409, 429, 503 |
 * | host busy | `runStream` | stop the run that holds the engine and ask again, up to 3 times, spending no retry | a run whose owner went away |
 * | retry | `runStream` | 5 retries, 2 s doubled | any other failure but `unsupported` |
 * | time box | `attemptStream`, `nextSecondPassStream` | second pass: stop a stream at 30 s, keeping what it wrote, and size the next from its rate; a stream stopped before its first page, or cut inside a calendar window it cannot resume, leaves the next one unboxed (with twice the pages for the window) | a slow stream's writes |
 * | pass | `runPass` | a lane retried until 3 failures, then skipped; resume on an early end; one `refetch` rerun; stop with `no_pages` after 3 streams in a row ended early without a page | `laneError`, early end, a pass that makes no progress |
 * | resume | `runStreamedSyncUntilDone` | after a stream used up its retries or a pass stopped with `no_pages`, wait for online, foreground or a pause (`resume.ts`), then go on with the pass that stopped; page instead after 3 stops in a row with no stream completing or writing a page between them | whatever stopped the pass |
 * | fallback | `runCacheSync` | page for this sync, and stream again when the next starts | `SyncFallback`: a host or server that cannot stream, repeated stops, a long busy wait, a defect in this code |
 * | restart | `useSoupBackfills` | a new run | user, leadership, flag or cache generation change |
 *
 * Every stream sends the cache's saved lane state, from which the server
 * plans it again, so a stream that follows a stop resumes rather than
 * restarts. The loop records its passes, streams and waits for the debug
 * view in Settings → Debug (`sync-debug.ts`).
 */

import { fireAndForget } from '@core/util/fireAndForget';
import type {
  SyncFailure,
  SyncHost,
  SyncPass,
  SyncRunOutcome,
  SyncRunResult,
} from '@graphql-cache/sync-protocol';
import { Telemetry } from '@macro-inc/observability';
import * as Cause from 'effect/Cause';
import * as Effect from 'effect/Effect';
import * as Exit from 'effect/Exit';
import * as Option from 'effect/Option';
import {
  CHANNEL_TOUCH_MS,
  type ChannelLaneCheckpoint,
  STREAMED_CHANNEL_LANE,
} from './channel-checkpoint';
import {
  fallbackFor,
  isServerBusy,
  nextSecondPassStream,
  pagesWritten,
  SECOND_PASS_STREAM,
  type SecondPassStream,
  type SyncFallback,
} from './policy';
import { type SyncResume, syncResumePauseMs, waitToResumeSync } from './resume';
import { type SyncStreamStart, startSyncStream } from './start-stream';
import { recordSyncDebug } from './sync-debug';
import {
  type SyncPassOutcome,
  type SyncPassTrace,
  type SyncStop,
  traceSyncPass,
} from './telemetry';

/** Retries of a failing stream before the sync stops (`resume.ts`). */
const SYNC_RETRY_COUNT = 5;
/** Pause before the first retry, doubled per retry. */
const SYNC_RETRY_PAUSE_MS = 2_000;
/** How long to wait before asking a busy server again, unless its
 * `Retry-After` says otherwise. */
const SYNC_BUSY_PAUSE_MS = 30_000;
/**
 * How long the sync waits on a server that stays busy before it pages
 * instead: a `Retry-After` that reaches past it (a user's spent hourly
 * budget) pages at once.
 */
const SYNC_BUSY_MAX_MS = 5 * 60_000;
/**
 * Times one stream stops a run that holds the host's engine (one whose owner
 * went away: a closed or reloaded tab, a lost leadership) and asks again,
 * spending no retry.
 */
const SYNC_HOST_BUSY_STOPS = 3;
/** Stops in a row (`SyncSession.stops`) after which the sync pages instead. */
const SYNC_STOPS_BEFORE_PAGING = 3;
/**
 * A lane that fails this many times in one pass is left out of that pass's
 * later streams; it resumes from its saved state on the next pass.
 */
const SYNC_LANE_FAILURES = 3;
/** Pause before re-running a failed lane, doubled per failure. */
const SYNC_LANE_RETRY_PAUSE_MS = 2_000;
/**
 * Streams in a row that ended early (not `complete`) without writing a page,
 * after which the pass stops as a stream out of retries does (`NO_PAGES`).
 */
const SYNC_EMPTY_STREAMS = 3;

/** Why a pass stopped when its streams kept writing nothing. */
type SyncNoPages = { kind: 'no_pages' };
const NO_PAGES: SyncNoPages = { kind: 'no_pages' };

/** What a pass stops with, for the sync to wait and resume. */
type SyncStopCause = SyncFailure | SyncNoPages;

/** How long to wait before asking a busy server again. */
function busyPauseMs(failure: SyncFailure): number {
  const asked = failure.kind === 'http' ? failure.retryAfterMs : undefined;
  if (asked === undefined || !Number.isFinite(asked)) return SYNC_BUSY_PAUSE_MS;
  return Math.max(asked, 1_000);
}

/** Failures per lane over one pass's streams. */
type LaneFailures = Map<string, number>;

/**
 * Counts the lanes `result` reports failed. Returns the pause before the
 * stream that retries them, or `undefined` when none may be retried.
 */
function recordFailedLanes(
  failures: LaneFailures,
  result: SyncRunResult
): number | undefined {
  let retry: number | undefined;
  for (const lane of result.lanes) {
    if (lane.error === undefined) continue;
    const count = (failures.get(lane.id) ?? 0) + 1;
    failures.set(lane.id, count);
    if (count < SYNC_LANE_FAILURES) {
      retry = Math.max(retry ?? 0, SYNC_LANE_RETRY_PAUSE_MS * 2 ** (count - 1));
    } else {
      Telemetry.warn('graphql_cache.sync lane failed; it resumes next pass', {
        'cache.sync_lane': lane.id,
        'cache.sync_lane_failures': count,
      });
    }
  }
  return retry;
}

/** The lanes that reached `SYNC_LANE_FAILURES`, to leave out of a stream. */
function skippedLanes(failures: LaneFailures): { skipLanes?: string[] } {
  const skip = [...failures]
    .filter(([, count]) => count >= SYNC_LANE_FAILURES)
    .map(([id]) => id);
  return skip.length === 0 ? {} : { skipLanes: skip };
}

/** The time zone the app reads calendar months and dates in. */
function appTimeZone(): string {
  return Intl.DateTimeFormat().resolvedOptions().timeZone;
}

/** What an exception in the app's own code makes of a stream. */
function appFailure(error: unknown): SyncRunOutcome {
  return {
    ok: false,
    failure: {
      kind: 'stream',
      message: error instanceof Error ? error.message : String(error),
    },
  };
}

/** How one attempt at a stream ended: `boxed` when the time box stopped it,
 * its outcome then holding what it wrote (`partial`). */
type StreamAttempt = { outcome: SyncRunOutcome; boxed: boolean };

/**
 * One attempt at a stream, as one span of `trace`, named for the server by
 * `session`'s id and its next stream index. Interrupting it stops the host's
 * run. With `stopAfterMs`, an attempt still running then is stopped (pages
 * written so far are kept) and resolves `boxed`. An exception in the app's
 * own code counts as a failed stream.
 */
function attemptStream(
  host: SyncHost,
  session: SyncSession,
  start: SyncStreamStart,
  trace: SyncPassTrace,
  stopAfterMs: number | undefined
): Effect.Effect<StreamAttempt> {
  const index = session.streams;
  session.streams += 1;
  const args: SyncStreamStart = {
    ...start,
    client: { session: session.id, stream: index, platform: host.platform },
  };
  return Effect.promise(async (signal): Promise<StreamAttempt> => {
    // Who stopped the stream, if anyone did: this sync's own time box, or the
    // app interrupting the sync. Either aborts `stopped`, so a stream whose
    // run has not started yet never starts one (the stop found none).
    let stop: SyncStop | undefined;
    const stopped = new AbortController();
    const timer =
      stopAfterMs === undefined
        ? undefined
        : setTimeout(() => {
            stop ??= 'timebox';
            stopped.abort();
            fireAndForget(host.stop(), 'graphql-soup-sync-stop');
          }, stopAfterMs);
    // The sync moves on without waiting for the host to settle this attempt,
    // so its time box goes with the interruption: firing later, it would
    // stop whatever run is in progress then.
    const interrupted = () => {
      clearTimeout(timer);
      stop ??= 'interrupt';
      stopped.abort();
    };
    signal.addEventListener('abort', interrupted, { once: true });
    const streamed = { session: session.id, pass: start.pass, index };
    const startedAt = Date.now();
    recordSyncDebug({ type: 'stream_start', ...streamed });
    try {
      const outcome = await trace
        .stream(
          index,
          (traceHeaders) =>
            startSyncStream(host, args, traceHeaders, stopped.signal),
          () => stop
        )
        .catch(appFailure);
      recordSyncDebug({
        type: 'stream_end',
        ...streamed,
        startedAt,
        outcome,
        ...(stop ? { stop } : {}),
      });
      const boxed =
        stop === 'timebox' && !outcome.ok && outcome.failure.kind === 'aborted';
      return { outcome, boxed };
    } finally {
      clearTimeout(timer);
      signal.removeEventListener('abort', interrupted);
    }
  }).pipe(
    Effect.onInterrupt(() =>
      Effect.tryPromise(() => host.stop()).pipe(Effect.ignore)
    )
  );
}

/** Where one pass stands: when it started, and its lanes' failures, kept
 * across the sync's stops. */
type PassProgress = {
  pass: SyncPass;
  /** ISO time: lanes that completed since are current for this pass. */
  startedAt: string;
  failures: LaneFailures;
};

/**
 * One streamed sync, from its first stream until it is done: where its passes
 * stand survives the sync's stops, so a resumed sync goes on where it
 * stopped.
 */
type SyncSession = {
  id: string;
  calendar: boolean;
  /** Each pass once it began, completed or not. */
  passes: Partial<Record<SyncPass, PassProgress & { complete: boolean }>>;
  /** Streams started so far, across passes and stops. */
  streams: number;
  /** Stops in a row with no stream completing or writing a page between
   * them. */
  stops: number;
  /** A stream completed or wrote a page since the last stop. */
  progressed: boolean;
  /** Set once the sync follows a stop. */
  resumed?: SyncResume;
  /** The channel lane's checkpoint, kept until the first pass is done with
   * the lane (`channel-checkpoint.ts`). */
  channels?: {
    checkpoint: ChannelLaneCheckpoint;
    /** The storage generation the last touch found. */
    generation?: string;
    settled: boolean;
  };
};

/**
 * Runs a first-pass `attempt` against the channel lane's checkpoint: touched
 * as it starts, for the storage generation the stream writes in, and
 * completed once the lane is done in this pass. It is done when the stream
 * (or what a failed one wrote) reports it done, and when a stream that
 * succeeded left it out unasked: the server leaves out a lane that completed
 * since the pass began, so a result that reported it done was lost (a host
 * that lost its owner, a failed native call).
 */
const keepChannelCheckpoint = Effect.fn('keepChannelCheckpoint')(function* (
  channels: NonNullable<SyncSession['channels']>,
  start: SyncStreamStart,
  attempt: Effect.Effect<StreamAttempt>
) {
  const { checkpoint } = channels;
  const generation = yield* Effect.promise(() => checkpoint.touch());
  channels.generation = generation;
  const ended = yield* attempt;
  const { outcome } = ended;
  const written = outcome.ok ? outcome.result : outcome.partial;
  const lane = written?.lanes.find(({ id }) => id === STREAMED_CHANNEL_LANE);
  const skipped = start.skipLanes?.includes(STREAMED_CHANNEL_LANE) ?? false;
  const doneEarlier = outcome.ok && lane === undefined && !skipped;
  const done = lane?.done === true || doneEarlier;
  const startedAt = start.completedSince;
  if (done && generation !== undefined && startedAt !== undefined) {
    yield* Effect.promise(() => checkpoint.complete(generation, startedAt));
    channels.settled = true;
  }
  return ended;
});

/** How a stream ended for its pass: its result, or, when the time box
 * stopped it, what it wrote first (`partial`, when the host reported it). */
type StreamEnd =
  | { boxed: false; result: SyncRunResult }
  | { boxed: true; partial: SyncRunResult | undefined };

/**
 * One stream: waits out a busy server for up to `SYNC_BUSY_MAX_MS`, retries
 * any other failure with backoff, and fails with a `SyncFallback` at once
 * when the host cannot stream or the server refuses it. A stream that
 * completed or wrote a page (a failed or stopped one's partial result
 * included) is progress for `SyncSession.stops`.
 */
const runStream = Effect.fn('runSyncStream')(function* (
  host: SyncHost,
  session: SyncSession,
  start: SyncStreamStart,
  trace: SyncPassTrace,
  stopAfterMs: number | undefined
) {
  let retries = 0;
  let hostBusyStops = 0;
  // When the server's busy answers began, while they last.
  let busySince: number | undefined;
  while (true) {
    const attempt = attemptStream(host, session, start, trace, stopAfterMs);
    const channels = session.channels;
    const { outcome, boxed } =
      channels && !channels.settled && start.pass === 'first'
        ? yield* keepChannelCheckpoint(channels, start, attempt)
        : yield* attempt;
    const written = outcome.ok ? outcome.result : outcome.partial;
    const completed = outcome.ok && outcome.result.reason === 'complete';
    if (completed || pagesWritten(written) > 0) session.progressed = true;
    if (outcome.ok) {
      const end: StreamEnd = { boxed: false, result: outcome.result };
      return end;
    }
    if (boxed) {
      const end: StreamEnd = { boxed: true, partial: outcome.partial };
      return end;
    }

    const fallback = fallbackFor(outcome.failure);
    if (fallback) return yield* Effect.fail(fallback);
    const failure = outcome.failure;
    if (isServerBusy(failure)) {
      busySince ??= Date.now();
      const pause = busyPauseMs(failure);
      if (Date.now() + pause - busySince > SYNC_BUSY_MAX_MS) {
        const busyTooLong: SyncFallback = { fallback: 'busy_too_long' };
        return yield* Effect.fail(busyTooLong);
      }
      recordSyncDebug({
        type: 'wait',
        session: session.id,
        wait: 'busy',
        ms: pause,
        ...(failure.kind === 'http' ? { status: failure.status } : {}),
      });
      yield* Effect.sleep(pause);
      continue;
    }
    busySince = undefined;
    if (failure.kind === 'busy' && hostBusyStops < SYNC_HOST_BUSY_STOPS) {
      hostBusyStops += 1;
      yield* Effect.tryPromise(() => host.stop()).pipe(Effect.ignore);
      continue;
    }
    if (retries === SYNC_RETRY_COUNT) return yield* Effect.fail(failure);
    const backoff = SYNC_RETRY_PAUSE_MS * 2 ** retries;
    recordSyncDebug({
      type: 'wait',
      session: session.id,
      wait: 'retry',
      ms: backoff,
    });
    yield* Effect.sleep(backoff);
    retries += 1;
  }
});

/** Marks the channel lane failed once the first pass gave up on it, so the
 * directory pages the network itself instead of waiting for it. */
const markChannelLaneFailed = (session: SyncSession, progress: PassProgress) =>
  Effect.suspend(() => {
    const channels = session.channels;
    const failures = progress.failures.get(STREAMED_CHANNEL_LANE) ?? 0;
    if (
      !channels ||
      channels.settled ||
      progress.pass !== 'first' ||
      failures < SYNC_LANE_FAILURES
    )
      return Effect.void;
    channels.settled = true;
    const generation = channels.generation;
    if (generation === undefined) return Effect.void;
    return Effect.promise(() => channels.checkpoint.failed(generation));
  });

/**
 * Counts the lanes `result` reports failed in `progress` and records the
 * counts for the debug view. Returns the pause before the stream that
 * retries them, as `recordFailedLanes` does.
 */
function recordPassLanes(
  session: SyncSession,
  progress: PassProgress,
  result: SyncRunResult
): number | undefined {
  const retry = recordFailedLanes(progress.failures, result);
  recordSyncDebug({
    type: 'lane_failures',
    session: session.id,
    pass: progress.pass,
    failures: [...progress.failures],
    skipped: skippedLanes(progress.failures).skipLanes ?? [],
  });
  return retry;
}

/** The pause before a pass's next stream: between second-pass streams, and
 * before a stream that retries failed lanes (`retry`). */
function pauseBeforeNextStream(
  session: SyncSession,
  second: boolean,
  retry: number | undefined
): Effect.Effect<void> {
  return Effect.suspend(() => {
    const pause = second ? SECOND_PASS_STREAM.pauseMs : 0;
    const wait = Math.max(pause, retry ?? 0);
    if (wait > 0) {
      recordSyncDebug({
        type: 'wait',
        session: session.id,
        wait: retry === undefined ? 'pause' : 'lane_retry',
        ms: wait,
      });
    }
    return Effect.sleep(wait);
  });
}

/**
 * One pass: streams until one completes with no lane left to retry. A failed
 * lane (the server's `laneError`) does not stop the others; the pass re-runs
 * it from its saved state until it has failed `SYNC_LANE_FAILURES` times.
 * The first pass runs once more when a membership listing found records its
 * lanes never delivered (`refetch`): the run cleared those lanes' watermark,
 * so the next stream fetches them whole. Only once, so a listing the lanes
 * can never satisfy does not loop. Second-pass streams are sized and
 * time-boxed by `nextSecondPassStream`, with a short pause between them. A
 * pass whose streams end early without writing a page `SYNC_EMPTY_STREAMS`
 * times in a row stops with `NO_PAGES`, which the sync counts as a stop.
 */
const runPass = Effect.fn('runPass')(function* (
  host: SyncHost,
  session: SyncSession,
  progress: PassProgress,
  trace: SyncPassTrace
) {
  const second = progress.pass === 'second';
  let previous: SecondPassStream | undefined;
  let refetched = false;
  let emptyStreams = 0;
  while (true) {
    const plan = second ? nextSecondPassStream(previous) : undefined;
    const end = yield* runStream(
      host,
      session,
      {
        pass: progress.pass,
        ...(session.calendar ? { calendar: { timeZone: appTimeZone() } } : {}),
        completedSince: progress.startedAt,
        ...skippedLanes(progress.failures),
        ...(plan ? { maxPages: plan.maxPages } : {}),
      },
      trace,
      plan?.stopAfterMs
    );
    const result = end.boxed ? undefined : end.result;
    const written = end.boxed ? end.partial : end.result;
    const retry = result
      ? recordPassLanes(session, progress, result)
      : undefined;
    yield* markChannelLaneFailed(session, progress);
    const refetch: boolean = !second && !refetched && result?.refetch === true;
    refetched ||= refetch;
    if (result?.reason === 'complete' && retry === undefined && !refetch)
      return;

    const wroteNothing =
      result?.reason !== 'complete' && pagesWritten(written) === 0;
    emptyStreams = wroteNothing ? emptyStreams + 1 : 0;
    if (emptyStreams === SYNC_EMPTY_STREAMS)
      return yield* Effect.fail(NO_PAGES);
    if (plan) {
      previous = {
        pages: plan.maxPages,
        boxed: end.boxed,
        ...(written ? { written } : {}),
      };
    }
    yield* pauseBeforeNextStream(session, second, retry);
  }
});

/**
 * Runs the first pass `run` while touching the channel lane's checkpoint
 * every `CHANNEL_TOUCH_MS` until the pass settles the lane, through the
 * waits between and within streams (busy, retry and lane pauses), so the
 * channel directory does not page the channels a stream is about to deliver.
 * Touching ends with the pass: a stop that waits to resume, or a fallback,
 * leaves the lane to the directory's stall rule or the paged backfill.
 */
function touchingChannels<A, E>(
  session: SyncSession,
  run: Effect.Effect<A, E>
): Effect.Effect<A, E> {
  const channels = session.channels;
  if (!channels || channels.settled) return run;
  const touches = Effect.gen(function* () {
    while (true) {
      yield* Effect.sleep(CHANNEL_TOUCH_MS);
      if (channels.settled) return;
      yield* Effect.promise(() => channels.checkpoint.touch());
    }
  });
  return Effect.scoped(Effect.forkScoped(touches).pipe(Effect.andThen(run)));
}

/** How a pass ended, and the `SyncFallback` that ended it, if one did. */
function passOutcome(exit: Exit.Exit<unknown, SyncStopCause | SyncFallback>): {
  outcome: SyncPassOutcome;
  fallback?: SyncFallback;
} {
  if (Exit.isSuccess(exit)) return { outcome: 'complete' };
  const failure = Exit.findErrorOption(exit);
  if (Exit.hasInterrupts(exit)) return { outcome: 'interrupted' };
  if (Option.isNone(failure)) return { outcome: 'defect' };
  if ('fallback' in failure.value)
    return { outcome: 'fallback', fallback: failure.value };
  return { outcome: failure.value.kind };
}

/** Ends `trace` and the debug view's pass with how the pass ended. */
function endPass(
  session: SyncSession,
  pass: SyncPass,
  trace: SyncPassTrace,
  exit: Exit.Exit<unknown, SyncStopCause | SyncFallback>
): void {
  const { outcome, fallback } = passOutcome(exit);
  trace.end(outcome, fallback);
  recordSyncDebug({ type: 'pass_end', session: session.id, pass, outcome });
}

/**
 * The passes `session` has not completed, each traced (`sync/telemetry.ts`).
 * It fails with the failure a stream gave up on, `NO_PAGES`, or the
 * `SyncFallback` that ends streaming.
 */
const runRemainingPasses = Effect.fn('runRemainingPasses')(function* (
  host: SyncHost,
  session: SyncSession
) {
  for (const pass of ['first', 'second'] as const) {
    const progress = session.passes[pass] ?? {
      pass,
      startedAt: new Date().toISOString(),
      failures: new Map(),
      complete: false,
    };
    session.passes[pass] = progress;
    if (progress.complete) continue;
    const trace = traceSyncPass(session.id, pass, session.resumed);
    recordSyncDebug({
      type: 'pass_start',
      session: session.id,
      pass,
      startedAt: progress.startedAt,
    });
    const run = runPass(host, session, progress, trace);
    yield* (pass === 'first' ? touchingChannels(session, run) : run).pipe(
      Effect.onExit((exit) =>
        Effect.sync(() => endPass(session, pass, trace, exit))
      )
    );
    progress.complete = true;
  }
});

/**
 * The streamed sync, run again each time it stops: after a stream used up its
 * retries it waits for the device to come back online, the app to return to
 * the foreground, or a pause (`sync/resume.ts`), then resumes where it
 * stopped; a pass that kept writing nothing (`NO_PAGES`) stops the same way.
 * A pass that completed before the stop does not run again (a second-pass
 * stop does not rerun the first pass's listings), and the pass
 * that stopped keeps its start time and its lanes' failure counts, so lanes
 * it completed stay out and a lane that keeps failing stays skipped. Each
 * stream also resumes from the lane state saved in the cache. Fails, for
 * the paged backfill to take over, with the `SyncFallback` that ended it:
 * the host or server cannot stream, `SYNC_STOPS_BEFORE_PAGING` stops in a
 * row, or a server busy for over `SYNC_BUSY_MAX_MS`.
 */
export const runStreamedSyncUntilDone = Effect.fn('runStreamedSyncUntilDone')(
  function* (
    host: SyncHost,
    calendar: boolean,
    channels?: ChannelLaneCheckpoint
  ) {
    const session: SyncSession = {
      id: crypto.randomUUID(),
      calendar,
      passes: {},
      streams: 0,
      stops: 0,
      progressed: false,
      ...(channels
        ? { channels: { checkpoint: channels, settled: false } }
        : {}),
    };
    recordSyncDebug({ type: 'session', session: session.id });
    while (true) {
      const exit = yield* Effect.exit(runRemainingPasses(host, session));
      if (Exit.isSuccess(exit)) return;
      const failure = Exit.findErrorOption(exit);
      // An interruption or a defect ends the sync as it is.
      if (Option.isNone(failure)) {
        const { cause } = exit;
        return yield* Exit.hasInterrupts(exit)
          ? Effect.interrupt
          : Effect.die(Cause.squash(cause));
      }
      if ('fallback' in failure.value) return yield* Effect.fail(failure.value);

      session.stops = session.progressed ? 1 : session.stops + 1;
      session.progressed = false;
      if (session.stops === SYNC_STOPS_BEFORE_PAGING) {
        const repeatedStops: SyncFallback = { fallback: 'repeated_stops' };
        return yield* Effect.fail(repeatedStops);
      }
      Telemetry.warn('graphql_cache.sync stopped after retries; waiting', {
        'cache.sync_session': session.id,
        'cache.sync_outcome': failure.value.kind,
        'cache.sync_stops': session.stops,
      });
      const pause = syncResumePauseMs(session.stops);
      recordSyncDebug({
        type: 'wait',
        session: session.id,
        wait: 'resume',
        ms: pause,
      });
      const by = yield* Effect.promise((signal) =>
        waitToResumeSync(pause, signal)
      );
      session.resumed = { count: session.stops, by };
      recordSyncDebug({ type: 'resumed', session: session.id, by });
    }
  }
);
