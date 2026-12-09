import { anyAbortSignal, untilAborted } from '@core/util/abort-signal';
import { ThrownResultError } from '@core/util/result';
import {
  visibleStopwatch,
  visibleTimeout,
} from '@graphql-cache/host/visible-timeout';
import type { CacheHost } from '@graphql-cache/index';
import {
  type CacheResponseErrorCode,
  isCacheResponseErrorCode,
} from '@graphql-cache/protocol';
import {
  type CacheErrorCode,
  classifyCacheError,
} from '@graphql-cache/telemetry';
import { type Span, Telemetry } from '@macro-inc/observability';
import { CombinedError } from '@urql/core';
import { okAsync, type Result, ResultAsync } from 'neverthrow';
import { match } from 'ts-pattern';
import {
  DIRECT_READ_DEADLINE_MS,
  type ReadOutcome,
  type ReadReason,
  type ReadSource,
  recordCacheRead,
  withinReadDeadline,
} from '../../cache-read';
import type { CalendarOccurrenceQueryRange } from '../keys';
import type { CalendarOccurrencesData } from '../occurrences';
import {
  type CalendarRangeRead,
  type FetchCalendarOccurrencePage,
  readCalendarRange,
} from './range';
import { cacheHostOpen, calendarCacheAnswered } from './readiness';
import type { CalendarSyncController } from './sync-controller';

/**
 * Why a viewport the cache should serve was read from the server instead
 * (`ReadReason` says what each means). After `behind`, the cache's older copy
 * answers only if the server cannot answer either.
 */
export type CalendarCacheFallback = Exclude<ReadReason, 'older'>;

export type CalendarViewportRead =
  | { source: 'cache'; data: CalendarOccurrencesData }
  | {
      source: 'direct';
      data: CalendarOccurrencesData;
      fallback: CalendarCacheFallback;
    };

/** The server read a viewport makes when the cache cannot answer it. */
export type CalendarDirectRead = (
  range: CalendarOccurrenceQueryRange,
  signal: AbortSignal
) => Promise<CalendarOccurrencesData>;

type CacheOutcome = Result<CalendarRangeRead, unknown>;

type CacheFailure = {
  answered: false;
  fallback: CalendarCacheFallback;
  error?: unknown;
  /** What an older cache holds, for when the server cannot answer either. */
  older?: CalendarOccurrencesData;
  /** A starting host's read once it answers, for when the server cannot. */
  later?: (stop?: AbortSignal) => Promise<CalendarRangeRead>;
};

type CacheAnswer =
  | { answered: true; data: CalendarOccurrencesData }
  | CacheFailure;

type Contender =
  | { from: 'cache'; outcome: CacheOutcome }
  | { from: 'direct'; result: Result<CalendarOccurrencesData, unknown> };

type TraceSpan = Pick<Span, 'setAttr' | 'event'> & Partial<Pick<Span, 'run'>>;

type CatchUpSource = Pick<CalendarSyncController, 'caughtUp' | 'catchUp'>;

/**
 * Visible time a viewport whose server read failed still waits for the cache
 * path: the host's request bound. The path can also wait on a coverage commit
 * or a write acknowledgement, which the host leaves unbounded.
 */
const CACHE_AFTER_DIRECT_FAILURE_MS = 10_000;

/** The server read took longer than `DIRECT_READ_DEADLINE_MS` of visible time. */
class DirectReadTimeout extends Error {
  constructor() {
    super('Calendar server read timed out');
    this.name = 'DirectReadTimeout';
  }
}

/** A bounded name for a cache failure; its message never leaves. */
function cacheFailureKind(
  error: unknown
): CacheResponseErrorCode | CacheErrorCode {
  if (
    error instanceof Error &&
    'errorCode' in error &&
    isCacheResponseErrorCode(error.errorCode)
  )
    return error.errorCode;
  return classifyCacheError(error);
}

/**
 * A bounded name for a failed viewport read, for its span: a refusal's code,
 * the HTTP status, `graphql`, `network` or `timed-out` for the server read,
 * else the cache's failure kind. What the server said never leaves.
 */
