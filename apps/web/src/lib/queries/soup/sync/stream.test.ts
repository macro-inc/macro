import type {
  SyncJudgment,
  SyncRunOutcome,
  SyncRunResult,
} from '@graphql-cache/sync-protocol';
import * as Effect from 'effect/Effect';
import * as Exit from 'effect/Exit';
import * as Fiber from 'effect/Fiber';
import * as Option from 'effect/Option';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { nextSecondPassStream, SECOND_PASS_STREAM } from './policy';
import type { SyncStreamStart } from './start-stream';
import { runStreamedSyncUntilDone } from './stream';

const startSyncStream = vi.hoisted(() => vi.fn());
vi.mock('./start-stream', () => ({ startSyncStream }));

type RecordedSpan = {
  name: string;
  attributes: Record<string, unknown>;
  failed: boolean;
  ended: boolean;
};
const spans = vi.hoisted((): RecordedSpan[] => []);
const telemetry = vi.hoisted(() => ({ broken: false, warn: vi.fn() }));
vi.mock('@macro-inc/observability', () => ({
  Telemetry: {
    warn: telemetry.warn,
    error: () => {},
    span: (name: string) => {
      if (telemetry.broken) throw new Error('telemetry is down');
      const span: RecordedSpan = {
        name,
        attributes: {},
        failed: false,
        ended: false,
      };
      spans.push(span);
      return {
        setAttr: (key: string, value: unknown) => {
          span.attributes[key] = value;
        },
        injectTraceHeaders: (headers: Record<string, string>) => {
          headers.traceparent = `trace-of-span-${spans.indexOf(span)}`;
        },
        error: () => {
          span.failed = true;
        },
        end: () => {
          span.ended = true;
        },
        run: <T>(operation: () => T) => operation(),
      };
    },
  },
}));

const complete: SyncRunOutcome = {
  ok: true,
  result: { reason: 'complete', durationMs: 5, bytes: 10, lanes: [] },
};
const chunked: SyncRunOutcome = {
  ok: true,
  result: { reason: 'maxPages', durationMs: 5, bytes: 10, lanes: [] },
};
const failing: SyncRunOutcome = {
  ok: false,
  failure: { kind: 'http', status: 500 },
};
/** Past a stream's five retries (2 + 4 + 8 + 16 + 32 s). */
const PAST_RETRIES_MS = 63_000;

function fakeHost() {
  return {
    platform: 'browser' as const,
    start: vi.fn(),
    stop: vi.fn(async () => {}),
    fence: vi.fn(async () => {}),
    lanes: vi.fn(async () => []),
  };
}

/** A stream that runs until the host's run is stopped (its signal aborts). */
const stoppable = (
  _host: unknown,
  _start: unknown,
  _headers: unknown,
  signal: AbortSignal
) =>
  new Promise<SyncRunOutcome>((resolve) =>
    signal.addEventListener('abort', () =>
      resolve({ ok: false, failure: { kind: 'aborted' } })
    )
  );

/** A stream that runs until the host's run is stopped, having written
 * `partial`. */
const stoppableAfter =
  (partial: SyncRunResult) =>
  (_host: unknown, _start: unknown, _headers: unknown, signal: AbortSignal) =>
    new Promise<SyncRunOutcome>((resolve) =>
      signal.addEventListener('abort', () =>
        resolve({ ok: false, failure: { kind: 'aborted' }, partial })
      )
    );

/** What each stream asked for. */
const starts = (): SyncStreamStart[] =>
  startSyncStream.mock.calls.map(([, start]) => start);
const passes = () => starts().map((start) => start.pass);

const passSpans = () =>
  spans.filter((span) => span.name === 'graphql_cache.sync.pass');
const streamSpans = () =>
  spans.filter((span) => span.name === 'graphql_cache.sync.stream');

const sync = (host = fakeHost()) => runStreamedSyncUntilDone(host, true);

/** What a sync that gave up failed with. */
const errorOf = (exit: Exit.Exit<void, unknown>) =>
  Option.getOrUndefined(Exit.findErrorOption(exit));

/** Advances fake time until `promise` settles, for at most `seconds`. */
async function settle<T>(promise: Promise<T>, seconds = 100): Promise<T> {
  let done = false;
  promise.then(
    () => {
      done = true;
    },
    () => {
      done = true;
    }
  );
  for (let step = 0; step < seconds && !done; step += 1) {
    await vi.advanceTimersByTimeAsync(1_000);
  }
  return promise;
}

