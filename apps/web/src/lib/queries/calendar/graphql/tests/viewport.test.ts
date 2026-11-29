import type { CalendarRangeCacheResult } from '@graphql-cache/index';
import {
  MAX_RECORD_SELECTION_PAGE_SIZE,
  OWNER_HANDOFF_BLOCKED_ERROR_CODE,
} from '@graphql-cache/protocol';
import { CalendarSyncStatus } from '@service-storage/generated/schemas/calendarSyncStatus';
import { CombinedError } from '@urql/core';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  CACHE_READ_DEADLINE_MS,
  cacheReadSummary,
  DIRECT_READ_DEADLINE_MS,
} from '../../../cache-read';
import { createCalendarOccurrenceQueryRange } from '../../occurrences';
import type { CalendarOccurrencePage } from '../range';
import { markCalendarCacheAnswered } from '../readiness';
import type { CalendarCatchUp } from '../sync-controller';
import { readCalendarViewport } from '../viewport';
import { graphqlOccurrence } from './fixtures';

vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: vi.fn(),
}));

const DAY_MS = 86_400_000;
const week = createCalendarOccurrenceQueryRange(
  new Date(2026, 9, 5),
  new Date(2026, 9, 12)
);
const KEY = 'GraphqlCalendarOccurrence:event-1:a';
const serverData = { items: [], syncStatus: CalendarSyncStatus.ready };

const covered = (
  overrides: Partial<Extract<CalendarRangeCacheResult, { kind: 'range' }>> = {}
): CalendarRangeCacheResult => ({
  kind: 'range',
  revision: '1' as never,
  occurrenceKeys: [KEY],
  gaps: [],
  freshness: 'fresh',
  uncertainEventKeys: [],
  optimistic: false,
  watermark: null,
  ...overrides,
});

const page = (): CalendarOccurrencePage => ({
  nodes: [],
  hasNextPage: false,
  endCursor: null,
  syncStatus: 'READY',
  watermark: [{ linkId: 'link-1', seq: '9' }],
});

const never = <T>() => new Promise<T>(() => {});

function handoffBlocked() {
  return Object.assign(
    new Error('cache reads unavailable after owner handoff timeout'),
    { errorCode: OWNER_HANDOFF_BLOCKED_ERROR_CODE }
  );
}

function answeredHost() {
  const host = {
    calendarRange: vi.fn(async () => covered()),
    calendarCommit: vi.fn(async () => ({
      kind: 'committed' as const,
      revision: '2' as never,
      changed: [],
    })),
    readRecordsByKeys: vi.fn(async ({ keys }: { keys: string[] }) => ({
      revision: '2' as never,
      records: keys.map((recordKey) => ({
        recordKey,
        record: graphqlOccurrence({
          id: recordKey.slice('GraphqlCalendarOccurrence:'.length),
        }),
      })),
    })),
  };
  markCalendarCacheAnswered(host);
  return host;
}

function fakeSpan() {
  const attributes: Record<string, unknown> = {};
  const events: string[] = [];
  return {
    attributes,
    events,
    setAttr: (name: string, value: unknown) => {
      attributes[name] = value;
    },
    event: (name: string) => {
      events.push(name);
    },
  };
}

function read(
  host: ReturnType<typeof answeredHost>,
  options: Partial<Parameters<typeof readCalendarViewport>[2]> = {}
) {
  const span = fakeSpan();
  const direct = options.direct ?? vi.fn(async () => serverData);
  const result = readCalendarViewport(host, week, {
    direct,
    span,
    ...options,
  });
  return { result, span, direct };
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((ok) => {
    resolve = ok;
  });
  return { promise, resolve };
}

/** Whether `result` has settled, and how. */
function settlement<T>(result: Promise<T>) {
  const state: { outcome?: PromiseSettledResult<T> } = {};
  const watch = async () => {
    [state.outcome] = await Promise.allSettled([result]);
  };
  return { state, settled: watch() };
}

function visibility() {
  const state = vi
    .spyOn(document, 'visibilityState', 'get')
    .mockReturnValue('visible');
  return (next: DocumentVisibilityState) => {
    state.mockReturnValue(next);
    document.dispatchEvent(new Event('visibilitychange'));
  };
}