export function readFailureKind(error: unknown): string {
  if (error instanceof DirectReadTimeout) return 'timed-out';
  if (error instanceof ThrownResultError)
    return error.errors[0]?.code ?? 'refused';
  if (error instanceof CombinedError) {
    const status = error.response?.status;
    if (status != null && status >= 400) return `http-${status}`;
    return error.graphQLErrors.length > 0 ? 'graphql' : 'network';
  }
  return cacheFailureKind(error);
}

function cacheAnswer(outcome: CacheOutcome): CacheAnswer {
  if (outcome.isErr()) {
    // urql reports a failed request, offline or refused by the server, as a
    // combined error; anything else came from the cache.
    const fallback =
      outcome.error instanceof CombinedError ? 'fetch-error' : 'cache-error';
    return { answered: false, fallback, error: outcome.error };
  }
  return match(outcome.value)
    .with(
      { kind: 'range' },
      ({ data }): CacheAnswer => ({
        answered: true,
        data,
      })
    )
    .with(
      { kind: 'behind' },
      ({ older }): CacheAnswer => ({
        answered: false,
        fallback: 'behind',
        ...(older ? { older } : {}),
      })
    )
    .with(
      { kind: 'unsupported' },
      (): CacheAnswer => ({ answered: false, fallback: 'unsupported' })
    )
    .with(
      { kind: 'not-ready' },
      ({ later }): CacheAnswer => ({
        answered: false,
        fallback: 'not-ready',
        later,
      })
    )
    .exhaustive(
      (): CacheAnswer => ({ answered: false, fallback: 'cache-error' })
    );
}

/** The summary's source for a server answer, by why the cache gave none. */
function directSource(fallback: CalendarCacheFallback): ReadSource {
  return match(fallback)
    .with('deadline', 'not-ready', 'behind', (): ReadSource => 'direct')
    .with('unsupported', (): ReadSource => 'no-cache')
    .with('cache-error', 'fetch-error', (): ReadSource => 'cache-error')
    .exhaustive((): ReadSource => 'direct');
}

/**
 * One viewport read: when it began, and where its outcomes go. A read its
 * query cancelled has none: it answers nothing, and its server read was
 * stopped, not failed.
 */
class ViewportRead {
  private readonly startedAt = performance.now();
  /** Visible time since the read began, which the deadline counts. */
  private readonly visible = visibleStopwatch();

  constructor(
    private readonly span: TraceSpan,
    private readonly signal?: AbortSignal
  ) {}

  private record(outcome: ReadOutcome): void {
    recordCacheRead(this.span, 'calendar', outcome);
  }

  /** Throws the signal's reason once the query cancelled the read. */
  private ready(source: ReadSource, reason?: ReadReason): void {
    this.signal?.throwIfAborted();
    this.record({
      kind: 'ready',
      source,
      waitedMs: this.visible.elapsedMs(),
      elapsedMs: performance.now() - this.startedAt,
      ...(reason ? { reason } : {}),
    });
  }

  fromCache(data: CalendarOccurrencesData): CalendarViewportRead {
    this.span.setAttr('calendar.read.source', 'cache');
    this.span.setAttr('calendar.read.outcome', 'cache');
    this.ready('cache');
    return { source: 'cache', data };
  }

  /** Offline, an older cache still beats no week at all. */
  fromOlderCache(data: CalendarOccurrencesData): CalendarViewportRead {
    this.span.setAttr('calendar.read.source', 'cache');
    this.span.setAttr('calendar.read.older_cache', true);
    this.span.setAttr('calendar.read.outcome', 'older_cache');
    this.ready('cache', 'older');
    return { source: 'cache', data };
  }

  fromServer(
    data: CalendarOccurrencesData,
    fallback: CalendarCacheFallback
  ): CalendarViewportRead {
    this.span.setAttr('calendar.read.outcome', 'direct');
    this.ready(directSource(fallback), fallback);
    return { source: 'direct', data, fallback };
  }

