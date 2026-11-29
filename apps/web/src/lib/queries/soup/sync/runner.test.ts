import type { CacheHost } from '@graphql-cache/host/types';
import type { SyncHost, SyncRunOutcome } from '@graphql-cache/sync-protocol';
import * as Effect from 'effect/Effect';
import * as Fiber from 'effect/Fiber';
import {
  afterEach,
  beforeEach,
  describe,
  expect,
  it,
  type MockInstance,
  vi,
} from 'vitest';
import { runCacheSync } from '../backfill';
import { nextSecondPassPages, SECOND_PASS_STREAM } from './host';
import { runStreamedSync } from './stream';

const runSyncPass = vi.hoisted(() => vi.fn());
vi.mock('./run', () => ({ runSyncPass }));

vi.mock('@core/constant/featureFlags', () => ({
  ENABLE_GRAPHQL_BACKFILL: true,
  enableGraphqlSoup: { key: 'enable-graphql-soup' },
  enableGraphqlCalendar: { key: 'enable-graphql-calendar' },
  enableStreamedCacheSync: { key: 'enable-streamed-cache-sync' },
  isFeatureEnabled: () => true,
}));
vi.mock('@app/lib/analytics/posthog', () => ({ useFeatureFlag: vi.fn() }));
vi.mock('@core/cross-tab/tab-leader', () => ({
  createTabLeaderSignal: vi.fn(),
}));
vi.mock('../../email/mail-accounts', () => ({ useMailAccountsQuery: vi.fn() }));
type RecordedSpan = {
  name: string;
  attributes: Record<string, unknown>;
  failed: boolean;
  ended: boolean;
};
const spans = vi.hoisted((): RecordedSpan[] => []);
const telemetry = vi.hoisted(() => ({ broken: false }));
vi.mock('@macro-inc/observability', () => ({
  Telemetry: {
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
      };
    },
  },
}));
// The contact and channel directory work beside the sync has its own tests.
vi.mock('../../contacts/backfill', () => ({ useContactBackfill: () => {} }));
vi.mock('../../contacts/top-up', () => ({ useContactTopUp: () => {} }));
vi.mock('../../contacts/use-context-publisher', () => ({
  useContactContextPublisher: () => {},
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupCacheHost: vi.fn(),
  hydrateGraphqlSoup: vi.fn(),
}));
vi.mock('@service-storage/shared-mail-backfill', () => ({
  createSharedMailBackfillFetcher: vi.fn(),
}));

const complete: SyncRunOutcome = {
  ok: true,
  result: { reason: 'complete', durationMs: 5, bytes: 10, lanes: [] },
};
const chunked: SyncRunOutcome = {
  ok: true,
  result: { reason: 'maxPages', durationMs: 5, bytes: 10, lanes: [] },
};

function fakeHost() {
  return {
    // The paged backfill's first step; never answering keeps it parked.
    currentStorageGeneration: vi.fn(() => new Promise<string>(() => {})),
    syncStart: vi.fn(),
    syncStop: vi.fn(async () => {}),
    syncState: vi.fn(async () => []),
  };
}

const asHost = (host: ReturnType<typeof fakeHost>) =>
  host as unknown as CacheHost & SyncHost;

const passSpans = () =>
  spans.filter((span) => span.name === 'graphql_cache.sync.pass');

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

let consoleError: MockInstance;

beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime('2026-11-02T12:00:00.000Z');
  runSyncPass.mockReset();
  spans.length = 0;
  telemetry.broken = false;
  consoleError = vi.spyOn(console, 'error').mockImplementation(() => {});
});

afterEach(() => {
  vi.useRealTimers();
  consoleError.mockRestore();
});