beforeEach(() => vi.useFakeTimers());
afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe('readCalendarViewport', () => {
  it.each([true, false])(
    'shares startup across five covered ranges (healthy=%s)',
    async (healthy) => {
      // Copying the fixture gives this cache a new, unanswered host identity.
      const host = { ...answeredHost() };
      let answer!: (value: CalendarRangeCacheResult) => void;
      host.calendarRange.mockImplementationOnce(
        () =>
          new Promise((resolve) => {
            answer = resolve;
          })
      );
      const direct = vi.fn(async () => serverData);
      const ranges = Array.from({ length: 5 }, (_, index) =>
        createCalendarOccurrenceQueryRange(
          new Date(2026, 9, 5 + index * 7),
          new Date(2026, 9, 12 + index * 7)
        )
      );
      const results = ranges.map((range) =>
        readCalendarViewport(host, range, { direct, span: fakeSpan() })
      );
      await vi.advanceTimersByTimeAsync(400);
      expect(direct).not.toHaveBeenCalled();
      expect(host.calendarRange).toHaveBeenCalledTimes(1);
      if (healthy) answer(covered());
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS - 400);
      expect(
        (await Promise.all(results)).map((result) => result.source)
      ).toEqual(Array(5).fill(healthy ? 'cache' : 'direct'));
      expect(direct).toHaveBeenCalledTimes(healthy ? 0 : 5);
      expect(host.calendarRange).toHaveBeenCalledTimes(healthy ? 5 : 1);
    }
  );
  it('answers a healthy cache without reading the server', async () => {
    const host = answeredHost();
    const recorded = vi.spyOn(cacheReadSummary, 'record');
    const { result, span, direct } = read(host);

    const answer = await result;

    expect(answer.source).toBe('cache');
    expect(answer.data.items).toHaveLength(1);
    expect(direct).not.toHaveBeenCalled();
    expect(span.attributes).toMatchObject({
      'calendar.read.source': 'cache',
      'calendar.read.deadline_exceeded': false,
      'cache_read.surface': 'calendar',
      'cache_read.source': 'cache',
    });
    expect(recorded).toHaveBeenCalledExactlyOnceWith(
      'calendar',
      expect.objectContaining({ kind: 'ready', source: 'cache' })
    );
    // The deadline was cleared: nothing reads the server later either.
    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS * 2);
    expect(direct).not.toHaveBeenCalled();
  });

  it('reads the server at once when the cache refuses reads during an owner handoff', async () => {
    const host = answeredHost();
    host.calendarRange.mockRejectedValue(handoffBlocked());
    const { result, span, direct } = read(host);

    await expect(result).resolves.toEqual({
      source: 'direct',
      data: serverData,
      fallback: 'cache-error',
    });
    expect(direct).toHaveBeenCalledWith(week, expect.any(AbortSignal));
    expect(span.attributes).toMatchObject({
      'calendar.read.source': 'rest',
      'calendar.read.fallback_reason': 'cache-error',
      'calendar.read.cache_error': 'owner-handoff-blocked',
      'cache_read.source': 'cache-error',
      'cache_read.reason': 'cache-error',
    });
    expect(span.events).toEqual(['cache_read.direct.started']);
  });

  it('reads the server after one second when a gap commit never settles', async () => {
    const host = answeredHost();
    host.calendarRange.mockResolvedValueOnce(
      covered({
        occurrenceKeys: [],
        gaps: [{ kind: 'timed', start: 0, end: DAY_MS }],
      })
    );
    host.calendarCommit.mockImplementation(never);
    const fetchPage = vi.fn(async () => page());
    const { result, direct, span } = read(host, { fetchPage });

    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS - 1);
    expect(fetchPage).toHaveBeenCalledOnce();
    expect(direct).not.toHaveBeenCalled();

    await vi.advanceTimersByTimeAsync(1);
    await expect(result).resolves.toMatchObject({
      source: 'direct',
      fallback: 'deadline',
    });
    expect(span.attributes).toMatchObject({
      'cache_read.source': 'direct',
      'cache_read.reason': 'deadline',
    });
  });

  it('reads the server after one second when a fetched page is never acknowledged by the cache', async () => {
    const host = answeredHost();
    host.calendarRange.mockResolvedValueOnce(
      covered({
        occurrenceKeys: [],
        gaps: [{ kind: 'timed', start: 0, end: DAY_MS }],
      })
    );
    const { result, span } = read(host, { fetchPage: never });

    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);

    await expect(result).resolves.toMatchObject({
      source: 'direct',
      fallback: 'deadline',
    });
    expect(span.attributes).toMatchObject({
      'calendar.read.deadline_exceeded': true,
      'calendar.read.fallback_reason': 'deadline',
    });
    expect(host.calendarCommit).not.toHaveBeenCalled();
  });

  it('keeps a slow cache answer that beats the server, and cancels the server read', async () => {
    const host = answeredHost();
    let answer!: (result: CalendarRangeCacheResult) => void;
    host.calendarRange.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          answer = resolve;
        })
    );
    let directSignal: AbortSignal | undefined;
    const direct = vi.fn((_range, signal: AbortSignal) => {
      directSignal = signal;
      return never<typeof serverData>();
    });
    const { result, span } = read(host, { direct });

    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
    expect(direct).toHaveBeenCalledOnce();
    answer(covered());

    await expect(result).resolves.toMatchObject({ source: 'cache' });
    expect(directSignal?.aborted).toBe(true);
    expect(span.attributes).toMatchObject({
      'calendar.read.source': 'cache',
      'calendar.read.deadline_exceeded': true,
    });
    expect(span.events).toEqual([
      'cache_read.direct.started',
      'cache_read.direct.cache-won',
    ]);
  });

  it('gives every viewport the same one second while another read is overdue', async () => {
    const host = answeredHost();
    host.calendarRange.mockImplementationOnce(never);
    const first = read(host);
    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
    await expect(first.result).resolves.toMatchObject({
      fallback: 'deadline',
    });

    // A week the cache still answers comes from the cache.
    const coveredWeek = read(host);
    await expect(coveredWeek.result).resolves.toMatchObject({
      source: 'cache',
    });
    expect(coveredWeek.direct).not.toHaveBeenCalled();

    // One it cannot answer waits the same second, not a shorter one.
    host.calendarRange.mockImplementationOnce(never);
    const stuck = read(host);
    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS - 1);
    expect(stuck.direct).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    await expect(stuck.result).resolves.toMatchObject({
      source: 'direct',
      fallback: 'deadline',
    });
  });

  it('reads the server with reason not-ready once a starting host misses the deadline', async () => {
    const host = { ...answeredHost() };
    host.calendarRange.mockImplementation(never);
    const recorded = vi.spyOn(cacheReadSummary, 'record');
    const { result, span, direct } = read(host);

    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS - 1);
    expect(direct).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);

    await expect(result).resolves.toMatchObject({
      source: 'direct',
      fallback: 'not-ready',
    });
    expect(direct).toHaveBeenCalledOnce();
    expect(span.attributes['cache_read.reason']).toBe('not-ready');
    expect(recorded.mock.calls.map(([, outcome]) => outcome)).toEqual([
      { kind: 'direct', event: 'started' },
      expect.objectContaining({
        kind: 'ready',
        source: 'direct',
        reason: 'not-ready',
      }),
    ]);
  });

  it('waits up to the host bound for the cache when the server read fails', async () => {
    const host = answeredHost();
    let answer!: (result: CalendarRangeCacheResult) => void;
    host.calendarRange.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          answer = resolve;
        })
    );
    const direct = vi.fn(async () => {
      throw new Error('offline');
    });
    const { result, span } = read(host, { direct });
    const watch = settlement(result);

    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS + 9_000);
    expect(direct).toHaveBeenCalledOnce();
    expect(watch.state.outcome).toBeUndefined();
    answer(covered());
    await watch.settled;

    await expect(result).resolves.toMatchObject({ source: 'cache' });
    expect(span.attributes['calendar.read.source']).toBe('cache');
    expect(span.events).toEqual([
      'cache_read.direct.started',
      'cache_read.direct.failed',
    ]);
  });

  it('lets a starting cache that answers after the startup wait answer a viewport whose server read failed', async () => {
    // Copying the fixture gives this cache a new, unanswered host identity.
    const host = { ...answeredHost() };
    const first = deferred<CalendarRangeCacheResult>();
    host.calendarRange.mockReturnValueOnce(first.promise);
    const direct = vi.fn(async () => {
      throw new Error('offline');
    });
    const { result, span } = read(host, { direct });
    const watch = settlement(result);

    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS + 9_000);
    expect(direct).toHaveBeenCalledOnce();
    expect(watch.state.outcome).toBeUndefined();
    first.resolve(covered());
    await watch.settled;

    await expect(result).resolves.toMatchObject({ source: 'cache' });
    expect(span.events).toEqual([
      'cache_read.direct.started',
      'cache_read.direct.failed',
    ]);
  });

  it('reads its own range from a starting cache for a viewport that came after the startup wait and whose server read failed', async () => {
    const host = { ...answeredHost() };
    const first = deferred<CalendarRangeCacheResult>();
    host.calendarRange.mockReturnValueOnce(first.promise);
    const direct = vi.fn(async () => {
      throw new Error('offline');
    });
    const early = read(host, { direct });
    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);

    const nextWeek = createCalendarOccurrenceQueryRange(
      new Date(2026, 9, 12),
      new Date(2026, 9, 19)
    );
    const late = readCalendarViewport(host, nextWeek, {
      direct,
      span: fakeSpan(),
    });
    const watch = settlement(late);
    await vi.advanceTimersByTimeAsync(0);
    // Past the startup wait, it reads the server at once.
    expect(direct).toHaveBeenCalledTimes(2);
    expect(host.calendarRange).toHaveBeenCalledOnce();
    expect(watch.state.outcome).toBeUndefined();
    first.resolve(covered());

    await expect(late).resolves.toMatchObject({ source: 'cache' });
    await expect(early.result).resolves.toMatchObject({ source: 'cache' });
    expect(host.calendarRange).toHaveBeenCalledTimes(2);
    expect(host.calendarRange.mock.calls[1]).not.toEqual(
      host.calendarRange.mock.calls[0]
    );
  });

  it('fails with the server error when a starting cache fails after the startup wait', async () => {
    const host = { ...answeredHost() };
    let fail!: (error: unknown) => void;
    host.calendarRange.mockReturnValueOnce(
      new Promise<CalendarRangeCacheResult>((_resolve, reject) => {
        fail = reject;
      })
    );
    const offline = new Error('offline');
    const direct = vi.fn(async () => {
      throw offline;
    });
    const { result } = read(host, { direct });
    const watch = settlement(result);

    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
    expect(watch.state.outcome).toBeUndefined();
    fail(handoffBlocked());
    await watch.settled;

    await expect(result).rejects.toBe(offline);
  });

  it('fails with the server error when a starting cache does not answer within the host bound after the server read failed', async () => {
    const host = { ...answeredHost() };
    host.calendarRange.mockImplementationOnce(never);
    const offline = new Error('offline');
    const direct = vi.fn(async () => {
      throw offline;
    });
    const { result } = read(host, { direct });
    const watch = settlement(result);

    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS + 9_999);
    expect(watch.state.outcome).toBeUndefined();
    await vi.advanceTimersByTimeAsync(1);
    await watch.settled;

    await expect(result).rejects.toBe(offline);
  });

  it('reads nothing more from a starting cache that answers after the server answered its viewports', async () => {
    const host = { ...answeredHost() };
    const first = deferred<CalendarRangeCacheResult>();
    host.calendarRange.mockReturnValueOnce(first.promise);
    const direct = vi.fn(async () => serverData);
    const results = [0, 1, 2].map((index) =>
      readCalendarViewport(
        host,
        createCalendarOccurrenceQueryRange(
          new Date(2026, 9, 5 + index * 7),
          new Date(2026, 9, 12 + index * 7)
        ),
        { direct, span: fakeSpan() }
      )
    );
    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
    expect((await Promise.all(results)).map(({ source }) => source)).toEqual(
      Array(3).fill('direct')
    );

    first.resolve(covered());
    await vi.advanceTimersByTimeAsync(0);
    expect(host.calendarRange).toHaveBeenCalledOnce();
    expect(host.readRecordsByKeys).not.toHaveBeenCalled();
  });

  it('fails with the server error when a coverage commit never acknowledges', async () => {
    const host = answeredHost();
    host.calendarRange.mockResolvedValueOnce(
      covered({
        occurrenceKeys: [],
        gaps: [
          {
            kind: 'timed',
            start: Date.parse(week.start),
            end: Date.parse(week.end),
          },
        ],
      })
    );
    host.calendarCommit.mockImplementation(never);
    const direct = vi.fn(async () => {
      throw new Error('offline');
    });
    const { result, span } = read(host, {
      direct,
      fetchPage: async () => page(),
    });
    const watch = settlement(result);

    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS + 9_999);
    expect(host.calendarCommit).toHaveBeenCalledOnce();
    expect(watch.state.outcome).toBeUndefined();
    await vi.advanceTimersByTimeAsync(1);
    await watch.settled;

    await expect(result).rejects.toThrow('offline');
    expect(span.attributes['calendar.read.fallback_reason']).toBe('deadline');
  });

  it('fails a server read that answers nothing in thirty visible seconds', async () => {
    const host = answeredHost();
    host.calendarRange.mockRejectedValueOnce(handoffBlocked());
    let serverSignal: AbortSignal | undefined;
    const direct = vi.fn(
      (_range, signal: AbortSignal) =>
        new Promise<typeof serverData>((_resolve, reject) => {
          serverSignal = signal;
          signal.addEventListener('abort', () => reject(signal.reason));
        })
    );
    const setVisibility = visibility();
    const { result, span } = read(host, { direct });
    const watch = settlement(result);

    await vi.advanceTimersByTimeAsync(DIRECT_READ_DEADLINE_MS - 1);
    setVisibility('hidden');
    await vi.advanceTimersByTimeAsync(60_000);
    expect(watch.state.outcome).toBeUndefined();
    setVisibility('visible');
    await vi.advanceTimersByTimeAsync(1);
    await watch.settled;

    await expect(result).rejects.toThrow('timed out');
    expect(serverSignal?.aborted).toBe(true);
    expect(span.events).toEqual([
      'cache_read.direct.started',
      'cache_read.direct.timed-out',
    ]);
  });

  it('fails with the server error once the cache gives up too', async () => {
    const host = answeredHost();
    let refuse!: (error: Error) => void;
    host.calendarRange.mockImplementationOnce(
      () =>
        new Promise((_resolve, reject) => {
          refuse = reject;
        })
    );
    const direct = vi.fn(async () => {
      throw new Error('offline');
    });
    const { result, span } = read(host, { direct });
    const failed = expect(result).rejects.toThrow('offline');

    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
    refuse(handoffBlocked());

    await failed;
    expect(span.attributes['calendar.read.fallback_reason']).toBe('deadline');
  });

  it('stops waiting for the cache when the query is cancelled after the server read failed', async () => {
    const host = answeredHost();
    host.calendarRange.mockImplementationOnce(never);
    const controller = new AbortController();
    const direct = vi.fn(async () => {
      throw new Error('offline');
    });
    const { result } = read(host, { direct, signal: controller.signal });
    const rejected = expect(result).rejects.toThrow('cancelled');

    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
    controller.abort(new Error('cancelled'));

    await rejected;
  });

  it('aborts the racing server read when the query is cancelled', async () => {
    const host = answeredHost();
    host.calendarRange.mockImplementationOnce(never);
    const controller = new AbortController();
    let directSignal: AbortSignal | undefined;
    const direct = vi.fn(
      (_range, signal?: AbortSignal) =>
        new Promise<typeof serverData>((_resolve, reject) => {
          directSignal = signal;
          signal?.addEventListener('abort', () => reject(signal.reason));
        })
    );
    const { result } = read(host, { direct, signal: controller.signal });
    const rejected = expect(result).rejects.toThrow('cancelled');

    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
    expect(directSignal?.aborted).toBe(false);
    controller.abort(new Error('cancelled'));

    await rejected;
    expect(directSignal?.aborted).toBe(true);
  });

  it('marks an engine that turns out unsupported after the deadline', async () => {
    const host = answeredHost();
    let answer!: (result: CalendarRangeCacheResult) => void;
    host.calendarRange.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          answer = resolve;
        })
    );
    const direct = vi.fn(async () => {
      await new Promise((resolve) => setTimeout(resolve, 1_000));
      return serverData;
    });
    const { result } = read(host, { direct });

    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
    answer({ kind: 'unsupported' });
    await vi.advanceTimersByTimeAsync(1_000);

    await expect(result).resolves.toMatchObject({
      source: 'direct',
      fallback: 'unsupported',
    });
  });

  it('labels a failed fetch of an uncovered week apart from cache failures', async () => {
    const host = answeredHost();
    host.calendarRange.mockResolvedValueOnce(
      covered({
        occurrenceKeys: [],
        gaps: [{ kind: 'timed', start: 0, end: DAY_MS }],
      })
    );
    const fetchPage = vi.fn(async () => {
      throw new CombinedError({ networkError: new Error('offline') });
    });
    const { result, span } = read(host, { fetchPage });

    await expect(result).resolves.toMatchObject({
      source: 'direct',
      fallback: 'fetch-error',
    });
    expect(span.attributes['calendar.read.cache_error']).toBeUndefined();
  });

  it('stops a cancelled read waiting on a startup read other viewports share', async () => {
    const setVisibility = visibility();
    // Copying the fixture gives this cache a new, unanswered host identity.
    const host = { ...answeredHost() };
    const first = deferred<CalendarRangeCacheResult>();
    host.calendarRange.mockImplementationOnce(() => first.promise);
    const controller = new AbortController();
    const cancelled = read(host, { signal: controller.signal });
    const peer = read(host);
    const watch = settlement(cancelled.result);

    await vi.advanceTimersByTimeAsync(250);
    setVisibility('hidden');
    controller.abort(new Error('viewport closed'));
    await vi.advanceTimersByTimeAsync(0);

    await expect(cancelled.result).rejects.toThrow('viewport closed');
    expect(cancelled.span.attributes['cache_read.source']).toBeUndefined();
    setVisibility('visible');
    first.resolve(covered());
    await expect(peer.result).resolves.toMatchObject({ source: 'cache' });
    await watch.settled;
    expect(host.calendarRange).toHaveBeenCalledTimes(2);
    expect(cancelled.direct).not.toHaveBeenCalled();
  });

  it('reads no range for a read cancelled while it waited on another viewport’s startup read', async () => {
    // Copying the fixture gives this cache a new, unanswered host identity.
    const host = { ...answeredHost() };
    const first = deferred<CalendarRangeCacheResult>();
    host.calendarRange.mockReturnValueOnce(first.promise);
    const peer = read(host);
    const controller = new AbortController();
    const cancelled = read(host, {
      signal: controller.signal,
      direct: async () => {
        throw new TypeError('Failed to fetch');
      },
    });
    const watch = settlement(cancelled.result);

    // Past the startup wait the peer answers from the server, while the
    // offline read waits on the startup read for its own range.
    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
    await expect(peer.result).resolves.toMatchObject({ source: 'direct' });
    controller.abort(new Error('viewport closed'));
    await watch.settled;
    expect(watch.state.outcome).toMatchObject({ status: 'rejected' });

    first.resolve(covered());
    await vi.advanceTimersByTimeAsync(0);
    expect(host.calendarRange).toHaveBeenCalledOnce();
  });

  it('answers nothing for a read cancelled while the cache selected its records', async () => {
    const host = answeredHost();
    const records =
      deferred<Awaited<ReturnType<typeof host.readRecordsByKeys>>>();
    host.readRecordsByKeys.mockImplementationOnce(() => records.promise);
    const recorded = vi.spyOn(cacheReadSummary, 'record');
    const controller = new AbortController();
    const { result, direct } = read(host, { signal: controller.signal });
    const failed = expect(result).rejects.toThrow('account changed');

    await vi.advanceTimersByTimeAsync(50);
    expect(host.readRecordsByKeys).toHaveBeenCalledOnce();
    controller.abort(new Error('account changed'));
    records.resolve({
      revision: '2' as never,
      records: [
        { recordKey: KEY, record: graphqlOccurrence({ id: 'event-1:a' }) },
      ],
    });

    await failed;
    expect(direct).not.toHaveBeenCalled();
    expect(recorded).not.toHaveBeenCalled();
  });

  it('records a refused first read as a cache error with its code', async () => {
    const host = { ...answeredHost() };
    host.calendarRange.mockRejectedValueOnce(handoffBlocked());
    const { result, span } = read(host);

    await expect(result).resolves.toMatchObject({
      source: 'direct',
      fallback: 'cache-error',
    });
    expect(span.attributes['cache_read.reason']).toBe('cache-error');
    expect(span.attributes['calendar.read.cache_error']).toBe(
      OWNER_HANDOFF_BLOCKED_ERROR_CODE
    );
  });

  it('tells every viewport waiting on the startup read that the engine is unsupported', async () => {
    const host = { ...answeredHost() };
    const support = deferred<CalendarRangeCacheResult>();
    host.calendarRange.mockImplementationOnce(() => support.promise);
    const viewports = Array.from({ length: 5 }, () => read(host));

    await vi.advanceTimersByTimeAsync(400);
    support.resolve({ kind: 'unsupported' });
    const results = await Promise.all(viewports.map(({ result }) => result));

    expect(host.calendarRange).toHaveBeenCalledOnce();
    expect(
      results.map((answer) => answer.source === 'direct' && answer.fallback)
    ).toEqual(Array(5).fill('unsupported'));
  });

  it('does not read the server for a cancelled read', async () => {
    const host = answeredHost();
    const controller = new AbortController();
    host.calendarRange.mockImplementationOnce(async () => {
      controller.abort();
      throw new DOMException('aborted', 'AbortError');
    });
    const { result, direct } = read(host, { signal: controller.signal });

    await expect(result).rejects.toThrow('aborted');
    expect(direct).not.toHaveBeenCalled();
  });

  it('reads nothing for a query already cancelled', async () => {
    const host = answeredHost();
    const controller = new AbortController();
    const reason = new Error('viewport left');
    controller.abort(reason);
    const { result, direct } = read(host, { signal: controller.signal });

    await expect(result).rejects.toBe(reason);
    expect(direct).not.toHaveBeenCalled();
    expect(host.calendarRange).not.toHaveBeenCalled();
  });

  it('reads the server for an engine without calendar ranges', async () => {
    const host = answeredHost();
    host.calendarRange.mockResolvedValueOnce({ kind: 'unsupported' });
    const { result } = read(host);

    await expect(result).resolves.toMatchObject({
      source: 'direct',
      fallback: 'unsupported',
    });
  });
});