  /** Visible time spent waiting before the read ended. */
  waitedMs(): number {
    return this.visible.elapsedMs();
  }

  /** Stops counting visible time, answered or not. */
  end(): void {
    this.visible.stop();
  }

  directStarted(): void {
    this.record({ kind: 'direct', event: 'started' });
  }

  directFailed(timedOut: boolean): void {
    if (this.signal?.aborted) return;
    this.record({ kind: 'direct', event: timedOut ? 'timed-out' : 'failed' });
  }

  cacheWon(): void {
    if (this.signal?.aborted) return;
    this.record({ kind: 'direct', event: 'cache-won' });
  }

  /** Why the server is read; a later reason replaces an earlier one. */
  fellBack(fallback: CalendarCacheFallback, error?: unknown): void {
    this.span.setAttr('calendar.read.source', 'direct');
    this.span.setAttr('calendar.read.fallback_reason', fallback);
    if (
      fallback !== 'cache-error' &&
      fallback !== 'deadline' &&
      fallback !== 'behind'
    )
      return;
    const cacheError =
      fallback === 'cache-error' ? cacheFailureKind(error) : undefined;
    if (cacheError) this.span.setAttr('calendar.read.cache_error', cacheError);
    // Startup, old engines and failed fetches are expected; these mean the
    // cache stopped answering. The read summary counts every outcome; this
    // warning keeps the count comparable with builds that predate it.
    Telemetry.warn('calendar.occurrences.cache_fallback', {
      'calendar.read.fallback_reason': fallback,
      ...(cacheError ? { 'calendar.read.cache_error': cacheError } : {}),
    });
  }
}

/** The cache path's outcome, or the signal's reason once the query cancels. */
function cacheUntilAborted(
  cache: PromiseLike<CacheOutcome>,
  signal?: AbortSignal
): PromiseLike<CacheOutcome> {
  return signal ? untilAborted(Promise.resolve(cache), signal) : cache;
}

/**
 * Starts the server read, aborted with the query, once the cache answers, or
 * after `DIRECT_READ_DEADLINE_MS` of visible time: a request that never answers
 * must not hold the viewport, or its span, open.
 */
export function startDirectRead(
  direct: CalendarDirectRead,
  range: CalendarOccurrenceQueryRange,
  signal?: AbortSignal,
  parent?: Pick<Span, 'run'>
) {
  const controller = new AbortController();
  const abort = () => controller.abort(signal?.reason);
  signal?.addEventListener('abort', abort, { once: true });
  let timedOut = false;
  const cancelDeadline = visibleTimeout(() => {
    timedOut = true;
    controller.abort(new DirectReadTimeout());
  }, DIRECT_READ_DEADLINE_MS);
  const answer = async () => {
    try {
      const request = () => direct(range, controller.signal);
      return await (parent ? parent.run(request) : request());
    } finally {
      cancelDeadline();
    }
  };
  return {
    result: ResultAsync.fromPromise(answer(), (error) => error),
    timedOut: () => timedOut,
    cancel: () => controller.abort(),
    release: () => {
      cancelDeadline();
      signal?.removeEventListener('abort', abort);
    },
  };
}

/** The server read beside the cache path, recorded as started. */
function serverRead(
  read: ViewportRead,
  direct: CalendarDirectRead,
  range: CalendarOccurrenceQueryRange,
  signal?: AbortSignal,
  span?: TraceSpan
) {
  read.directStarted();
  const parent =
    span && typeof span.run === 'function'
      ? { run: span.run.bind(span) }
      : undefined;
  return startDirectRead(direct, range, signal, parent);
}

/**
 * A cache path past an expired startup, followed to the host's answer; it
 * reads nothing more once `stop` aborts.
 */
async function pastStartup(
  cache: PromiseLike<CacheOutcome>,
  stop: AbortSignal
): Promise<CacheOutcome> {
  const outcome = await cache;
  if (outcome.isErr() || outcome.value.kind !== 'not-ready') return outcome;
  return ResultAsync.fromPromise(outcome.value.later(stop), (error) => error);
}

