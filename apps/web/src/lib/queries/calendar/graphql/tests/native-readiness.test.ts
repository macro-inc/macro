import 'fake-indexeddb/auto';
import { ok } from 'neverthrow';
import { createEffect, createRoot } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { readCalendarList } from '../../calendars';
import { calendarOccurrencesReadSampling } from '../../occurrences';
import { calendarCacheAnswered, markCalendarCacheAnswered } from '../readiness';
import { whenCacheHostStarted } from '../use-calendar-cache';
import { readCalendarViewport } from '../viewport';
import {
  answeredHost,
  covered,
  deferred,
  fakeSpan,
  never,
  serverData,
  settlement,
  week,
} from './viewport.test-helpers';

const mocks = vi.hoisted(() => ({
  listCalendars: vi.fn(),
  graphqlQuery: vi.fn(),
}));

vi.mock('@service-email/client', () => ({
  emailClient: {
    listCalendars: mocks.listCalendars,
  },
}));

vi.mock('@service-storage/graphql-soup', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@service-storage/graphql-soup')>()),
  getGraphqlSoupClient: () => ({ query: mocks.graphqlQuery }),
}));

beforeEach(() => {
  vi.useFakeTimers();
  mocks.listCalendars.mockReset();
  mocks.graphqlQuery.mockReset();
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe('phone reads while the native cache is opening', () => {
  it('reads the server at once, asking the cache nothing, while its engine is opening', async () => {
    const host = {
      ...answeredHost(),
      isReady: () => false,
      whenReady: () => never<void>(),
    };
    let ranInSpan = false;
    const baseSpan = fakeSpan();
    const span = {
      ...baseSpan,
      run: <T>(work: () => T): T => {
        ranInSpan = true;
        return work();
      },
    };
    const direct = vi.fn(async () => serverData);

    const answer = await readCalendarViewport(host, week, {
      direct,
      span,
      skipUnopened: true,
    });

    expect(answer).toEqual({
      source: 'direct',
      data: serverData,
      fallback: 'not-ready',
    });
    expect(host.calendarRange).not.toHaveBeenCalled();
    expect(direct).toHaveBeenCalledOnce();
    expect(ranInSpan).toBe(true);
    expect(span.attributes).toMatchObject({
      'calendar.cache.host_ready': false,
      'calendar.cache.answered': false,
      'calendar.read.deadline_exceeded': false,
      'calendar.read.fallback_reason': 'not-ready',
      'calendar.read.source': 'direct',
      'calendar.read.outcome': 'direct',
      'cache_read.waited_ms': 0,
    });
  });

  it('answers from the cache once it opens when the server read fails offline', async () => {
    let open = false;
    const opened = deferred<void>();
    const host = {
      ...answeredHost(),
      isReady: () => open,
      whenReady: () => opened.promise,
    };
    host.calendarRange.mockResolvedValueOnce(covered());
    const span = fakeSpan();
    const result = readCalendarViewport(host, week, {
      direct: async () => {
        throw new TypeError('Failed to fetch');
      },
      span,
      skipUnopened: true,
    });
    const watched = settlement(result);

    await vi.advanceTimersByTimeAsync(250);
    expect(host.calendarRange).not.toHaveBeenCalled();
    expect(watched.state.outcome).toBeUndefined();

    open = true;
    opened.resolve();
    const answer = await result;

    expect(answer.source).toBe('cache');
    expect(host.calendarRange).toHaveBeenCalledOnce();
    expect(span.attributes).toMatchObject({
      'calendar.cache.host_ready': false,
      'calendar.read.source': 'cache',
      'calendar.read.outcome': 'cache',
    });
  });

  it('records the wait and a failed or cancelled outcome when a read does not finish', async () => {
    const failedHost = {
      ...answeredHost(),
      isReady: () => false,
      whenReady: async () => {},
    };
    const failedSpan = fakeSpan();
    await expect(
      readCalendarViewport(failedHost, week, {
        direct: async () => {
          throw new Error('offline');
        },
        span: failedSpan,
        skipUnopened: true,
      })
    ).rejects.toThrow('offline');
    expect(failedSpan.attributes).toMatchObject({
      'calendar.cache.host_ready': false,
      'calendar.read.outcome': 'failed',
      'cache_read.waited_ms': expect.any(Number),
    });

    const cancel = new AbortController();
    const cancelledHost = { ...answeredHost() };
    cancelledHost.calendarRange.mockImplementationOnce(never);
    const cancelledSpan = fakeSpan();
    const pending = readCalendarViewport(cancelledHost, week, {
      direct: async () => serverData,
      signal: cancel.signal,
      span: cancelledSpan,
    });
    await vi.advanceTimersByTimeAsync(120);
    cancel.abort(new Error('closed'));
    await expect(pending).rejects.toThrow('closed');
    expect(cancelledSpan.attributes).toMatchObject({
      'calendar.read.outcome': 'cancelled',
      'cache_read.waited_ms': 120,
    });
  });

  it('keeps native read spans unsampled until the cache opens and answers', () => {
    let open = false;
    const host = {
      isReady: () => open,
    };

    expect(calendarOccurrencesReadSampling(host, true)).toBe('always');
    expect(calendarOccurrencesReadSampling(host, false)).toBe('perf');

    open = true;
    expect(calendarOccurrencesReadSampling(host, true)).toBe('always');

    markCalendarCacheAnswered(host);
    expect(calendarOccurrencesReadSampling(host, true)).toBe('perf');
    expect(
      calendarOccurrencesReadSampling({ ...host, disabled: true }, true)
    ).toBe('always');
  });

  it('reads the calendar list from REST at once while the cache is opening', async () => {
    mocks.listCalendars.mockResolvedValueOnce(
      ok({
        calendars: [
          {
            id: 'cal-1',
            emailLinkId: 'link-1',
            emailAddress: 'user@example.test',
            provider: 'outlook',
            name: 'Calendar',
            color: '#3b82f6',
            isPrimary: true,
            isWritable: true,
            isSubscription: false,
          },
        ],
      })
    );

    const calendars = await readCalendarList(
      { isReady: () => false },
      false,
      true
    );

    expect(calendars).toHaveLength(1);
    expect(mocks.listCalendars).toHaveBeenCalledOnce();
    expect(mocks.graphqlQuery).not.toHaveBeenCalled();
  });

  it('starts cache work once the engine has finished starting', async () => {
    const opened = deferred<void>();
    const host = { isReady: () => false, whenReady: () => opened.promise };
    const started = vi.fn();
    whenCacheHostStarted(host, started);
    await vi.advanceTimersByTimeAsync(0);
    expect(started).not.toHaveBeenCalled();

    opened.resolve();
    await vi.advanceTimersByTimeAsync(0);
    expect(started).toHaveBeenCalledOnce();
  });

  it('starts cache work at once on a paused host, as before', () => {
    const started = vi.fn();
    whenCacheHostStarted(
      { disabled: true, isReady: () => false, whenReady: never<void> },
      started
    );
    expect(started).toHaveBeenCalledOnce();
  });

  it('does not start cache work cancelled before the host opens', async () => {
    let open = false;
    const opened = deferred<void>();
    const started = vi.fn();
    const cancel = whenCacheHostStarted(
      { isReady: () => open, whenReady: () => opened.promise },
      started
    );
    cancel();
    open = true;
    opened.resolve();
    await vi.advanceTimersByTimeAsync(0);
    expect(started).not.toHaveBeenCalled();
  });

  it('tells views when a host first answers', () => {
    const host = {};
    const states: boolean[] = [];
    const dispose = createRoot((done) => {
      createEffect(() => {
        states.push(calendarCacheAnswered(host));
      });
      return done;
    });
    try {
      markCalendarCacheAnswered(host);
      markCalendarCacheAnswered(host);
      expect(states).toEqual([false, true]);
    } finally {
      dispose();
    }
  });
});