describe('readCalendarViewport after the server showed newer data', () => {
  const sync = (outcome: CalendarCatchUp) => ({
    caughtUp: () => outcome === 'current',
    catchUp: vi.fn(async () => outcome),
  });

  it('answers from the cache once a delta held the read', async () => {
    const host = answeredHost();
    const { result, span, direct } = read(host, { sync: sync('held') });

    await expect(result).resolves.toMatchObject({ source: 'cache' });
    expect(direct).not.toHaveBeenCalled();
    // The range is read again after the delta changed it.
    expect(host.calendarRange).toHaveBeenCalledTimes(2);
    expect(span.attributes).toMatchObject({
      'calendar.read.source': 'cache',
      'calendar.read.catch_up': 'held',
    });
  });

  it('records a read that retried a failed delta', async () => {
    const host = answeredHost();
    const { result, span } = read(host, { sync: sync('retried') });

    await expect(result).resolves.toMatchObject({ source: 'cache' });
    expect(span.attributes['calendar.read.catch_up']).toBe('retried');
  });

  it('reads the server when the cache could not be brought forward', async () => {
    const host = answeredHost();
    const { result, span, direct } = read(host, { sync: sync('behind') });

    await expect(result).resolves.toEqual({
      source: 'direct',
      data: serverData,
      fallback: 'behind',
    });
    expect(direct).toHaveBeenCalledOnce();
    expect(span.attributes).toMatchObject({
      'calendar.read.source': 'rest',
      'calendar.read.fallback_reason': 'behind',
      'calendar.read.catch_up': 'behind',
    });
  });

  it('answers from the older cache when the server cannot answer either', async () => {
    const host = answeredHost();
    const direct = vi.fn(async () => {
      throw new TypeError('Failed to fetch');
    });
    const { result, span } = read(host, {
      sync: sync('behind'),
      direct,
    });

    const answer = await result;
    expect(answer.source).toBe('cache');
    expect(answer.data.items).toHaveLength(1);
    expect(span.attributes).toMatchObject({
      'calendar.read.source': 'cache',
      'calendar.read.older_cache': true,
    });
  });

  it('reads the server without fetching the gaps of a week the cache cannot bring forward', async () => {
    const host = answeredHost();
    host.calendarRange.mockResolvedValueOnce(
      covered({
        occurrenceKeys: [],
        gaps: [{ kind: 'timed', start: 0, end: DAY_MS }],
      })
    );
    const fetchPage = vi.fn(async () => page());
    const direct = vi.fn(async () => {
      throw new TypeError('Failed to fetch');
    });
    const { result } = read(host, {
      sync: sync('behind'),
      fetchPage,
      direct,
    });

    await expect(result).rejects.toThrow('Failed to fetch');
    expect(fetchPage).not.toHaveBeenCalled();
    expect(direct).toHaveBeenCalledOnce();
  });

  it('records a read still waiting for its delta when the server answers at the deadline', async () => {
    const host = answeredHost();
    const waiting = {
      caughtUp: () => false,
      catchUp: vi.fn(never<CalendarCatchUp>),
    };
    const { result, span } = read(host, { sync: waiting });

    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
    await expect(result).resolves.toMatchObject({
      source: 'direct',
      fallback: 'deadline',
    });
    expect(span.attributes['calendar.read.catch_up']).toBe('waiting');
  });

  it('answers from the older cache when a late answer is behind and the server failed', async () => {
    const host = answeredHost();
    const late = Promise.withResolvers<CalendarCatchUp>();
    const direct = vi.fn(async () => {
      throw new TypeError('Failed to fetch');
    });
    const { result, span } = read(host, {
      sync: { caughtUp: () => false, catchUp: () => late.promise },
      direct,
    });

    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
    late.resolve('behind');
    const answer = await result;
    expect(answer.source).toBe('cache');
    expect(answer.data.items).toHaveLength(1);
    expect(span.attributes).toMatchObject({
      'calendar.read.catch_up': 'behind',
      'calendar.read.older_cache': true,
    });
  });

  it('rereads a range when a delta finished during a read that began behind', async () => {
    const host = answeredHost();
    let caughtUp = false;
    host.calendarRange.mockImplementationOnce(async () => {
      caughtUp = true;
      return covered({ occurrenceKeys: [] });
    });
    const { result, direct } = read(host, {
      sync: {
        caughtUp: () => caughtUp,
        catchUp: vi.fn(async (): Promise<CalendarCatchUp> => 'current'),
      },
    });

    const answer = await result;
    expect(answer.source).toBe('cache');
    expect(answer.data.items).toHaveLength(1);
    expect(host.calendarRange).toHaveBeenCalledTimes(2);
    expect(direct).not.toHaveBeenCalled();
  });

  it('brings the cache forward when another viewport showed the server during the startup wait', async () => {
    // Copying the fixture gives this cache a new, unanswered host identity.
    const host = { ...answeredHost() };
    const first = deferred<CalendarRangeCacheResult>();
    host.calendarRange.mockReturnValueOnce(first.promise);
    let caughtUp = true;
    const catchUp = vi.fn(async (): Promise<CalendarCatchUp> => 'behind');
    const { result, span } = read(host, {
      direct: async () => {
        throw new TypeError('Failed to fetch');
      },
      sync: { caughtUp: () => caughtUp, catchUp },
    });

    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
    // An overlapping viewport has since shown the server's answer.
    caughtUp = false;
    first.resolve(covered());

    await expect(result).resolves.toMatchObject({ source: 'cache' });
    expect(catchUp).toHaveBeenCalledOnce();
    expect(span.attributes).toMatchObject({
      'calendar.read.catch_up': 'behind',
      'calendar.read.older_cache': true,
    });
  });

  it.each([
    ['before its read', true],
    ['while it read', false],
  ] as const)(
    'answers a week a pending write shaped from its first read when the server showed newer %s and the second read fails',
    async (_, behindFirst) => {
      const host = answeredHost();
      const first = deferred<CalendarRangeCacheResult>();
      // The second read of the cache fails in an owner handoff.
      host.calendarRange
        .mockReturnValueOnce(first.promise)
        .mockRejectedValueOnce(handoffBlocked());
      let caughtUp = !behindFirst;
      const catchUp = vi.fn(async (): Promise<CalendarCatchUp> => 'held');
      const { result, span, direct } = read(host, {
        sync: { caughtUp: () => caughtUp, catchUp },
      });
      // Another viewport shows the server's answer, which lacks the write.
      caughtUp = false;
      first.resolve(covered({ optimistic: true }));

      const settled = await result;
      expect({
        source: settled.source,
        items: settled.data.items.length,
        deltas: catchUp.mock.calls.length,
        reads: host.calendarRange.mock.calls.length,
        direct: vi.mocked(direct).mock.calls.length,
      }).toEqual({ source: 'cache', items: 1, deltas: 0, reads: 2, direct: 0 });
      expect(span.attributes).toMatchObject({
        'calendar.read.pending_write': true,
        'calendar.read.pending_write_reread': 'failed',
      });
    }
  );

  it.each([
    ['a failed write rolls back', [], [KEY]],
    [
      'another viewport fetches coverage',
      [KEY],
      [KEY, 'GraphqlCalendarOccurrence:event-added:a'],
    ],
  ] as const)(
    'answers a week a pending write shaped as the cache holds it now when %s while the first read is out',
    async (_, before, after) => {
      const host = answeredHost();
      const first = deferred<CalendarRangeCacheResult>();
      host.calendarRange
        .mockReturnValueOnce(first.promise)
        .mockResolvedValueOnce(covered({ occurrenceKeys: [...after] }));
      let caughtUp = false;
      const catchUp = vi.fn(async (): Promise<CalendarCatchUp> => 'current');
      const { result, direct } = read(host, {
        sync: { caughtUp: () => caughtUp, catchUp },
      });
      // The cache moves on while the first read, from before, is out.
      caughtUp = true;
      first.resolve(covered({ occurrenceKeys: [...before], optimistic: true }));

      const settled = await result;
      expect({
        source: settled.source,
        items: settled.data.items.length,
        deltas: catchUp.mock.calls.length,
        direct: vi.mocked(direct).mock.calls.length,
      }).toEqual({
        source: 'cache',
        items: after.length,
        deltas: 0,
        direct: 0,
      });
    }
  );

  it.each(['cancelled', 'past its wait'] as const)(
    'brings nothing forward for a late cache answer to a read %s',
    async (end) => {
      // Copying the fixture gives this cache a new, unanswered host identity.
      const host = { ...answeredHost() };
      const first = deferred<CalendarRangeCacheResult>();
      host.calendarRange.mockReturnValueOnce(first.promise);
      let caughtUp = true;
      const catchUp = vi.fn(async (): Promise<CalendarCatchUp> => 'current');
      const stop = new AbortController();
      const { result } = read(host, {
        signal: stop.signal,
        direct: async () => {
          throw new TypeError('Failed to fetch');
        },
        sync: { caughtUp: () => caughtUp, catchUp },
      });
      const watched = settlement(result);

      // The server read fails and the viewport waits for the starting cache,
      // until it is cancelled or its wait runs out.
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      if (end === 'cancelled') stop.abort();
      else await vi.advanceTimersByTimeAsync(10_000);
      await watched.settled;
      expect(watched.state.outcome?.status).toBe('rejected');

      // Another viewport shows the server, then the cache answers.
      caughtUp = false;
      first.resolve(covered());
      await vi.advanceTimersByTimeAsync(0);
      expect(catchUp).not.toHaveBeenCalled();
      expect(host.calendarRange).toHaveBeenCalledOnce();
    }
  );

  it.each(['cancelled', 'past its wait'] as const)(
    'fetches no uncovered week for a late cache answer whose reread after the delta comes once the read is %s',
    async (end) => {
      // Copying the fixture gives this cache a new, unanswered host identity.
      const host = { ...answeredHost() };
      const first = deferred<CalendarRangeCacheResult>();
      const reread = deferred<CalendarRangeCacheResult>();
      host.calendarRange
        .mockReturnValueOnce(first.promise)
        .mockReturnValueOnce(reread.promise);
      const fetchPage = vi.fn(async () => page());
      const stop = new AbortController();
      const { result } = read(host, {
        signal: stop.signal,
        direct: async () => {
          throw new TypeError('Failed to fetch');
        },
        fetchPage,
        sync: {
          caughtUp: () => false,
          catchUp: vi.fn(async (): Promise<CalendarCatchUp> => 'held'),
        },
      });
      const watched = settlement(result);

      // The server read fails; the starting cache answers just inside the
      // wait, and its delta holds the read, which reads the week again.
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS + 9_990);
      first.resolve(covered());
      await vi.advanceTimersByTimeAsync(0);
      expect(host.calendarRange).toHaveBeenCalledTimes(2);
      if (end === 'cancelled') stop.abort();
      else await vi.advanceTimersByTimeAsync(20);
      await watched.settled;
      expect(watched.state.outcome?.status).toBe('rejected');

      // The reread then finds a gap.
      reread.resolve(
        covered({
          gaps: [
            {
              kind: 'timed',
              start: Date.parse(week.start),
              end: Date.parse(week.end),
            },
          ],
        })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(fetchPage).not.toHaveBeenCalled();
    }
  );

  it('refetches no unreadable occurrence a late cache answer finds once its wait is over', async () => {
    // Copying the fixture gives this cache a new, unanswered host identity.
    const host = { ...answeredHost() };
    const first = deferred<CalendarRangeCacheResult>();
    const records =
      deferred<Awaited<ReturnType<typeof host.readRecordsByKeys>>>();
    host.calendarRange.mockReturnValueOnce(first.promise);
    host.readRecordsByKeys.mockReturnValueOnce(records.promise);
    const fetchPage = vi.fn(async () => page());
    const { result } = read(host, {
      direct: async () => {
        throw new TypeError('Failed to fetch');
      },
      fetchPage,
    });
    const watched = settlement(result);

    // The starting cache answers just inside the wait, which ends while it
    // reads the week's occurrences.
    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS + 9_990);
    first.resolve(covered());
    await vi.advanceTimersByTimeAsync(0);
    expect(host.readRecordsByKeys).toHaveBeenCalledOnce();
    await vi.advanceTimersByTimeAsync(20);
    await watched.settled;
    expect(watched.state.outcome?.status).toBe('rejected');

    // None of them is readable.
    records.resolve({ revision: '2' as never, records: [] });
    await vi.advanceTimersByTimeAsync(0);
    expect(fetchPage).not.toHaveBeenCalled();
  });

  it('asks nothing of a cache that is current', async () => {
    const host = answeredHost();
    const current = sync('current');
    const { result, span, direct } = read(host, { sync: current });

    await expect(result).resolves.toMatchObject({ source: 'cache' });
    expect(direct).not.toHaveBeenCalled();
    expect(host.calendarRange).toHaveBeenCalledOnce();
    expect(current.catchUp).not.toHaveBeenCalled();
    expect(span.attributes['calendar.read.catch_up']).toBeUndefined();
  });

  it.each(['already answering', 'starting'] as const)(
    'catches up first when the server shows newer data while a host %s reads the range',
    async (mode) => {
      const answered = answeredHost();
      // A copy the cache never answered through: its read is the startup read.
      const host = mode === 'starting' ? { ...answered } : answered;
      const first = deferred<CalendarRangeCacheResult>();
      host.calendarRange.mockReturnValueOnce(first.promise);
      let current = true;
      const catchUp = vi.fn(async (): Promise<CalendarCatchUp> => 'held');
      const { result, direct } = read(host, {
        sync: { caughtUp: () => current, catchUp },
      });
      await vi.advanceTimersByTimeAsync(10);
      expect(host.calendarRange).toHaveBeenCalledOnce();

      // Another viewport shows the server's answer before this range lands.
      current = false;
      first.resolve(covered());

      await expect(result).resolves.toMatchObject({ source: 'cache' });
      expect(direct).not.toHaveBeenCalled();
      expect({
        catchUps: catchUp.mock.calls.length,
        ranges: host.calendarRange.mock.calls.length,
      }).toEqual({ catchUps: 1, ranges: 2 });
    }
  );
});