/**
 * The cache path's answer after the server read failed (offline), when it
 * gives one within `CACHE_AFTER_DIRECT_FAILURE_MS` of visible time. Once the
 * wait ends, however it ends, `stop` aborts: the cache path, a ready host's
 * or a starting host's late answer, brings nothing forward and fetches
 * nothing.
 */
async function lateCacheAnswer(
  read: ViewportRead,
  cache: PromiseLike<CacheOutcome>,
  stop: AbortController,
  signal?: AbortSignal
): Promise<CalendarViewportRead | undefined> {
  let late: CacheOutcome | 'deadline';
  try {
    late = await withinReadDeadline(
      cacheUntilAborted(pastStartup(cache, stop.signal), signal),
      CACHE_AFTER_DIRECT_FAILURE_MS
    );
  } finally {
    stop.abort();
  }
  if (late === 'deadline') return undefined;
  const answer = cacheAnswer(late);
  if (answer.answered) return read.fromCache(answer.data);
  if (answer.older) return read.fromOlderCache(answer.older);
  return undefined;
}

/** The server's answer to a read the cache answered that it cannot serve. */
async function serverInstead(
  read: ViewportRead,
  failure: CacheFailure,
  direct: {
    result: Result<CalendarOccurrencesData, unknown>;
    timedOut: boolean;
  },
  stop: AbortController,
  signal?: AbortSignal
): Promise<CalendarViewportRead> {
  const { result } = direct;
  if (result.isOk()) return read.fromServer(result.value, failure.fallback);
  read.directFailed(direct.timedOut);
  if (failure.older) return read.fromOlderCache(failure.older);
  if (failure.later && !signal?.aborted) {
    const { later } = failure;
    const answer = await lateCacheAnswer(
      read,
      okAsync<CalendarRangeRead, unknown>({ kind: 'not-ready', later }),
      stop,
      signal
    );
    if (answer) return answer;
  }
  throw result.error;
}

/**
 * Past the deadline, the server read goes out beside the still-running cache
 * path and the first to answer wins. The cache path keeps running either way,
 * so a slow one still records the week and the cache catches up, unless
 * `dropFill` ends it once the server answers. When the server read fails
 * (offline), the cache path is the only source left, so the read waits for it,
 * up to `CACHE_AFTER_DIRECT_FAILURE_MS` of visible time, and then `stop` ends
 * the cache path.
 */
async function raceCacheWithServer(
  read: ViewportRead,
  cache: PromiseLike<CacheOutcome>,
  range: CalendarOccurrenceQueryRange,
  options: {
    direct: CalendarDirectRead;
    fallback: 'deadline' | 'not-ready';
    stop: AbortController;
    signal?: AbortSignal;
    span?: TraceSpan;
    dropFill?: boolean;
  }
): Promise<CalendarViewportRead> {
  const { signal, stop } = options;
  if (signal?.aborted) throw signal.reason;
  const direct = serverRead(read, options.direct, range, signal, options.span);
  try {
    const first = await Promise.race<Contender>([
      (async (): Promise<Contender> => ({
        from: 'cache',
        outcome: await cache,
      }))(),
      (async (): Promise<Contender> => ({
        from: 'direct',
        result: await direct.result,
      }))(),
    ]);
    if (first.from === 'cache') {
      const answer = cacheAnswer(first.outcome);
      if (answer.answered) {
        direct.cancel();
        read.cacheWon();
        return read.fromCache(answer.data);
      }
      // The cache gave up after all: its own reason explains the server read.
      read.fellBack(answer.fallback, answer.error);
      const result = await direct.result;
      return await serverInstead(
        read,
        answer,
        { result, timedOut: direct.timedOut() },
        stop,
        signal
      );
    }
    if (first.result.isOk()) {
      if (options.dropFill) stop.abort();
      read.fellBack(options.fallback);
      return read.fromServer(first.result.value, options.fallback);
    }
    if (signal?.aborted) throw first.result.error;
    read.directFailed(direct.timedOut());
    const late = await lateCacheAnswer(read, cache, stop, signal);
    if (late) return late;
    read.fellBack(options.fallback);
    throw first.result.error;
  } finally {
    direct.release();
  }
}