describe('runStreamedSync', () => {
  it('runs the first pass, then second-pass chunks until one completes', async () => {
    runSyncPass
      .mockResolvedValueOnce(complete)
      .mockResolvedValueOnce(chunked)
      .mockResolvedValueOnce(complete);
    const host = fakeHost();
    await settle(Effect.runPromise(runStreamedSync(asHost(host), true)));
    expect(
      runSyncPass.mock.calls.map(([, pass, options]) => [pass, options])
    ).toEqual([
      ['first', { calendar: true, completedSince: '2026-11-02T12:00:00.000Z' }],
      [
        'second',
        {
          calendar: true,
          completedSince: '2026-11-02T12:00:00.000Z',
          maxPages: 20,
        },
      ],
      [
        'second',
        {
          calendar: true,
          completedSince: '2026-11-02T12:00:00.000Z',
          maxPages: 20,
        },
      ],
    ]);
    expect(host.syncStop).not.toHaveBeenCalled();
  });

  it('aborts the stream it interrupts, so a run not yet started never starts', async () => {
    runSyncPass.mockReturnValue(new Promise(() => {}));
    const host = fakeHost();
    const fiber = Effect.runFork(runStreamedSync(asHost(host), true));
    await vi.advanceTimersByTimeAsync(0);
    const signal: AbortSignal = runSyncPass.mock.calls[0]?.[4];
    expect(signal.aborted).toBe(false);
    await Effect.runPromise(Fiber.interrupt(fiber));
    expect(signal.aborted).toBe(true);
    expect(host.syncStop).toHaveBeenCalledOnce();
  });

  it('sizes each second-pass stream from the previous one and stops overruns', async () => {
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
    runSyncPass
      .mockResolvedValueOnce(complete)
      .mockResolvedValueOnce(paced)
      // Runs past `stopAfterMs`: stopped, and the next stream asks for half.
      .mockReturnValueOnce(new Promise(() => {}))
      .mockResolvedValueOnce(complete);
    const host = fakeHost();
    await settle(Effect.runPromise(runStreamedSync(asHost(host), true)));
    expect(
      runSyncPass.mock.calls.map(([, , options]) => options.maxPages)
    ).toEqual([
      undefined,
      20,
      // 20 pages in 1 s fit 300 pages in 15 s (bytes allow 640).
      300,
      150,
    ]);
    expect(host.syncStop).toHaveBeenCalledOnce();
  });

  it('resumes a first pass the server ended early before the second pass', async () => {
    runSyncPass
      .mockResolvedValueOnce(chunked)
      .mockResolvedValueOnce(complete)
      .mockResolvedValueOnce(complete);
    await settle(Effect.runPromise(runStreamedSync(asHost(fakeHost()), true)));
    expect(runSyncPass.mock.calls.map(([, pass]) => pass)).toEqual([
      'first',
      'first',
      'second',
    ]);
  });

  it('runs the first pass once more when a listing found records its lanes never delivered', async () => {
    const refetch: SyncRunOutcome = {
      ok: true,
      result: { ...complete.result, refetch: true },
    };
    // The second stream asks again; one extra stream is all a pass makes.
    runSyncPass
      .mockResolvedValueOnce(refetch)
      .mockResolvedValueOnce(refetch)
      .mockResolvedValueOnce(complete);
    await settle(Effect.runPromise(runStreamedSync(asHost(fakeHost()), true)));
    expect(runSyncPass.mock.calls.map(([, pass]) => pass)).toEqual([
      'first',
      'first',
      'second',
    ]);
  });

  it('waits out a busy server without spending retries', async () => {
    runSyncPass.mockResolvedValueOnce(complete);
    // More busy answers than a failing stream gets retries.
    for (const status of [503, 503, 429, 409, 503, 503, 503]) {
      runSyncPass.mockResolvedValueOnce({
        ok: false,
        failure: { kind: 'http', status },
      });
    }
    runSyncPass.mockResolvedValueOnce(complete);
    await settle(
      Effect.runPromise(runStreamedSync(asHost(fakeHost()), true)),
      300
    );
    expect(runSyncPass).toHaveBeenCalledTimes(9);
  });

  it("waits as long as a busy server's Retry-After asks", async () => {
    runSyncPass.mockResolvedValueOnce(complete).mockResolvedValueOnce({
      ok: false,
      // The user's stream budget for the hour is spent: 20 minutes left.
      failure: { kind: 'http', status: 429, retryAfterMs: 20 * 60_000 },
    });
    runSyncPass.mockResolvedValueOnce(complete);
    const run = Effect.runPromise(runStreamedSync(asHost(fakeHost()), true));
    await settle(
      new Promise((resolve) => setTimeout(resolve, 19 * 60_000)),
      19 * 60
    );
    expect(runSyncPass).toHaveBeenCalledTimes(2);
    await settle(run, 120);
    expect(runSyncPass).toHaveBeenCalledTimes(3);
  });

  it('still gives up on a second-pass stream that keeps failing', async () => {
    runSyncPass
      .mockResolvedValueOnce(complete)
      .mockResolvedValue({ ok: false, failure: { kind: 'http', status: 500 } });
    const outcome = settle(
      Effect.runPromiseExit(runStreamedSync(asHost(fakeHost()), true))
    );
    expect((await outcome)._tag).toBe('Failure');
    // The first pass, then the second-pass attempt and its five retries.
    expect(runSyncPass).toHaveBeenCalledTimes(7);
  });

  it('retries a failed stream with backoff, re-planning from saved state', async () => {
    runSyncPass
      .mockResolvedValueOnce({
        ok: false,
        failure: { kind: 'http', status: 500 },
      })
      .mockRejectedValueOnce(new Error('offline'))
      .mockResolvedValueOnce(complete)
      .mockResolvedValueOnce(complete);
    await settle(Effect.runPromise(runStreamedSync(asHost(fakeHost()), true)));
    expect(runSyncPass.mock.calls.map(([, pass]) => pass)).toEqual([
      'first',
      'first',
      'first',
      'second',
    ]);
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
    runSyncPass
      .mockResolvedValueOnce(failed)
      .mockResolvedValueOnce(failed)
      .mockResolvedValueOnce(failed)
      .mockResolvedValueOnce(complete);
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    await settle(Effect.runPromise(runStreamedSync(asHost(fakeHost()), true)));
    // Each retry re-plans from saved state (lanes completed in this pass stay
    // out); the third failure ends the first pass and the second pass runs.
    const first = {
      calendar: true,
      completedSince: '2026-11-02T12:00:00.000Z',
    };
    expect(runSyncPass.mock.calls.map(([, pass]) => pass)).toEqual([
      'first',
      'first',
      'first',
      'second',
    ]);
    expect(
      runSyncPass.mock.calls.slice(0, 3).map(([, , options]) => options)
    ).toEqual([first, first, first]);
    expect(runSyncPass.mock.calls[3]?.[2]).not.toHaveProperty('skipLanes');
    expect(warn).toHaveBeenCalledWith(
      '[graphql-soup-sync] lane failed; it resumes next pass',
      { lane: 'tasks', failures: 3 }
    );
    warn.mockRestore();
  });

  it('keeps a failed second-pass lane going until it fails too often, then skips it', async () => {
    const failing = (reason: 'complete' | 'maxPages'): SyncRunOutcome => ({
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
    runSyncPass
      .mockResolvedValueOnce(complete)
      // Complete, but a lane failed for the first time: the pass carries on.
      .mockResolvedValueOnce(failing('complete'))
      .mockResolvedValueOnce(failing('maxPages'))
      .mockResolvedValueOnce(failing('maxPages'))
      .mockResolvedValueOnce(complete);
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    await settle(Effect.runPromise(runStreamedSync(asHost(fakeHost()), true)));
    const skips = runSyncPass.mock.calls
      .filter(([, pass]) => pass === 'second')
      .map(([, , options]) =>
        options.skipLanes ? [...options.skipLanes] : []
      );
    // Failures 1 and 2 retry the lane; after the third it is left out.
    expect(skips).toEqual([[], [], [], ['email-content']]);
    expect(warn).toHaveBeenCalledOnce();
    warn.mockRestore();
  });

  it('stops the host run when interrupted', async () => {
    runSyncPass.mockReturnValue(new Promise(() => {}));
    const host = fakeHost();
    const fiber = Effect.runFork(runStreamedSync(asHost(host), true));
    await vi.advanceTimersByTimeAsync(0);
    expect(runSyncPass).toHaveBeenCalledOnce();
    await Effect.runPromise(Fiber.interrupt(fiber));
    expect(host.syncStop).toHaveBeenCalledOnce();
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

  it('sends every stream the trace context of its own span', async () => {
    runSyncPass
      .mockResolvedValueOnce({
        ok: false,
        failure: { kind: 'http', status: 500 },
      })
      .mockResolvedValueOnce(complete)
      .mockResolvedValueOnce(complete);
    await settle(Effect.runPromise(runStreamedSync(asHost(fakeHost()), true)));
    const sent = runSyncPass.mock.calls.map(([, , , headers]) => headers);
    const streams = spans.filter(
      (span) => span.name === 'graphql_cache.sync.stream'
    );
    expect(sent).toEqual(
      streams.map((span) => ({
        traceparent: `trace-of-span-${spans.indexOf(span)}`,
      }))
    );
    expect(new Set(sent.map((headers) => headers.traceparent)).size).toBe(3);
    expect(streams.every((span) => span.ended)).toBe(true);
  });

  it('syncs untraced when telemetry fails', async () => {
    telemetry.broken = true;
    runSyncPass.mockResolvedValue(complete);
    await settle(Effect.runPromise(runStreamedSync(asHost(fakeHost()), true)));
    expect(
      runSyncPass.mock.calls.map(([, pass, , headers]) => [pass, headers])
    ).toEqual([
      ['first', {}],
      ['second', {}],
    ]);
    expect(spans).toEqual([]);
  });

  it('records a pass with what its streams did, busy answers apart from failures', async () => {
    const page = { id: 'tasks', pages: 2, items: 700, writeMs: 40, done: true };
    runSyncPass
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
      .mockResolvedValue({ ok: false, failure: { kind: 'http', status: 500 } });
    const outcome = settle(
      Effect.runPromiseExit(runStreamedSync(asHost(fakeHost()), true)),
      300
    );
    expect((await outcome)._tag).toBe('Failure');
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
      spans
        .filter((span) => span.name === 'graphql_cache.sync.stream')
        .map((span) => span.attributes['cache.sync_retry_after_ms'])
        .filter((wait) => wait !== undefined)
    ).toEqual([5_000]);
  });
});

describe('runCacheSync', () => {
  /** Runs `sync` until timers settle and returns its fiber, still running. */
  async function start(sync: Effect.Effect<void>) {
    const fiber = Effect.runFork(sync);
    await vi.advanceTimersByTimeAsync(0);
    return fiber;
  }

  it('falls back to the paged backfill when the host answers unsupported', async () => {
    runSyncPass.mockResolvedValue({
      ok: false,
      failure: { kind: 'unsupported' },
    });
    const host = fakeHost();
    const fiber = await start(
      runCacheSync('user-1', asHost(host), { calendar: true })
    );
    expect(runSyncPass).toHaveBeenCalledOnce();
    expect(host.currentStorageGeneration).toHaveBeenCalled();
    await Effect.runPromise(Fiber.interrupt(fiber));
  });

  // 426: the sync protocol; 404, 405, 410: no stream endpoint; 400: the
  // request itself; 403, 413, 422: refusals a proxy or the server may add.
  it.each([426, 404, 405, 410, 400, 403, 413, 422])(
    'falls back to the paged backfill at once when the server answers %i',
    async (status) => {
      runSyncPass.mockResolvedValue({
        ok: false,
        failure: { kind: 'http', status },
      });
      const host = fakeHost();
      const fiber = await start(
        runCacheSync('user-1', asHost(host), { calendar: true })
      );
      expect(runSyncPass).toHaveBeenCalledOnce();
      expect(host.currentStorageGeneration).toHaveBeenCalled();
      await Effect.runPromise(Fiber.interrupt(fiber));
    }
  );

  it.each([
    { kind: 'http', status: 401 },
    { kind: 'http', status: 408 },
    { kind: 'http', status: 502 },
    { kind: 'stream', message: 'Failed to fetch' },
  ])('retries the stream rather than paging after %o', async (failure) => {
    runSyncPass.mockResolvedValue({ ok: false, failure });
    const host = fakeHost();
    const fiber = await start(
      runCacheSync('user-1', asHost(host), { calendar: true })
    );
    await vi.advanceTimersByTimeAsync(2_000);
    expect(runSyncPass).toHaveBeenCalledTimes(2);
    expect(host.currentStorageGeneration).not.toHaveBeenCalled();
    await Effect.runPromise(Fiber.interrupt(fiber));
  });

  const failing = { ok: false, failure: { kind: 'http', status: 500 } };
  /** Past a stream's five retries (2 + 4 + 8 + 16 + 32 s). */
  const PAST_RETRIES_MS = 63_000;
  let consoleWarn: MockInstance;

  beforeEach(() => {
    // The middle of the spread: pauses of exactly 60 s, then 120 s.
    vi.spyOn(Math, 'random').mockReturnValue(0.5);
    consoleWarn = vi.spyOn(console, 'warn').mockImplementation(() => {});
  });

  afterEach(() => {
    vi.mocked(Math.random).mockRestore();
    consoleWarn.mockRestore();
  });

  it('runs again once the pause after a stop runs out, resuming as often as it takes', async () => {
    runSyncPass.mockResolvedValue(failing);
    const fiber = await start(
      runCacheSync('user-1', asHost(fakeHost()), { calendar: true })
    );
    await vi.advanceTimersByTimeAsync(PAST_RETRIES_MS);
    expect(runSyncPass).toHaveBeenCalledTimes(6);
    await vi.advanceTimersByTimeAsync(58_000);
    expect(runSyncPass).toHaveBeenCalledTimes(6);
    await vi.advanceTimersByTimeAsync(2_000);
    expect(runSyncPass).toHaveBeenCalledTimes(7);
    await vi.advanceTimersByTimeAsync(PAST_RETRIES_MS);
    expect(runSyncPass).toHaveBeenCalledTimes(12);
    runSyncPass.mockResolvedValue(complete);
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

  it('runs again at once when the device comes back online', async () => {
    runSyncPass.mockResolvedValue(failing);
    const fiber = await start(
      runCacheSync('user-1', asHost(fakeHost()), { calendar: true })
    );
    await vi.advanceTimersByTimeAsync(PAST_RETRIES_MS);
    runSyncPass.mockResolvedValue(complete);
    window.dispatchEvent(new Event('online'));
    await vi.advanceTimersByTimeAsync(0);
    await Effect.runPromise(Fiber.join(fiber));
    expect(passSpans().at(-1)?.attributes).toMatchObject({
      'cache.sync_resumes': 1,
      'cache.sync_resumed_by': 'online',
    });
  });

  it('stops waiting to resume when interrupted', async () => {
    runSyncPass.mockResolvedValue(failing);
    const fiber = await start(
      runCacheSync('user-1', asHost(fakeHost()), { calendar: true })
    );
    await vi.advanceTimersByTimeAsync(PAST_RETRIES_MS);
    await Effect.runPromise(Fiber.interrupt(fiber));
    await vi.advanceTimersByTimeAsync(10 * 60_000);
    expect(runSyncPass).toHaveBeenCalledTimes(6);
  });

  it('pages without the sync methods or with the streamed sync off', async () => {
    const {
      syncStart: _start,
      syncStop: _stop,
      syncState: _state,
      ...plain
    } = fakeHost();
    const withoutSync = await start(
      runCacheSync('user-1', plain as unknown as CacheHost, { calendar: true })
    );
    const host = fakeHost();
    const off = await start(runCacheSync('user-1', asHost(host), undefined));
    expect(runSyncPass).not.toHaveBeenCalled();
    expect(plain.currentStorageGeneration).toHaveBeenCalled();
    expect(host.currentStorageGeneration).toHaveBeenCalled();
    await Effect.runPromise(Fiber.interrupt(withoutSync));
    await Effect.runPromise(Fiber.interrupt(off));
  });
});

describe('nextSecondPassPages', () => {
  const result = (pages: number, durationMs: number, bytes: number) => ({
    pages: 20,
    result: {
      reason: 'maxPages' as const,
      durationMs,
      bytes,
      lanes: [
        { id: 'lane', pages, items: pages, writeMs: durationMs, done: false },
      ],
    },
  });

  it('starts at 20 pages and sizes later streams by time or bytes, whichever is smaller', () => {
    expect(nextSecondPassPages(undefined)).toBe(20);
    // Slow pages (documents): 20 pages in 6 s → 50 in 15 s.
    expect(nextSecondPassPages(result(20, 6_000, 10 * 1024 * 1024))).toBe(50);
    // Fast, large pages: the byte budget binds (32 MiB at 2 MiB per page).
    expect(nextSecondPassPages(result(20, 400, 40 * 1024 * 1024))).toBe(16);
  });

  it('stays within the page bounds and halves after a stop', () => {
    const { minPages, maxPages } = SECOND_PASS_STREAM;
    expect(nextSecondPassPages(result(20, 10, 1_000))).toBe(maxPages);
    expect(nextSecondPassPages(result(1, 60_000, 1_000))).toBe(minPages);
    expect(nextSecondPassPages({ pages: 300 })).toBe(150);
    expect(nextSecondPassPages({ pages: 12 })).toBe(minPages);
  });
});
