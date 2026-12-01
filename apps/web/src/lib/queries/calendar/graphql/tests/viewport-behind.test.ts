import type { CalendarRangeCacheResult } from '@graphql-cache/index';
import { MAX_RECORD_SELECTION_PAGE_SIZE } from '@graphql-cache/protocol';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { CACHE_READ_DEADLINE_MS } from '../../../cache-read';
import type { CalendarOccurrencePage } from '../range';
import type { CalendarCatchUp } from '../sync-controller';

import {
  answeredHost,
  covered,
  DAY_MS,
  deferred,
  handoffBlocked,
  KEY,
  never,
  page,
  read,
  serverData,
  settlement,
  week,
} from './viewport.test-helpers';

vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: vi.fn(),
}));

beforeEach(() => vi.useFakeTimers());
afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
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
      'calendar.read.source': 'direct',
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

  it.each([
    ['reads the server', 'behind', { source: 'direct', reads: 2, direct: 1 }],
    [
      'answers from the cache',
      'current',
      { source: 'cache', reads: 3, direct: 0 },
    ],
  ] as const)(
    '%s for a week its pending write stopped shaping between its reads once a delta answers %s',
    async (_, outcome, expected) => {
      const host = answeredHost();
      // The first read shows a pending delete; it fails before the second, so
      // the week holds the event again, which the server no longer has.
      host.calendarRange
        .mockResolvedValueOnce(
          covered({ occurrenceKeys: [], optimistic: true })
        )
        .mockResolvedValueOnce(covered());
      const catchUp = vi.fn(async (): Promise<CalendarCatchUp> => outcome);
      const { result, span, direct } = read(host, {
        sync: { caughtUp: () => false, catchUp },
      });

      const settled = await result;
      expect({
        source: settled.source,
        deltas: catchUp.mock.calls.length,
        reads: host.calendarRange.mock.calls.length,
        direct: vi.mocked(direct).mock.calls.length,
      }).toEqual({ ...expected, deltas: 1 });
      expect(span.attributes).toMatchObject({
        'calendar.read.pending_write': true,
        'calendar.read.pending_write_reread': 'settled',
        'calendar.read.catch_up': outcome,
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