/**
 * Reads a viewport through the cache, or from the server whenever the cache
 * cannot answer, under the cache read policy (`queries/cache-read.ts`). A
 * cache answer that is a failure (a starting or unsupported engine, a refused
 * or timed-out cache request, a cache that cannot be brought forward) reads
 * the server at once. A cache path still running after a second of visible
 * time (a read, coverage commit or write acknowledgement waiting on an owner
 * change) gets a server read beside it. A healthy cache answers first and
 * nothing reads the server.
 */
export async function readCalendarViewport(
  host: Pick<
    CacheHost,
    | 'calendarRange'
    | 'calendarCommit'
    | 'readRecordsByKeys'
    | 'disabled'
    | 'isReady'
    | 'whenReady'
  >,
  range: CalendarOccurrenceQueryRange,
  options: {
    direct: CalendarDirectRead;
    span: TraceSpan;
    signal?: AbortSignal;
    fetchPage?: FetchCalendarOccurrencePage;
    /** Brings the cache forward after a server answer or a change notice. */
    sync?: CatchUpSource;
    /**
     * A reread a change in the cache started, of a week on screen: it waits
     * for the cache instead of racing the server (`waitForCache`).
     */
    waitForCache?: boolean;
    /** A host whose engine has not opened reads the server at once. */
    skipUnopened?: boolean;
    /**
     * A server answer that beats the cache ends the cache path, so the week
     * it was fetching is not written into the cache as well.
     */
    dropFillOnServerAnswer?: boolean;
  }
): Promise<CalendarViewportRead> {
  const { span, signal } = options;
  span.setAttr('calendar.cache.host_ready', cacheHostOpen(host));
  span.setAttr('calendar.cache.answered', calendarCacheAnswered(host));
  const read = new ViewportRead(span, signal);
  try {
    return await readThroughCache(host, range, options, read);
  } catch (error) {
    span.setAttr('cache_read.waited_ms', read.waitedMs());
    span.setAttr(
      'calendar.read.outcome',
      signal?.aborted ? 'cancelled' : 'failed'
    );
    throw error;
  } finally {
    read.end();
  }
}

/** The viewport read itself, from the cache within the deadline or the server. */
async function readThroughCache(
  host: Pick<
    CacheHost,
    | 'calendarRange'
    | 'calendarCommit'
    | 'readRecordsByKeys'
    | 'disabled'
    | 'isReady'
    | 'whenReady'
  >,
  range: CalendarOccurrenceQueryRange,
  options: Parameters<typeof readCalendarViewport>[2],
  read: ViewportRead
): Promise<CalendarViewportRead> {
  const { signal } = options;
  // A cancelled query reads nothing, not even the cache.
  if (signal?.aborted) throw signal.reason;
  // The cache path stops with the query, and once the viewport stops waiting
  // for it after the server failed. A server answer leaves it running, so it
  // still records the week. It follows the query's signal, also while a
  // starting host's late answer reads on, until the viewport read returns:
  // a query's signal does not abort after its read has.
  const stop = new AbortController();
  const following = new AbortController();
  signal?.addEventListener('abort', () => stop.abort(signal.reason), {
    once: true,
    signal: following.signal,
  });
  // The read waits on the query's signal only while it runs: a startup read
  // other viewports share can outlive it.
  const waiting = signal && anyAbortSignal([signal, following.signal]);
  try {
    return await readFollowingCache(
      host,
      range,
      { ...options, ...(waiting ? { signal: waiting } : {}) },
      read,
      stop
    );
  } finally {
    following.abort();
  }
}

/** Why a cache path still running at a deadline gave no answer. */
function startupFallback(
  host: Pick<CacheHost, 'calendarRange'>
): 'deadline' | 'not-ready' {
  // A host that has never answered a calendar read is still starting.
  return calendarCacheAnswered(host) ? 'deadline' : 'not-ready';
}