describe('a ready cache path once its viewport stops waiting', () => {
  const offline = async () => {
    throw new TypeError('Failed to fetch');
  };
  const gap = () =>
    covered({
      occurrenceKeys: [],
      gaps: [
        {
          kind: 'timed',
          start: Date.parse(week.start),
          end: Date.parse(week.end),
        },
      ],
    });

  it.each(['cancelled', 'past its wait'] as const)(
    'starts no delta for a first answer that comes once the read is %s',
    async (end) => {
      const host = answeredHost();
      const first = deferred<CalendarRangeCacheResult>();
      host.calendarRange.mockReturnValueOnce(first.promise);
      const catchUp = vi.fn(async (): Promise<CalendarCatchUp> => 'held');
      const stop = new AbortController();
      const { result } = read(host, {
        signal: stop.signal,
        direct: offline,
        sync: { caughtUp: () => false, catchUp },
      });
      const watched = settlement(result);

      // The server read fails, and the viewport stops waiting for the cache.
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      if (end === 'cancelled') stop.abort();
      else await vi.advanceTimersByTimeAsync(10_000);
      await watched.settled;
      expect(watched.state.outcome?.status).toBe('rejected');

      first.resolve(covered());
      await vi.advanceTimersByTimeAsync(0);
      expect(catchUp).not.toHaveBeenCalled();
      expect(host.calendarRange).toHaveBeenCalledOnce();
    }
  );

  it('fetches no uncovered week for a first answer that comes once its wait is over', async () => {
    const host = answeredHost();
    const first = deferred<CalendarRangeCacheResult>();
    host.calendarRange.mockReturnValueOnce(first.promise);
    const fetchPage = vi.fn(async () => page());
    const { result } = read(host, { direct: offline, fetchPage });
    const watched = settlement(result);

    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS + 10_000);
    await watched.settled;
    expect(watched.state.outcome?.status).toBe('rejected');

    first.resolve(gap());
    await vi.advanceTimersByTimeAsync(0);
    expect(fetchPage).not.toHaveBeenCalled();
  });

  it('reads the week no further once its wait ends while a gap page is out', async () => {
    const host = answeredHost();
    host.calendarRange.mockResolvedValueOnce(gap());
    const pending = deferred<CalendarOccurrencePage>();
    const fetchPage = vi.fn(() => pending.promise);
    const { result } = read(host, { direct: offline, fetchPage });
    const watched = settlement(result);

    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS + 10_000);
    await watched.settled;
    expect(watched.state.outcome?.status).toBe('rejected');
    expect(fetchPage).toHaveBeenCalledOnce();

    // The page answered commits its coverage, and nothing reads it back.
    pending.resolve(page());
    await vi.advanceTimersByTimeAsync(0);
    expect(host.calendarCommit).toHaveBeenCalledOnce();
    expect(host.calendarRange).toHaveBeenCalledOnce();
    expect(host.readRecordsByKeys).not.toHaveBeenCalled();
  });

  it('selects no further page of records once its wait ends', async () => {
    const host = answeredHost();
    host.calendarRange.mockResolvedValueOnce(
      covered({
        occurrenceKeys: Array.from(
          { length: MAX_RECORD_SELECTION_PAGE_SIZE + 1 },
          (_, index) => `GraphqlCalendarOccurrence:event-${index}:a`
        ),
      })
    );
    const records =
      deferred<Awaited<ReturnType<typeof host.readRecordsByKeys>>>();
    host.readRecordsByKeys.mockReturnValueOnce(records.promise);
    const { result } = read(host, { direct: offline });
    const watched = settlement(result);

    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS + 10_000);
    await watched.settled;
    expect(watched.state.outcome?.status).toBe('rejected');
    expect(host.readRecordsByKeys).toHaveBeenCalledOnce();

    records.resolve({ revision: '2' as never, records: [] });
    await vi.advanceTimersByTimeAsync(0);
    expect(host.readRecordsByKeys).toHaveBeenCalledOnce();
  });

  it.each(['cancelled', 'past its wait'] as const)(
    'selects no further page of the older cached week once the read is %s',
    async (end) => {
      const host = answeredHost();
      host.calendarRange.mockResolvedValueOnce(
        covered({
          occurrenceKeys: Array.from(
            { length: MAX_RECORD_SELECTION_PAGE_SIZE + 1 },
            (_, index) => `GraphqlCalendarOccurrence:event-${index}:a`
          ),
        })
      );
      const records =
        deferred<Awaited<ReturnType<typeof host.readRecordsByKeys>>>();
      host.readRecordsByKeys.mockReturnValueOnce(records.promise);
      const stop = new AbortController();
      // A cache it cannot bring forward keeps the week it holds in case the
      // server fails, which it does.
      const { result } = read(host, {
        signal: stop.signal,
        direct: offline,
        sync: { caughtUp: () => false, catchUp: async () => 'behind' },
      });
      const watched = settlement(result);

      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      expect(host.readRecordsByKeys).toHaveBeenCalledOnce();
      if (end === 'cancelled') stop.abort(new Error('viewport left'));
      else await vi.advanceTimersByTimeAsync(10_000);
      await watched.settled;
      expect(watched.state.outcome?.status).toBe('rejected');

      records.resolve({ revision: '2' as never, records: [] });
      await vi.advanceTimersByTimeAsync(0);
      expect(host.readRecordsByKeys).toHaveBeenCalledOnce();
    }
  );

  it.each(['a ready host', 'a starting host'] as const)(
    'starts no further page on %s once the query cancels as its page lands',
    async (kind) => {
      // A copy of the host has never answered a calendar read: it is starting.
      const host =
        kind === 'a ready host' ? answeredHost() : { ...answeredHost() };
      const first = deferred<CalendarRangeCacheResult>();
      host.calendarRange.mockReturnValueOnce(first.promise);
      const pending = deferred<CalendarOccurrencePage>();
      const fetchPage = vi
        .fn(async () => page())
        .mockReturnValueOnce(pending.promise);
      const controller = new AbortController();
      const reason = new Error('viewport left');
      const { result } = read(host, {
        signal: controller.signal,
        direct: offline,
        fetchPage,
      });
      const watched = settlement(result);
      if (kind === 'a starting host')
        await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      first.resolve(gap());
      await vi.advanceTimersByTimeAsync(0);
      expect(fetchPage).toHaveBeenCalledOnce();

      // The page asks for the next one in the turn the query cancels.
      pending.resolve({ ...page(), hasNextPage: true, endCursor: 'next' });
      controller.abort(reason);
      await watched.settled;
      await vi.advanceTimersByTimeAsync(0);
      expect(watched.state.outcome).toEqual({ status: 'rejected', reason });
      expect(fetchPage).toHaveBeenCalledOnce();
      expect(host.calendarCommit).not.toHaveBeenCalled();
    }
  );

  it('leaves no listener on the query once its wait ends while a page is out', async () => {
    const host = answeredHost();
    host.calendarRange.mockResolvedValueOnce(gap());
    const pending = deferred<CalendarOccurrencePage>();
    const controller = new AbortController();
    const added = vi.spyOn(controller.signal, 'addEventListener');
    const removed = vi.spyOn(controller.signal, 'removeEventListener');
    const { result } = read(host, {
      signal: controller.signal,
      direct: offline,
      fetchPage: () => pending.promise,
    });
    const watched = settlement(result);
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS + 10_000);
      await watched.settled;
      expect(watched.state.outcome?.status).toBe('rejected');

      // Each listener was removed, or added under a signal that has aborted.
      const left = added.mock.calls.filter(
        ([type, listener, options]) =>
          type === 'abort' &&
          !(typeof options === 'object' && options.signal?.aborted) &&
          !removed.mock.calls.some(([, other]) => other === listener)
      );
      expect(added).toHaveBeenCalled();
      expect(left).toEqual([]);
    } finally {
      pending.resolve(page());
      await vi.advanceTimersByTimeAsync(0);
    }
  });
});