/** Starts `effect` and lets it run until timers settle. */
async function start(effect: Effect.Effect<void, unknown>) {
  const fiber = Effect.runFork(effect);
  await vi.advanceTimersByTimeAsync(0);
  return fiber;
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime('2026-11-02T12:00:00.000Z');
  // The middle of the resume pause's spread: exactly 60 s, then 120 s.
  vi.spyOn(Math, 'random').mockReturnValue(0.5);
  startSyncStream.mockReset();
  spans.length = 0;
  telemetry.broken = false;
  telemetry.warn.mockReset();
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe('runStreamedSyncUntilDone', () => {
  it('runs the first pass, then second-pass chunks until one completes', async () => {
    startSyncStream
      .mockResolvedValueOnce(complete)
      .mockResolvedValueOnce(chunked)
      .mockResolvedValueOnce(complete);
    const host = fakeHost();
    await settle(Effect.runPromise(sync(host)));
    const calendar = { timeZone: expect.any(String) };
    // Every stream names its sync and its place in it for the server.
    const client = (stream: number) => ({
      session: expect.stringMatching(/^[0-9a-f-]{36}$/),
      stream,
      platform: 'browser',
    });
    expect(starts()).toEqual([
      {
        pass: 'first',
        calendar,
        completedSince: '2026-11-02T12:00:00.000Z',
        client: client(0),
      },
      {
        pass: 'second',
        calendar,
        completedSince: '2026-11-02T12:00:00.000Z',
        maxPages: 20,
        client: client(1),
      },
      {
        pass: 'second',
        calendar,
        completedSince: '2026-11-02T12:00:00.000Z',
        maxPages: 20,
        client: client(2),
      },
    ]);
    expect(new Set(starts().map((start) => start.client?.session)).size).toBe(
      1
    );
    expect(host.stop).not.toHaveBeenCalled();
  });

  it('asks for no calendar windows while calendars read REST', async () => {
    startSyncStream.mockResolvedValue(complete);
    await settle(
      Effect.runPromise(runStreamedSyncUntilDone(fakeHost(), false))
    );
    expect(starts().map((start) => 'calendar' in start)).toEqual([
      false,
      false,
    ]);
  });

  it('stops the host run it interrupts, so a run not yet started never starts', async () => {
    startSyncStream.mockReturnValue(new Promise(() => {}));
    const host = fakeHost();
    const fiber = await start(sync(host));
    const signal: AbortSignal = startSyncStream.mock.calls[0]?.[3];
    expect(signal.aborted).toBe(false);
    await Effect.runPromise(Fiber.interrupt(fiber));
    expect(signal.aborted).toBe(true);
    expect(host.stop).toHaveBeenCalledOnce();
    expect(passSpans()).toEqual([
      expect.objectContaining({
        failed: false,
        attributes: expect.objectContaining({
          'cache.sync_pass': 'first',
          'cache.sync_outcome': 'interrupted',
        }),
      }),
    ]);
  });

  it('drops the time box of a stream it interrupts, so it cannot stop a later run', async () => {
    // The host never settles the second-pass stream, even once stopped.
    startSyncStream
      .mockResolvedValueOnce(complete)
      .mockReturnValueOnce(new Promise(() => {}));
    const host = fakeHost();
    const fiber = await start(sync(host));
    expect(passes()).toEqual(['first', 'second']);
    await vi.advanceTimersByTimeAsync(10_000);
    await Effect.runPromise(Fiber.interrupt(fiber));
    expect(host.stop).toHaveBeenCalledOnce();
    await vi.advanceTimersByTimeAsync(60_000);
    expect(host.stop).toHaveBeenCalledOnce();
  });

  it('starts nothing more once interrupted during the second-pass pause', async () => {
    startSyncStream
      .mockResolvedValueOnce(complete)
      .mockResolvedValueOnce(chunked);
    const host = fakeHost();
    const fiber = await start(sync(host));
    expect(passes()).toEqual(['first', 'second']);
    await Effect.runPromise(Fiber.interrupt(fiber));
    await vi.advanceTimersByTimeAsync(60_000);
    expect(passes()).toEqual(['first', 'second']);
    // No run was in progress, so nothing needed stopping.
    expect(host.stop).not.toHaveBeenCalled();
  });

  it('sizes each second-pass stream from what the previous one wrote, a stopped one included', async () => {
    const paced: SyncRunOutcome = {
      ok: true,
      result: {
        reason: 'maxPages',
        durationMs: 1_000,
        bytes: 1024 * 1024,
        lanes: [
          {
            id: 'email-content',
            pages: 20,
            items: 100,
            writeMs: 900,
            done: false,
          },
        ],
      },
    };
    startSyncStream
      .mockResolvedValueOnce(complete)
      .mockResolvedValueOnce(paced)
      // Runs past `stopAfterMs` having written 30 pages in 30 s.
      .mockImplementationOnce(
        stoppableAfter({
          reason: 'maxPages',
          durationMs: 30_000,
          bytes: 1024 * 1024,
          lanes: [
            {
              id: 'email-content',
              pages: 30,
              items: 150,
              writeMs: 20_000,
              done: false,
            },
          ],
        })
      )
      .mockResolvedValueOnce(complete);
    const host = fakeHost();
    await settle(Effect.runPromise(sync(host)));
    expect(starts().map((start) => start.maxPages)).toEqual([
      undefined,
      20,
      // 20 pages in 1 s fit 300 pages in 15 s (bytes allow 640).
      300,
      // 30 pages in 30 s fit 15 in 15 s.
      15,
    ]);
    expect(host.stop).toHaveBeenCalledOnce();
  });

  it('leaves the next stream unboxed after one stopped before its first page', async () => {
    const slow = Promise.withResolvers<SyncRunOutcome>();
    startSyncStream
      .mockResolvedValueOnce(complete)
      // Waits on the server past `stopAfterMs`: stopped with nothing written.
      .mockImplementationOnce(stoppable)
      .mockReturnValueOnce(slow.promise);
    const host = fakeHost();
    const fiber = await start(sync(host));
    await vi.advanceTimersByTimeAsync(30_000 + SECOND_PASS_STREAM.pauseMs);
    expect(starts().map((start) => start.maxPages)).toEqual([
      undefined,
      20,
      20,
    ]);
    // The next stream waits as long as the server takes, then completes.
    await vi.advanceTimersByTimeAsync(60_000);
    const signal: AbortSignal = startSyncStream.mock.calls[2]?.[3];
    expect(signal.aborted).toBe(false);
    slow.resolve(complete);
    await Effect.runPromise(Fiber.join(fiber));
    expect(host.stop).toHaveBeenCalledOnce();
  });

  it('grows an unboxed stream for a calendar window it cannot resume', async () => {
    const window = Promise.withResolvers<SyncRunOutcome>();
    startSyncStream
      .mockResolvedValueOnce(complete)
      // Cut inside a far calendar window, which the next stream starts over.
      .mockResolvedValueOnce({
        ok: true,
        result: {
          reason: 'maxPages',
          durationMs: 10_000,
          bytes: 1024,
          lanes: [
            { id: 'core-rest', pages: 0, items: 0, writeMs: 0, done: false },
            {
              id: 'calendar-far-3',
              pages: 20,
              items: 2_000,
              writeMs: 9_000,
              done: false,
            },
          ],
        },
      })
      .mockReturnValueOnce(window.promise);
    const host = fakeHost();
    const fiber = await start(sync(host));
    await vi.advanceTimersByTimeAsync(SECOND_PASS_STREAM.pauseMs + 60_000);
    window.resolve(complete);
    await Effect.runPromise(Fiber.join(fiber));
    // Its rate fits 30 pages in 15 s; twice what it asked for is more.
    expect(starts().map((start) => start.maxPages)).toEqual([
      undefined,
      20,
      40,
    ]);
    expect(host.stop).not.toHaveBeenCalled();
  });

  it('stops a pass whose streams keep ending without a page, and pages after three such stops', async () => {
    const empty: SyncRunOutcome = {
      ok: true,
      result: { reason: 'deadline', durationMs: 300_000, bytes: 0, lanes: [] },
    };
    startSyncStream.mockResolvedValueOnce(complete).mockResolvedValue(empty);
    const exit = await settle(Effect.runPromiseExit(sync()), 600);
    expect(errorOf(exit)).toEqual({ fallback: 'repeated_stops' });
    // The first pass, then three times three empty second-pass streams.
    expect(passes()).toEqual(['first', ...Array(9).fill('second')]);
    expect(
      passSpans().map((span) => span.attributes['cache.sync_outcome'])
    ).toEqual(['complete', 'no_pages', 'no_pages', 'no_pages']);
  });

  it('resumes a first pass the server ended early before the second pass', async () => {
    startSyncStream
      .mockResolvedValueOnce(chunked)
      .mockResolvedValueOnce(complete)
      .mockResolvedValueOnce(complete);
    await settle(Effect.runPromise(sync()));
    expect(passes()).toEqual(['first', 'first', 'second']);
  });

  it('runs the first pass once more when a listing found records its lanes never delivered', async () => {
    const refetch: SyncRunOutcome = {
      ok: true,
      result: { ...complete.result, refetch: true },
    };
    // The second stream asks again; one extra stream is all a pass makes.
    startSyncStream
      .mockResolvedValueOnce(refetch)
      .mockResolvedValueOnce(refetch)
      .mockResolvedValueOnce(complete);
    await settle(Effect.runPromise(sync()));
    expect(passes()).toEqual(['first', 'first', 'second']);
  });

  it('waits out a busy server without spending retries', async () => {
    startSyncStream.mockResolvedValueOnce(complete);
    // More busy answers than a failing stream gets retries.
    for (const status of [503, 503, 429, 409, 503, 503, 503]) {
      startSyncStream.mockResolvedValueOnce({
        ok: false,
        failure: { kind: 'http', status },
      });
    }
    startSyncStream.mockResolvedValueOnce(complete);
    await settle(Effect.runPromise(sync()), 300);
    expect(startSyncStream).toHaveBeenCalledTimes(9);
  });

  it("waits as long as a busy server's Retry-After asks, up to five minutes", async () => {
    startSyncStream.mockResolvedValueOnce(complete).mockResolvedValueOnce({
      ok: false,
      failure: { kind: 'http', status: 429, retryAfterMs: 4 * 60_000 },
    });
    startSyncStream.mockResolvedValueOnce(complete);
    const run = Effect.runPromise(sync());
    await settle(
      new Promise((resolve) => setTimeout(resolve, 3 * 60_000)),
      3 * 60
    );
    expect(startSyncStream).toHaveBeenCalledTimes(2);
    await settle(run, 120);
    expect(startSyncStream).toHaveBeenCalledTimes(3);
  });

  it('pages instead once the server stays busy for over five minutes', async () => {
    startSyncStream.mockResolvedValueOnce(complete).mockResolvedValue({
      ok: false,
      failure: { kind: 'http', status: 503 },
    });
    const exit = await settle(Effect.runPromiseExit(sync()), 600);
    expect(errorOf(exit)).toEqual({ fallback: 'busy_too_long' });
    // The first pass, then asked at 0, 30, ... 300 s: another 30 s would
    // pass five minutes.
    expect(startSyncStream).toHaveBeenCalledTimes(12);
  });

  it('pages at once when the server asks to wait past five minutes', async () => {
    startSyncStream.mockResolvedValueOnce(complete).mockResolvedValue({
      ok: false,
      // The user's stream budget for the hour is spent: 20 minutes left.
      failure: { kind: 'http', status: 429, retryAfterMs: 20 * 60_000 },
    });
    const exit = await settle(Effect.runPromiseExit(sync()));
    expect(errorOf(exit)).toEqual({ fallback: 'busy_too_long' });
    expect(startSyncStream).toHaveBeenCalledTimes(2);
  });

  it('retries a failed stream with backoff, re-planning from saved state', async () => {
    startSyncStream
      .mockResolvedValueOnce(failing)
      .mockRejectedValueOnce(new Error('offline'))
      .mockResolvedValueOnce({ ok: false, failure: { kind: 'stalled' } })
      .mockResolvedValueOnce(complete)
      .mockResolvedValueOnce(complete);
    await settle(Effect.runPromise(sync()));
    expect(passes()).toEqual(['first', 'first', 'first', 'first', 'second']);
  });

  it('stops a run that holds the engine and asks again, spending no retry', async () => {
    const host = fakeHost();
    startSyncStream
      .mockResolvedValueOnce({ ok: false, failure: { kind: 'busy' } })
      .mockResolvedValueOnce({ ok: false, failure: { kind: 'busy' } })
      .mockResolvedValue(complete);
    await settle(Effect.runPromise(sync(host)));
    expect(passes()).toEqual(['first', 'first', 'first', 'second']);
    expect(host.stop).toHaveBeenCalledTimes(2);
    // Stopped before it asked again, so the next start found the engine free.
    expect(host.stop.mock.invocationCallOrder[1]).toBeLessThan(
      startSyncStream.mock.invocationCallOrder[2] ?? 0
    );
  });

  it('spends retries on an engine that stays busy after three stops', async () => {
    const host = fakeHost();
    startSyncStream.mockResolvedValue({ ok: false, failure: { kind: 'busy' } });
    const fiber = await start(sync(host));
    await vi.advanceTimersByTimeAsync(PAST_RETRIES_MS);
    // Three free asks, then the attempt and its five retries.
    expect(startSyncStream).toHaveBeenCalledTimes(4 + 5);
    expect(host.stop).toHaveBeenCalledTimes(3);
    await Effect.runPromise(Fiber.interrupt(fiber));
  });

  it('retries a stream the host stopped on its own', async () => {
    startSyncStream
      .mockResolvedValueOnce({ ok: false, failure: { kind: 'aborted' } })
      .mockResolvedValue(complete);
    await settle(Effect.runPromise(sync()));
    expect(passes()).toEqual(['first', 'first', 'second']);
  });

  it('retries a stream after a 401 rather than paging', async () => {
    startSyncStream
      .mockResolvedValueOnce({
        ok: false,
        failure: { kind: 'http', status: 401 },
      })
      .mockResolvedValue(complete);
    await settle(Effect.runPromise(sync()));
    expect(passes()).toEqual(['first', 'first', 'second']);
  });

  it('re-runs a failed first-pass lane, then leaves it for the next pass', async () => {
    const failed: SyncRunOutcome = {
      ok: true,
      result: {
        reason: 'complete',
        durationMs: 5,
        bytes: 10,
        lanes: [
          {
            id: 'tasks',
            pages: 0,
            items: 0,
            writeMs: 0,
            done: false,
            error: 'boom',
          },
        ],
      },
    };
    startSyncStream
      .mockResolvedValueOnce(failed)
      .mockResolvedValueOnce(failed)
      .mockResolvedValueOnce(failed)
      .mockResolvedValueOnce(complete);
    await settle(Effect.runPromise(sync()));
    // Each retry re-plans from saved state (lanes completed in this pass stay
    // out); the third failure ends the first pass and the second pass runs.
    expect(passes()).toEqual(['first', 'first', 'first', 'second']);
    expect(starts().some((start) => 'skipLanes' in start)).toBe(false);
    expect(telemetry.warn).toHaveBeenCalledWith(
      'graphql_cache.sync lane failed; it resumes next pass',
      { 'cache.sync_lane': 'tasks', 'cache.sync_lane_failures': 3 }
    );
  });

  it('keeps a failed second-pass lane going until it fails too often, then skips it', async () => {
    const failingLane = (reason: 'complete' | 'maxPages'): SyncRunOutcome => ({
      ok: true,
      result: {
        reason,
        durationMs: 1_000,
        bytes: 1024 * 1024,
        lanes: [
          {
            id: 'email-content',
            pages: 0,
            items: 0,
            writeMs: 0,
            done: false,
            error: 'boom',
          },
          {
            id: 'documents-rest',
            pages: 20,
            items: 100,
            writeMs: 900,
            done: false,
          },
        ],
      },
    });
    startSyncStream
      .mockResolvedValueOnce(complete)
      // Complete, but a lane failed for the first time: the pass carries on.
      .mockResolvedValueOnce(failingLane('complete'))
      .mockResolvedValueOnce(failingLane('maxPages'))
      .mockResolvedValueOnce(failingLane('maxPages'))
      .mockResolvedValueOnce(complete);
    await settle(Effect.runPromise(sync()));
    const skips = starts()
      .filter((start) => start.pass === 'second')
      .map((start) => start.skipLanes ?? []);
    // Failures 1 and 2 retry the lane; after the third it is left out.
    expect(skips).toEqual([[], [], [], ['email-content']]);
  });

  it('sends every stream the trace context of its own span', async () => {
    startSyncStream
      .mockResolvedValueOnce(failing)
      .mockResolvedValueOnce(complete)
      .mockResolvedValueOnce(complete);
    await settle(Effect.runPromise(sync()));
    const sent = startSyncStream.mock.calls.map(([, , headers]) => headers);
    expect(sent).toEqual(
      streamSpans().map((span) => ({
        traceparent: `trace-of-span-${spans.indexOf(span)}`,
      }))
    );
    expect(new Set(sent.map((headers) => headers.traceparent)).size).toBe(3);
    expect(streamSpans().every((span) => span.ended)).toBe(true);
  });

  it('syncs untraced when telemetry fails', async () => {
    telemetry.broken = true;
    startSyncStream.mockResolvedValue(complete);
    await settle(Effect.runPromise(sync()));
    expect(
      startSyncStream.mock.calls.map(([, start, headers]) => [
        start.pass,
        headers,
      ])
    ).toEqual([
      ['first', {}],
      ['second', {}],
    ]);
    expect(spans).toEqual([]);
  });

  it('records a pass with what its streams did, busy answers apart from failures', async () => {
    const page = { id: 'tasks', pages: 2, items: 700, writeMs: 40, done: true };
    startSyncStream
      .mockResolvedValueOnce({
        ok: false,
        failure: { kind: 'http', status: 503, retryAfterMs: 5_000 },
      })
      .mockRejectedValueOnce(new Error('offline'))
      .mockResolvedValueOnce({
        ok: true,
        result: {
          reason: 'complete',
          durationMs: 90,
          bytes: 4_000,
          lanes: [page],
        },
      })
      .mockResolvedValue(failing);
    const fiber = await start(sync());
    await vi.advanceTimersByTimeAsync(10_000 + PAST_RETRIES_MS);
    await Effect.runPromise(Fiber.interrupt(fiber));
    const [first, second] = passSpans();
    expect(first).toMatchObject({
      failed: false,
      ended: true,
      attributes: {
        'cache.sync_pass': 'first',
        'cache.sync_outcome': 'complete',
        'cache.sync_streams': 3,
        'cache.sync_busy_streams': 1,
        'cache.sync_failed_streams': 1,
        'cache.sync_pages': 2,
        'cache.sync_items': 700,
        'cache.sync_bytes': 4_000,
        'cache.sync_write_ms': 40,
      },
    });
    expect(second).toMatchObject({
      failed: true,
      attributes: {
        'cache.sync_pass': 'second',
        'cache.sync_outcome': 'http',
        'cache.sync_streams': 6,
        'cache.sync_failed_streams': 6,
      },
    });
    expect(second?.attributes['cache.sync_session']).toBe(
      first?.attributes['cache.sync_session']
    );
    // The busy stream says how long the server asked the pass to wait.
    expect(
      streamSpans()
        .map((span) => span.attributes['cache.sync_retry_after_ms'])
        .filter((wait) => wait !== undefined)
    ).toEqual([5_000]);
  });

  // 426: the sync protocol; 404, 405, 410: no stream endpoint; 400: the
  // request itself; 403, 413, 422: refusals a proxy or the server may add.
  it.each([426, 404, 405, 410, 400, 403, 413, 422])(
    'gives up at once, for the paged backfill, when the server answers %i',
    async (status) => {
      startSyncStream.mockResolvedValue({
        ok: false,
        failure: { kind: 'http', status },
      });
      const exit = await Effect.runPromiseExit(sync());
      expect(errorOf(exit)).toEqual({ fallback: 'server_refused', status });
      expect(startSyncStream).toHaveBeenCalledOnce();
    }
  );

  it('gives up at once when the host cannot stream', async () => {
    startSyncStream.mockResolvedValue({
      ok: false,
      failure: { kind: 'unsupported' },
    });
    const exit = await Effect.runPromiseExit(sync());
    expect(errorOf(exit)).toEqual({ fallback: 'host_unsupported' });
    expect(startSyncStream).toHaveBeenCalledOnce();
  });

  it('pages instead after the third stop in a row', async () => {
    startSyncStream.mockResolvedValue(failing);
    const exit = settle(Effect.runPromiseExit(sync()), 600);
    // Three times the attempt and its five retries, with the pauses after
    // the first two stops (60 s, 120 s) and no wait after the third.
    expect(errorOf(await exit)).toEqual({ fallback: 'repeated_stops' });
    expect(startSyncStream).toHaveBeenCalledTimes(18);
  });

  it('runs again once the pause after a stop runs out, resuming as often as it takes', async () => {
    startSyncStream.mockResolvedValue(failing);
    const fiber = await start(sync());
    await vi.advanceTimersByTimeAsync(PAST_RETRIES_MS);
    expect(startSyncStream).toHaveBeenCalledTimes(6);
    await vi.advanceTimersByTimeAsync(58_000);
    expect(startSyncStream).toHaveBeenCalledTimes(6);
    await vi.advanceTimersByTimeAsync(2_000);
    expect(startSyncStream).toHaveBeenCalledTimes(7);
    await vi.advanceTimersByTimeAsync(PAST_RETRIES_MS);
    expect(startSyncStream).toHaveBeenCalledTimes(12);
    startSyncStream.mockResolvedValue(complete);
    await vi.advanceTimersByTimeAsync(120_000);
    await Effect.runPromise(Fiber.join(fiber));

    expect(
      passSpans().map((span) => [
        span.attributes['cache.sync_pass'],
        span.attributes['cache.sync_outcome'],
        span.attributes['cache.sync_resumes'],
        span.attributes['cache.sync_resumed_by'],
      ])
    ).toEqual([
      ['first', 'http', 0, undefined],
      ['first', 'http', 1, 'timer'],
      ['first', 'complete', 2, 'timer'],
      ['second', 'complete', 2, 'timer'],
    ]);
  });

  it('resumes a stopped second pass where it stopped, without rerunning the first', async () => {
    startSyncStream.mockResolvedValueOnce(complete).mockResolvedValue(failing);
    const fiber = await start(sync());
    await vi.advanceTimersByTimeAsync(PAST_RETRIES_MS);
    expect(passes()).toEqual(['first', ...Array(6).fill('second')]);
    vi.setSystemTime('2026-11-02T12:10:00.000Z');
    startSyncStream.mockResolvedValue(complete);
    await vi.advanceTimersByTimeAsync(60_000);
    await Effect.runPromise(Fiber.join(fiber));
    expect(passes()).toEqual(['first', ...Array(7).fill('second')]);
    // The pass keeps its start: lanes it completed before the stop stay out.
    expect(starts().at(-1)?.completedSince).toBe('2026-11-02T12:00:00.000Z');
  });

  it("keeps counting a lane's failures across a stop", async () => {
    const laneFailed: SyncRunOutcome = {
      ok: true,
      result: {
        reason: 'complete',
        durationMs: 5,
        bytes: 10,
        lanes: [
          {
            id: 'core-rest',
            pages: 0,
            items: 0,
            writeMs: 0,
            done: false,
            error: 'boom',
          },
        ],
      },
    };
    startSyncStream
      .mockResolvedValueOnce(complete)
      .mockResolvedValueOnce(laneFailed)
      .mockResolvedValueOnce(laneFailed);
    for (let attempt = 0; attempt < 6; attempt += 1)
      startSyncStream.mockResolvedValueOnce(failing);
    startSyncStream.mockResolvedValueOnce(laneFailed);
    startSyncStream.mockResolvedValue(complete);
    const fiber = await start(sync());
    await vi.advanceTimersByTimeAsync(10_000 + PAST_RETRIES_MS + 60_000);
    await vi.advanceTimersByTimeAsync(10_000);
    await Effect.runPromise(Fiber.join(fiber));
    // Its third failure came after the stop, so it ends the pass rather than
    // counting as a first failure again.
    expect(startSyncStream).toHaveBeenCalledTimes(10);
    expect(telemetry.warn).toHaveBeenCalledWith(
      'graphql_cache.sync lane failed; it resumes next pass',
      { 'cache.sync_lane': 'core-rest', 'cache.sync_lane_failures': 3 }
    );
  });

  it('counts stops in a row only while no stream completes between them', async () => {
    startSyncStream.mockResolvedValue(failing);
    const fiber = await start(sync());
    await vi.advanceTimersByTimeAsync(PAST_RETRIES_MS + 60_000);
    // The resumed first pass completes, then the second pass stops: one stop
    // in a row again, so the pause is the first one's, not twice it.
    startSyncStream.mockResolvedValueOnce(complete).mockResolvedValue(failing);
    await vi.advanceTimersByTimeAsync(PAST_RETRIES_MS);
    const before = startSyncStream.mock.calls.length;
    await vi.advanceTimersByTimeAsync(60_000);
    expect(startSyncStream.mock.calls.length).toBe(before + 1);
    await Effect.runPromise(Fiber.interrupt(fiber));
  });

  it('runs again at once when the device comes back online', async () => {
    startSyncStream.mockResolvedValue(failing);
    const fiber = await start(sync());
    await vi.advanceTimersByTimeAsync(PAST_RETRIES_MS);
    startSyncStream.mockResolvedValue(complete);
    window.dispatchEvent(new Event('online'));
    await vi.advanceTimersByTimeAsync(0);
    await Effect.runPromise(Fiber.join(fiber));
    expect(passSpans().at(-1)?.attributes).toMatchObject({
      'cache.sync_resumes': 1,
      'cache.sync_resumed_by': 'online',
    });
  });

  it('stops waiting to resume when interrupted', async () => {
    startSyncStream.mockResolvedValue(failing);
    const fiber = await start(sync());
    await vi.advanceTimersByTimeAsync(PAST_RETRIES_MS);
    await Effect.runPromise(Fiber.interrupt(fiber));
    await vi.advanceTimersByTimeAsync(10 * 60_000);
    expect(startSyncStream).toHaveBeenCalledTimes(6);
  });
});

describe('sync traces', () => {
  const streamAttributes = () => streamSpans().map((span) => span.attributes);

  it('opens the pass span as the pass starts', async () => {
    startSyncStream.mockReturnValue(new Promise(() => {}));
    const fiber = await start(sync());
    expect(passSpans()).toEqual([
      expect.objectContaining({
        ended: false,
        attributes: expect.objectContaining({
          'cache.sync_pass': 'first',
          'cache.sync_mode': 'streamed',
        }),
      }),
    ]);
    await Effect.runPromise(Fiber.interrupt(fiber));
  });

  it('says who stopped a stream, and counts no stop as a failure', async () => {
    startSyncStream
      .mockResolvedValueOnce(complete)
      .mockImplementationOnce(stoppable)
      .mockResolvedValueOnce({ ok: false, failure: { kind: 'aborted' } })
      .mockImplementationOnce(stoppable);
    const fiber = await start(sync());
    // The second pass's time box stops its first stream.
    await vi.advanceTimersByTimeAsync(30_000);
    // The host stops the next one on its own; the app interrupts the third.
    await vi.advanceTimersByTimeAsync(10_000);
    await Effect.runPromise(Fiber.interrupt(fiber));
    expect(
      streamSpans().map((span) => [
        span.attributes['cache.sync_stop'],
        span.failed,
      ])
    ).toEqual([
      [undefined, false],
      ['timebox', false],
      ['host', false],
      ['interrupt', false],
    ]);
    expect(passSpans().at(-1)?.attributes).toMatchObject({
      'cache.sync_outcome': 'interrupted',
      'cache.sync_stop': 'interrupt',
      'cache.sync_stopped_streams': 3,
      'cache.sync_failed_streams': 0,
    });
  });

  it('records failure classes, busy engines and failed lanes on stream spans', async () => {
    startSyncStream
      .mockRejectedValueOnce(new Error('a bug in the app'))
      .mockResolvedValueOnce({
        ok: false,
        failure: { kind: 'stream', message: 'reset', class: 'network' },
      })
      .mockResolvedValueOnce({ ok: false, failure: { kind: 'busy' } })
      .mockResolvedValueOnce({
        ok: true,
        result: {
          ...complete.result,
          refetch: true,
          lanes: [
            {
              id: 'tasks',
              pages: 0,
              items: 0,
              writeMs: 0,
              done: false,
              error: 'boom',
            },
          ],
        },
      })
      .mockResolvedValue(complete);
    await settle(Effect.runPromise(sync()));
    const [app, network, busy, lanes] = streamSpans();
    expect(app).toMatchObject({
      failed: true,
      attributes: { 'cache.sync_failure_class': 'app' },
    });
    expect(network).toMatchObject({
      failed: true,
      attributes: { 'cache.sync_failure_class': 'network' },
    });
    expect(busy).toMatchObject({
      failed: false,
      attributes: { 'cache.sync_outcome': 'busy' },
    });
    expect(lanes?.attributes).toMatchObject({
      'cache.sync_failed_lane_ids': ['tasks'],
      'cache.sync_refetch': true,
    });
    expect(passSpans()[0]?.attributes).toMatchObject({
      'cache.sync_busy_streams': 1,
      'cache.sync_failed_streams': 2,
    });
    // Indexed across the sync: four first-pass streams, the rerun, and one
    // second-pass stream.
    expect(streamAttributes().map((span) => span['cache.sync_stream'])).toEqual(
      [0, 1, 2, 3, 4, 5]
    );
  });

  it('records what listings judged among unrecorded records on the stream span', async () => {
    const judged = (judgment: Partial<SyncJudgment>): SyncJudgment => ({
      judged: 0,
      keptListed: 0,
      keptOutsideFilter: 0,
      keptQueuedWrite: 0,
      keptRecent: 0,
      keptSharedEmail: 0,
      keptFenced: 0,
      deleted: 0,
      ...judgment,
    });
    const lane = (id: string, judgment?: SyncJudgment) => ({
      id,
      pages: 1,
      items: 1,
      writeMs: 0,
      done: true,
      ...(judgment && { judgment }),
    });
    startSyncStream
      .mockResolvedValueOnce({
        ok: true,
        result: {
          ...complete.result,
          lanes: [
            lane('tasks'),
            lane(
              'crm-companies-ids',
              judged({
                judged: 4,
                keptListed: 2,
                keptOutsideFilter: 1,
                deleted: 1,
              })
            ),
            lane(
              'crm-contacts-ids',
              judged({
                judged: 3,
                keptListed: 1,
                keptSharedEmail: 1,
                deleted: 1,
              })
            ),
          ],
        },
      })
      .mockResolvedValue(complete);
    await settle(Effect.runPromise(sync()));
    const [first, second] = streamAttributes();
    expect(first).toMatchObject({
      'cache.sync_judged_lane_ids': ['crm-companies-ids', 'crm-contacts-ids'],
      'cache.sync_judged_deleted_by_lane': [1, 1],
      'cache.sync_judged_kept_recent': 0,
      'cache.sync_judged': 7,
      'cache.sync_judged_kept_listed': 3,
      'cache.sync_judged_kept_outside_filter': 1,
      'cache.sync_judged_kept_queued_write': 0,
      'cache.sync_judged_kept_shared_email': 1,
      'cache.sync_judged_kept_fenced': 0,
      'cache.sync_judged_deleted': 2,
    });
    expect(second).not.toHaveProperty('cache.sync_judged');
  });

  it('records a defect as a defect, not an interruption', async () => {
    // A host answer the app's code cannot read throws inside the sync.
    startSyncStream.mockResolvedValue(undefined);
    const exit = await Effect.runPromiseExit(sync());
    expect(Exit.hasDies(exit)).toBe(true);
    expect(passSpans()).toEqual([
      expect.objectContaining({
        failed: true,
        attributes: expect.objectContaining({
          'cache.sync_outcome': 'defect',
        }),
      }),
    ]);
  });

  it('records why a pass handed over to the paged backfill', async () => {
    startSyncStream.mockResolvedValue({
      ok: false,
      failure: { kind: 'http', status: 403 },
    });
    await Effect.runPromiseExit(sync());
    expect(passSpans()).toEqual([
      expect.objectContaining({
        failed: false,
        attributes: expect.objectContaining({
          'cache.sync_outcome': 'fallback',
          'cache.sync_fallback_reason': 'server_refused',
          'cache.sync_refused_status': 403,
        }),
      }),
    ]);
  });
});

describe('the channel lane checkpoint', () => {
  function channels() {
    return {
      touch: vi.fn(async () => 'g1'),
      complete: vi.fn(async () => {}),
      failed: vi.fn(async () => {}),
    };
  }
  const channelsDone: SyncRunOutcome = {
    ok: true,
    result: {
      ...complete.result,
      lanes: [{ id: 'channels', pages: 3, items: 250, writeMs: 9, done: true }],
    },
  };

  it('is touched while the first pass runs and completed with its start', async () => {
    const checkpoint = channels();
    const stream = Promise.withResolvers<SyncRunOutcome>();
    startSyncStream
      .mockReturnValueOnce(stream.promise)
      .mockResolvedValue(complete);
    const fiber = await start(
      runStreamedSyncUntilDone(fakeHost(), true, checkpoint)
    );
    // At the start and every 10 s while the stream runs.
    await vi.advanceTimersByTimeAsync(35_000);
    expect(checkpoint.touch).toHaveBeenCalledTimes(4);
    stream.resolve(channelsDone);
    await Effect.runPromise(Fiber.join(fiber));
    expect(checkpoint.complete).toHaveBeenCalledWith(
      'g1',
      '2026-11-02T12:00:00.000Z'
    );
    // Neither the second pass nor anything after touches it.
    await vi.advanceTimersByTimeAsync(60_000);
    expect(checkpoint.touch).toHaveBeenCalledTimes(4);
  });

  it('completes from what a stream that then failed wrote', async () => {
    const checkpoint = channels();
    startSyncStream
      .mockResolvedValueOnce({
        ok: false,
        failure: { kind: 'stalled' },
        partial: channelsDone.ok ? channelsDone.result : complete.result,
      })
      .mockResolvedValue(complete);
    await settle(
      Effect.runPromise(runStreamedSyncUntilDone(fakeHost(), true, checkpoint))
    );
    expect(checkpoint.complete).toHaveBeenCalledOnce();
    // The retry no longer runs the lane, so it touches nothing.
    expect(checkpoint.touch).toHaveBeenCalledOnce();
  });

  it('keeps being touched while the first pass waits on a busy server', async () => {
    const checkpoint = channels();
    startSyncStream
      .mockResolvedValueOnce({
        ok: false,
        failure: { kind: 'http', status: 503 },
      })
      .mockReturnValueOnce(new Promise(() => {}));
    const fiber = await start(
      runStreamedSyncUntilDone(fakeHost(), true, checkpoint)
    );
    // The first stream, every 10 s through the 30 s wait, and the second.
    await vi.advanceTimersByTimeAsync(35_000);
    expect(startSyncStream).toHaveBeenCalledTimes(2);
    expect(checkpoint.touch).toHaveBeenCalledTimes(5);
    await Effect.runPromise(Fiber.interrupt(fiber));
  });

  it('is left alone while the sync waits to resume', async () => {
    const checkpoint = channels();
    startSyncStream.mockResolvedValue(failing);
    const fiber = await start(
      runStreamedSyncUntilDone(fakeHost(), true, checkpoint)
    );
    await vi.advanceTimersByTimeAsync(PAST_RETRIES_MS);
    const touches = checkpoint.touch.mock.calls.length;
    // Touched through the retries' backoff, not only as each stream starts.
    expect(touches).toBeGreaterThan(6);
    await vi.advanceTimersByTimeAsync(50_000);
    expect(checkpoint.touch).toHaveBeenCalledTimes(touches);
    await Effect.runPromise(Fiber.interrupt(fiber));
  });

  it('completes once a stream succeeds without the lane, the result that reported it done being lost', async () => {
    const checkpoint = channels();
    startSyncStream
      // The host lost the result of the stream that finished the lane.
      .mockResolvedValueOnce({ ok: false, failure: { kind: 'aborted' } })
      // The retry asks for lanes not done since the pass began: not this one.
      .mockResolvedValue(complete);
    await settle(
      Effect.runPromise(runStreamedSyncUntilDone(fakeHost(), true, checkpoint))
    );
    expect(checkpoint.complete).toHaveBeenCalledWith(
      'g1',
      '2026-11-02T12:00:00.000Z'
    );
  });

  it('marks the lane failed once the first pass gives up on it', async () => {
    const checkpoint = channels();
    const failed: SyncRunOutcome = {
      ok: true,
      result: {
        ...complete.result,
        lanes: [
          {
            id: 'channels',
            pages: 0,
            items: 0,
            writeMs: 0,
            done: false,
            error: 'boom',
          },
        ],
      },
    };
    startSyncStream
      .mockResolvedValueOnce(failed)
      .mockResolvedValueOnce(failed)
      .mockResolvedValueOnce(failed)
      .mockResolvedValue(complete);
    await settle(
      Effect.runPromise(runStreamedSyncUntilDone(fakeHost(), true, checkpoint))
    );
    expect(checkpoint.failed).toHaveBeenCalledWith('g1');
    expect(checkpoint.complete).not.toHaveBeenCalled();
  });
});

describe('nextSecondPassStream', () => {
  const { minPages, maxPages, stopAfterMs } = SECOND_PASS_STREAM;
  const stream = (
    pages: number,
    durationMs: number,
    bytes: number,
    boxed = false
  ) => ({
    pages: 20,
    boxed,
    written: {
      reason: 'maxPages' as const,
      durationMs,
      bytes,
      lanes: [
        { id: 'lane', pages, items: pages, writeMs: durationMs, done: false },
      ],
    },
  });

  it('starts at 20 pages and sizes later streams by time or bytes, whichever is smaller', () => {
    expect(nextSecondPassStream(undefined)).toEqual({
      maxPages: 20,
      stopAfterMs,
    });
    // Slow pages (documents): 20 pages in 6 s → 50 in 15 s.
    expect(
      nextSecondPassStream(stream(20, 6_000, 10 * 1024 * 1024)).maxPages
    ).toBe(50);
    // Fast, large pages: the byte budget binds (32 MiB at 2 MiB per page).
    expect(
      nextSecondPassStream(stream(20, 400, 40 * 1024 * 1024)).maxPages
    ).toBe(16);
    // A stopped stream is sized from what it wrote: 10 pages in 30 s.
    expect(nextSecondPassStream(stream(10, 30_000, 1_000, true))).toEqual({
      maxPages: minPages,
      stopAfterMs,
    });
  });

  it('stays within the page bounds', () => {
    expect(nextSecondPassStream(stream(20, 10, 1_000)).maxPages).toBe(maxPages);
    expect(nextSecondPassStream(stream(1, 60_000, 1_000)).maxPages).toBe(
      minPages
    );
  });

  it('asks for as many pages again after a stream that wrote none, unboxed when the box stopped it', () => {
    expect(nextSecondPassStream({ pages: 300, boxed: true })).toEqual({
      maxPages: 300,
      stopAfterMs: undefined,
    });
    expect(nextSecondPassStream(stream(0, 300_000, 0))).toEqual({
      maxPages: 20,
      stopAfterMs,
    });
  });
});