/** The viewport read along the cache path that `stop` ends. */
async function readFollowingCache(
  host: Pick<
    CacheHost,
    | 'calendarRange'
    | 'calendarCommit'
    | 'readRecordsByKeys'
    | 'disabled'
    | 'isReady'
    | 'whenReady'
  >,
  range: CalendarOccurrenceQueryRange,
  options: Parameters<typeof readCalendarViewport>[2],
  read: ViewportRead,
  stop: AbortController
): Promise<CalendarViewportRead> {
  const { span, signal } = options;
  const cache = ResultAsync.fromPromise(
    readCalendarRange(host, range, {
      signal: stop.signal,
      span,
      ...(options.fetchPage ? { fetchPage: options.fetchPage } : {}),
      ...(options.sync ? { sync: options.sync } : {}),
      ...(options.skipUnopened ? { skipUnopened: true } : {}),
    }),
    (error) => error
  );
  if (options.waitForCache) {
    return waitForCache(host, read, cache, range, options, stop);
  }
  // A cancelled query stops waiting, also on a startup read other viewports
  // share, which its signal does not reach.
  const first = await withinReadDeadline(cacheUntilAborted(cache, signal));
  span.setAttr('calendar.read.deadline_exceeded', first === 'deadline');
  if (first === 'deadline') {
    return raceCacheWithServer(read, cache, range, {
      direct: options.direct,
      fallback: startupFallback(host),
      stop,
      span,
      ...(signal ? { signal } : {}),
      ...(options.dropFillOnServerAnswer ? { dropFill: true } : {}),
    });
  }
  const answer = cacheAnswer(first);
  if (answer.answered) return read.fromCache(answer.data);
  return serverAlone(read, answer, range, options, stop);
}

/**
 * A reread a change in the cache started, of a week on screen. The change is
 * in the cache, so the read waits for the cache path, a starting host's late
 * answer too, for up to `CACHE_AFTER_DIRECT_FAILURE_MS` of visible time,
 * rather than racing the server: a server answer would leave the cache behind
 * the week it shows, and the cache path's catch-up would commit the next
 * change. A cache that fails, or gives no answer in that time, reads the
 * server alone, with the cache path ended: it starts no further delta, fetch
 * or read of the week (a delta another read already runs can still commit).
 */
async function waitForCache(
  host: Pick<CacheHost, 'calendarRange'>,
  read: ViewportRead,
  cache: PromiseLike<CacheOutcome>,
  range: CalendarOccurrenceQueryRange,
  options: Parameters<typeof readCalendarViewport>[2],
  stop: AbortController
): Promise<CalendarViewportRead> {
  const { span, signal } = options;
  span.setAttr('calendar.read.waits_for_cache', true);
  const outcome = await withinReadDeadline(
    cacheUntilAborted(pastStartup(cache, stop.signal), signal),
    CACHE_AFTER_DIRECT_FAILURE_MS
  );
  span.setAttr('calendar.read.deadline_exceeded', outcome === 'deadline');
  if (outcome === 'deadline') {
    stop.abort();
    const failure: CacheFailure = {
      answered: false,
      fallback: startupFallback(host),
    };
    return serverAlone(read, failure, range, options, stop);
  }
  const answer = cacheAnswer(outcome);
  if (answer.answered) return read.fromCache(answer.data);
  return serverAlone(read, answer, range, options, stop);
}

/** The server's answer for a week the cache did not answer. */
async function serverAlone(
  read: ViewportRead,
  answer: CacheFailure,
  range: CalendarOccurrenceQueryRange,
  options: Parameters<typeof readCalendarViewport>[2],
  stop: AbortController
): Promise<CalendarViewportRead> {
  const { signal } = options;
  if (signal?.aborted) throw answer.error ?? signal.reason;
  read.fellBack(answer.fallback, answer.error);
  const direct = serverRead(read, options.direct, range, signal, options.span);
  try {
    const result = await direct.result;
    if (signal?.aborted) throw signal.reason;
    return await serverInstead(
      read,
      answer,
      { result, timedOut: direct.timedOut() },
      stop,
      signal
    );
  } finally {
    direct.release();
  }
}
