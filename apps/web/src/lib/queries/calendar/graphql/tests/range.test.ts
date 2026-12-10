import type {
  CalendarRangeCacheArgs,
  CalendarRangeCacheResult,
} from '@graphql-cache/index';
import { CalendarSyncStatus } from '@service-storage/generated/schemas/calendarSyncStatus';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createCalendarOccurrenceQueryRange } from '../../occurrences';
import {
  beginCalendarSyncStatusSample,
  type CalendarOccurrencePage,
  calendarGapWindows,
  epochDay,
  fetchCalendarWindow,
  latestCalendarSyncStatus,
  lowestWatermark,
  readCalendarRange,
  recordCalendarSyncStatus,
  toCalendarRangeArgs,
  UncachedCalendarPageError,
} from '../range';
import { calendarCacheAnswered } from '../readiness';
import { graphqlOccurrence } from './fixtures';

vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: vi.fn(),
}));

const DAY_MS = 86_400_000;
const NOT_READY = { kind: 'not-ready', later: expect.any(Function) };
const weekStart = new Date(2026, 9, 5);
const weekEnd = new Date(2026, 9, 12);
const week = createCalendarOccurrenceQueryRange(weekStart, weekEnd);

const range = (
  overrides: Partial<Extract<CalendarRangeCacheResult, { kind: 'range' }>>
): CalendarRangeCacheResult => ({
  kind: 'range',
  revision: '1' as never,
  occurrenceKeys: [],
  gaps: [],
  freshness: 'fresh',
  uncertainEventKeys: [],
  optimistic: false,
  watermark: null,
  ...overrides,
});

const page = (
  overrides: Partial<CalendarOccurrencePage> = {}
): CalendarOccurrencePage => ({
  nodes: [],
  hasNextPage: false,
  endCursor: null,
  syncStatus: 'READY',
  watermark: [{ linkId: 'link-1', seq: '9' }],
  ...overrides,
});

function fakeHost(results: CalendarRangeCacheResult[]) {
  return {
    calendarRange: vi.fn(async () => {
      const next = results.shift();
      if (!next) throw new Error('unexpected calendarRange');
      return next;
    }),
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
}

async function readData(...args: Parameters<typeof readCalendarRange>) {
  const read = await readCalendarRange(...args);
  if (read.kind !== 'range') throw new Error(`expected a range: ${read.kind}`);
  return read.data;
}

describe('readCalendarRange', () => {
  beforeEach(() =>
    recordCalendarSyncStatus(
      CalendarSyncStatus.ready,
      beginCalendarSyncStatusSample()
    )
  );
  afterEach(() => vi.useRealTimers());

  it('shares cache startup while reading each requested range', async () => {
    vi.useFakeTimers();
    const nextWeek = createCalendarOccurrenceQueryRange(
      new Date(2026, 9, 12),
      new Date(2026, 9, 19)
    );
    let answer!: (value: CalendarRangeCacheResult) => void;
    const host = {
      ...fakeHost([]),
      calendarRange: vi.fn(async (_args: CalendarRangeCacheArgs) =>
        range({ occurrenceKeys: ['GraphqlCalendarOccurrence:next:a'] })
      ),
    };
    host.calendarRange.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          answer = resolve;
        })
    );
    const first = readCalendarRange(host, week);
    const second = readCalendarRange(host, nextWeek);
    await vi.advanceTimersByTimeAsync(400);
    expect(host.calendarRange).toHaveBeenCalledTimes(1);
    answer(range({ occurrenceKeys: ['GraphqlCalendarOccurrence:first:a'] }));
    expect((await first).kind).toBe('range');
    expect((await second).kind).toBe('range');
    expect(host.calendarRange.mock.calls).toEqual([
      [toCalendarRangeArgs(week)],
      [toCalendarRangeArgs(nextWeek)],
    ]);
    expect(host.readRecordsByKeys).toHaveBeenCalledWith(
      expect.objectContaining({ keys: ['GraphqlCalendarOccurrence:first:a'] })
    );
    expect(host.readRecordsByKeys).toHaveBeenCalledWith(
      expect.objectContaining({ keys: ['GraphqlCalendarOccurrence:next:a'] })
    );
  });

  it('gives joining readers only the remaining startup budget', async () => {
    vi.useFakeTimers();
    const host = {
      ...fakeHost([]),
      calendarRange: vi.fn(
        () => new Promise<CalendarRangeCacheResult>(() => {})
      ),
    };
    const first = readCalendarRange(host, week, { headStartMs: 1000 });
    await vi.advanceTimersByTimeAsync(600);
    let joined = false;
    const second = readCalendarRange(host, week, { headStartMs: 1000 }).then(
      (result) => {
        joined = true;
        return result;
      }
    );
    await vi.advanceTimersByTimeAsync(399);
    expect(joined).toBe(false);
    await vi.advanceTimersByTimeAsync(1);
    await expect(first).resolves.toEqual(NOT_READY);
    await expect(second).resolves.toEqual(NOT_READY);
    await expect(readCalendarRange(host, week)).resolves.toEqual(NOT_READY);
    expect(host.calendarRange).toHaveBeenCalledTimes(1);
  });

  it('answers a covered viewport without the network', async () => {
    const host = fakeHost([
      range({
        occurrenceKeys: ['GraphqlCalendarOccurrence:event-1:a'],
      }),
    ]);
    const fetchPage = vi.fn();
    const data = await readData(host, week, { fetchPage });
    expect(fetchPage).not.toHaveBeenCalled();
    expect(host.calendarCommit).not.toHaveBeenCalled();
    expect(host.calendarRange).toHaveBeenCalledWith(toCalendarRangeArgs(week));
    expect(data?.items).toHaveLength(1);
    expect(data?.items[0]?.event.title).toBe('Standup');
    expect(data?.syncStatus).toBe(CalendarSyncStatus.ready);
  });

  it('fetches only the gaps, commits their coverage, and rereads', async () => {
    const args = toCalendarRangeArgs(week);
    const gapStart = args.startMs + 3 * DAY_MS;
    const host = fakeHost([
      range({
        gaps: [
          { kind: 'timed', start: gapStart, end: args.endMs },
          { kind: 'allDay', start: args.startDay + 3, end: args.endDay },
        ],
      }),
      range({ occurrenceKeys: ['GraphqlCalendarOccurrence:event-1:b'] }),
    ]);
    const fetchPage = vi
      .fn()
      .mockResolvedValueOnce(
        page({
          hasNextPage: true,
          endCursor: 'next',
          watermark: [
            { linkId: 'link-1', seq: '9' },
            { linkId: 'link-2', seq: '4' },
          ],
        })
      )
      .mockResolvedValueOnce(
        page({
          syncStatus: 'SYNCING',
          watermark: [
            { linkId: 'link-1', seq: '7' },
            { linkId: 'link-2', seq: '5' },
          ],
        })
      );

    const data = await readData(host, week, { fetchPage });

    expect(fetchPage).toHaveBeenCalledTimes(2);
    expect(fetchPage.mock.calls[0]?.[0]).toEqual({
      start: new Date(gapStart).toISOString(),
      end: new Date(args.endMs).toISOString(),
      startDate: '2026-10-08',
      endDate: '2026-10-12',
      first: 2000,
    });
    expect(fetchPage.mock.calls[1]?.[0]).toMatchObject({ after: 'next' });
    expect(host.calendarCommit).toHaveBeenCalledTimes(1);
    expect(host.calendarCommit).toHaveBeenCalledWith(
      {
        coverage: [
          { kind: 'timed', start: gapStart, end: args.endMs },
          {
            kind: 'allDay',
            start: epochDay('2026-10-08'),
            end: epochDay('2026-10-12'),
          },
        ],
        watermark: {
          kind: 'merge',
          links: [
            { linkId: 'link-1', seq: '7' },
            { linkId: 'link-2', seq: '4' },
          ],
        },
      },
      expect.any(String)
    );
    expect(host.calendarRange).toHaveBeenCalledTimes(2);
    expect(data?.items).toHaveLength(1);
    expect(data?.syncStatus).toBe(CalendarSyncStatus.syncing);
    expect(latestCalendarSyncStatus()).toBe(CalendarSyncStatus.syncing);
  });

  it('does not commit coverage when a page fails', async () => {
    const host = fakeHost([
      range({
        gaps: [{ kind: 'timed', start: 0, end: DAY_MS }],
      }),
    ]);
    const fetchPage = vi.fn().mockRejectedValue(new Error('offline'));
    await expect(readCalendarRange(host, week, { fetchPage })).rejects.toThrow(
      'offline'
    );
    expect(host.calendarCommit).not.toHaveBeenCalled();
  });

  it('refetches a covered viewport whose occurrences cannot be read', async () => {
    const args = toCalendarRangeArgs(week);
    const key = 'GraphqlCalendarOccurrence:event-1:a';
    const host = fakeHost([
      range({ occurrenceKeys: [key] }),
      range({ occurrenceKeys: [key] }),
    ]);
    // A record cached by a build that selected fewer fields reads as a miss.
    host.readRecordsByKeys.mockResolvedValueOnce({
      revision: '2' as never,
      records: [],
    });
    const fetchPage = vi.fn().mockResolvedValue(page());

    const data = await readData(host, week, { fetchPage });

    expect(fetchPage).toHaveBeenCalledTimes(1);
    expect(fetchPage.mock.calls[0]?.[0]).toEqual({
      start: week.start,
      end: week.end,
      startDate: week.startDate,
      endDate: week.endDate,
      first: 2000,
    });
    expect(host.calendarCommit).toHaveBeenCalledWith(
      {
        coverage: [
          { kind: 'timed', start: args.startMs, end: args.endMs },
          { kind: 'allDay', start: args.startDay, end: args.endDay },
        ],
        watermark: { kind: 'merge', links: [{ linkId: 'link-1', seq: '9' }] },
      },
      expect.any(String)
    );
    expect(host.calendarRange).toHaveBeenCalledTimes(2);
    expect(data.items).toHaveLength(1);
  });

  it('refetches an unreadable occurrence once per host', async () => {
    const key = 'GraphqlCalendarOccurrence:event-1:a';
    const host = fakeHost([
      range({ occurrenceKeys: [key] }),
      range({ occurrenceKeys: [key] }),
      range({ occurrenceKeys: [key] }),
    ]);
    host.readRecordsByKeys.mockResolvedValue({
      revision: '2' as never,
      records: [],
    });
    const fetchPage = vi.fn().mockResolvedValue(page());

    expect((await readData(host, week, { fetchPage })).items).toEqual([]);
    expect((await readData(host, week, { fetchPage })).items).toEqual([]);

    expect(fetchPage).toHaveBeenCalledTimes(1);
    expect(host.calendarRange).toHaveBeenCalledTimes(3);
  });

  it('answers with what it read when the refetch fails, and retries later', async () => {
    const key = 'GraphqlCalendarOccurrence:event-1:a';
    const host = fakeHost([
      range({ occurrenceKeys: [key] }),
      range({ occurrenceKeys: [key] }),
      range({ occurrenceKeys: [key] }),
    ]);
    host.readRecordsByKeys
      .mockResolvedValueOnce({ revision: '2' as never, records: [] })
      .mockResolvedValueOnce({ revision: '2' as never, records: [] });
    const fetchPage = vi
      .fn()
      .mockRejectedValueOnce(new Error('offline'))
      .mockResolvedValueOnce(page());

    expect((await readData(host, week, { fetchPage })).items).toEqual([]);
    expect(host.calendarCommit).not.toHaveBeenCalled();

    expect((await readData(host, week, { fetchPage })).items).toHaveLength(1);
    expect(fetchPage).toHaveBeenCalledTimes(2);
    expect(host.calendarCommit).toHaveBeenCalledTimes(1);
  });

  it('retries a refetch whose page the cache did not take', async () => {
    const key = 'GraphqlCalendarOccurrence:event-1:a';
    const host = fakeHost([
      range({ occurrenceKeys: [key] }),
      range({ occurrenceKeys: [key] }),
    ]);
    host.readRecordsByKeys.mockResolvedValueOnce({
      revision: '2' as never,
      records: [],
    });
    const fetchPage = vi
      .fn()
      .mockRejectedValueOnce(new UncachedCalendarPageError(page()))
      .mockResolvedValueOnce(page());

    expect((await readData(host, week, { fetchPage })).items).toHaveLength(1);
    expect(fetchPage).toHaveBeenCalledTimes(2);
    expect(host.calendarCommit).toHaveBeenCalledTimes(1);
  });

  it('answers with the occurrences a refetch fetched when the cache never takes them, and caches them on a later read', async () => {
    const fetchedKey = 'GraphqlCalendarOccurrence:event-1:a';
    const readableKey = 'GraphqlCalendarOccurrence:event-2:b';
    const host = fakeHost([
      range({ occurrenceKeys: [fetchedKey, readableKey] }),
      range({ occurrenceKeys: [fetchedKey, readableKey] }),
      range({ occurrenceKeys: [fetchedKey, readableKey] }),
    ]);
    const readable = {
      revision: '2' as never,
      records: [
        {
          recordKey: readableKey,
          record: graphqlOccurrence({
            id: 'event-2:b',
            eventId: 'event-2',
            occurrenceKey: 'b',
          }),
        },
      ],
    };
    host.readRecordsByKeys
      .mockResolvedValueOnce(readable)
      .mockResolvedValueOnce(readable);
    // The server's answer for the occurrence the cache could read stays out.
    const answered = page({
      nodes: [
        graphqlOccurrence({
          id: 'event-1:a',
          eventId: 'event-1',
          occurrenceKey: 'a',
        }),
        graphqlOccurrence({
          id: 'event-2:b',
          eventId: 'event-2',
          occurrenceKey: 'b',
          overrideTitle: 'Server copy',
        }),
      ],
    });
    const fetchPage = vi
      .fn()
      .mockRejectedValueOnce(new UncachedCalendarPageError(answered))
      .mockRejectedValueOnce(new UncachedCalendarPageError(answered))
      .mockRejectedValueOnce(new UncachedCalendarPageError(answered))
      .mockResolvedValueOnce(answered);

    const first = await readData(host, week, { fetchPage });
    expect(
      first.items.map(({ occurrence }) => occurrence.eventId).sort()
    ).toEqual(['event-1', 'event-2']);
    expect(
      first.items.find(({ occurrence }) => occurrence.eventId === 'event-2')
        ?.event.title
    ).not.toBe('Server copy');
    expect(fetchPage).toHaveBeenCalledTimes(3);
    expect(host.calendarCommit).not.toHaveBeenCalled();

    expect((await readData(host, week, { fetchPage })).items).toHaveLength(2);
    expect(fetchPage).toHaveBeenCalledTimes(4);
    expect(host.calendarCommit).toHaveBeenCalledTimes(1);
  });

  it('stops retrying a refetch once nothing waits for it, and refetches on a later read', async () => {
    const key = 'GraphqlCalendarOccurrence:event-1:a';
    const host = fakeHost([
      range({ occurrenceKeys: [key] }),
      range({ occurrenceKeys: [key] }),
      range({ occurrenceKeys: [key] }),
    ]);
    host.readRecordsByKeys
      .mockResolvedValueOnce({ revision: '2' as never, records: [] })
      .mockResolvedValueOnce({ revision: '2' as never, records: [] });
    const controller = new AbortController();
    const fetchPage = vi
      .fn()
      .mockImplementationOnce(async () => {
        setTimeout(() => controller.abort(), 0);
        throw new UncachedCalendarPageError(page());
      })
      .mockResolvedValueOnce(page());

    await expect(
      readCalendarRange(host, week, { fetchPage, signal: controller.signal })
    ).rejects.toThrow();
    expect(fetchPage).toHaveBeenCalledTimes(1);

    expect((await readData(host, week, { fetchPage })).items).toHaveLength(1);
    expect(fetchPage).toHaveBeenCalledTimes(2);
    expect(host.calendarCommit).toHaveBeenCalledTimes(1);
  });

  it('reports an unsupported host so the caller reads from REST', async () => {
    const host = fakeHost([{ kind: 'unsupported' }]);
    await expect(readCalendarRange(host, week)).resolves.toEqual({
      kind: 'unsupported',
    });
  });

  it('sends later viewports to REST after the startup budget expires', async () => {
    let answer: (result: CalendarRangeCacheResult) => void = () => {};
    const host = fakeHost([
      range({ occurrenceKeys: ['GraphqlCalendarOccurrence:event-1:a'] }),
      range({ occurrenceKeys: ['GraphqlCalendarOccurrence:event-2:b'] }),
    ]);
    host.calendarRange.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          answer = resolve;
        })
    );

    await expect(
      readCalendarRange(host, week, { headStartMs: 5 })
    ).resolves.toEqual(NOT_READY);
    const joined = await readCalendarRange(host, week, { headStartMs: 5 });
    expect(joined).toEqual(NOT_READY);
    expect(host.calendarRange).toHaveBeenCalledTimes(1);
    expect(calendarCacheAnswered(host)).toBe(false);

    answer(range({}));
    await vi.waitFor(() => expect(calendarCacheAnswered(host)).toBe(true));
    const data = await readData(host, week, { headStartMs: 5 });
    expect(data.items).toHaveLength(1);
    // A viewport past the wait still reads its own range once the host
    // answers, for when the server cannot answer it.
    if (joined.kind !== 'not-ready') throw new Error('expected not-ready');
    const late = await joined.later();
    if (late.kind !== 'range')
      throw new Error(`expected a range: ${late.kind}`);
    expect(late.data.items).toHaveLength(1);
    expect(host.readRecordsByKeys).toHaveBeenLastCalledWith(
      expect.objectContaining({
        keys: ['GraphqlCalendarOccurrence:event-2:b'],
      })
    );
  });

  it.each(['rejected', 'thrown'])(
    'retries after a %s startup failure',
    async (failure) => {
      const host = fakeHost([
        range({ occurrenceKeys: ['GraphqlCalendarOccurrence:event-1:a'] }),
      ]);
      const error = new Error('cache worker timeout');
      if (failure === 'thrown')
        host.calendarRange.mockImplementationOnce(() => {
          throw error;
        });
      else host.calendarRange.mockRejectedValueOnce(error);
      // Both viewports waiting on the first read get its error, which
      // tells the read why the cache did not answer.
      const results = await Promise.allSettled([
        readCalendarRange(host, week),
        readCalendarRange(host, week),
      ]);
      expect(results).toEqual([
        { status: 'rejected', reason: error },
        { status: 'rejected', reason: error },
      ]);
      const data = await readData(host, week);
      expect(data.items).toHaveLength(1);
      expect(calendarCacheAnswered(host)).toBe(true);
    }
  );

  it('does not count a late unsupported answer as answering', async () => {
    let answer: (result: CalendarRangeCacheResult) => void = () => {};
    const host = fakeHost([{ kind: 'unsupported' }]);
    host.calendarRange.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          answer = resolve;
        })
    );

    await expect(
      readCalendarRange(host, week, { headStartMs: 5 })
    ).resolves.toEqual(NOT_READY);
    answer({ kind: 'unsupported' });
    await vi.waitFor(async () =>
      expect(await readCalendarRange(host, week)).toEqual({
        kind: 'unsupported',
      })
    );
    expect(calendarCacheAnswered(host)).toBe(false);
  });

  it('answers not-ready at once, asking nothing, while a phone host is still opening', async () => {
    let opened = false;
    let resolveOpen!: () => void;
    const whenReady = new Promise<void>((resolve) => {
      resolveOpen = resolve;
    });
    const host = {
      ...fakeHost([
        range({ occurrenceKeys: ['GraphqlCalendarOccurrence:event-1:a'] }),
      ]),
      isReady: () => opened,
      whenReady: () => whenReady,
    };

    const initial = await readCalendarRange(host, week, {
      skipUnopened: true,
    });
    expect(initial).toEqual(NOT_READY);
    expect(host.calendarRange).not.toHaveBeenCalled();
    expect(calendarCacheAnswered(host)).toBe(false);

    if (initial.kind !== 'not-ready') throw new Error('expected not-ready');
    const latePromise = initial.later();
    expect(host.calendarRange).not.toHaveBeenCalled();

    opened = true;
    resolveOpen();
    const late = await latePromise;
    expect(late.kind).toBe('range');
    expect(host.calendarRange).toHaveBeenCalledExactlyOnceWith(
      toCalendarRangeArgs(week)
    );
    expect(calendarCacheAnswered(host)).toBe(true);
  });

  it('rejects the late read when a phone host settles without opening', async () => {
    const host = {
      ...fakeHost([]),
      isReady: () => false,
      whenReady: async () => {},
    };
    const initial = await readCalendarRange(host, week, {
      skipUnopened: true,
    });
    expect(initial).toEqual(NOT_READY);
    if (initial.kind !== 'not-ready') throw new Error('expected not-ready');
    await expect(initial.later()).rejects.toThrow('Cache host did not open');
    expect(host.calendarRange).not.toHaveBeenCalled();
  });

  it('still asks a desktop host that is opening, so it answers as it opens', async () => {
    const host = {
      ...fakeHost([
        range({ occurrenceKeys: ['GraphqlCalendarOccurrence:event-1:a'] }),
      ]),
      isReady: () => false,
      whenReady: () => new Promise<void>(() => {}),
    };

    const result = await readCalendarRange(host, week);

    expect(result.kind).toBe('range');
    expect(host.calendarRange).toHaveBeenCalledOnce();
  });
});

describe('calendarGapWindows', () => {
  it('fetches timed gaps with their local dates', () => {
    const start = new Date(2026, 9, 5, 10).getTime();
    const end = new Date(2026, 9, 5, 14).getTime();
    expect(calendarGapWindows([{ kind: 'timed', start, end }])).toEqual([
      {
        input: {
          start: new Date(start).toISOString(),
          end: new Date(end).toISOString(),
          startDate: '2026-10-05',
          endDate: '2026-10-06',
        },
        coverage: [
          { kind: 'timed', start, end },
          {
            kind: 'allDay',
            start: epochDay('2026-10-05'),
            end: epochDay('2026-10-06'),
          },
        ],
      },
    ]);
  });

  it('fetches all-day gaps no timed window spans at local midnight', () => {
    const day = epochDay('2026-10-20');
    const windows = calendarGapWindows([
      { kind: 'allDay', start: day, end: day + 2 },
    ]);
    expect(windows).toEqual([
      {
        input: {
          start: new Date(2026, 9, 20).toISOString(),
          end: new Date(2026, 9, 22).toISOString(),
          startDate: '2026-10-20',
          endDate: '2026-10-22',
        },
        coverage: [
          {
            kind: 'timed',
            start: new Date(2026, 9, 20).getTime(),
            end: new Date(2026, 9, 22).getTime(),
          },
          { kind: 'allDay', start: day, end: day + 2 },
        ],
      },
    ]);
    const timedStart = new Date(2026, 9, 20).getTime();
    expect(
      calendarGapWindows([
        { kind: 'timed', start: timedStart, end: timedStart + 2 * DAY_MS },
        { kind: 'allDay', start: day, end: day + 2 },
      ])
    ).toHaveLength(1);
  });
});

describe('lowestWatermark', () => {
  it('keeps the lowest sequence each link reported', () => {
    expect(
      lowestWatermark([
        [{ linkId: 'a', seq: '18446744073709551' }],
        [
          { linkId: 'a', seq: '9' },
          { linkId: 'b', seq: '3' },
        ],
      ])
    ).toEqual([
      { linkId: 'a', seq: '9' },
      { linkId: 'b', seq: '3' },
    ]);
  });
});

describe('fetchCalendarWindow', () => {
  it('keeps the status of the later request when an earlier one finishes last', async () => {
    const host = fakeHost([]);
    const window = calendarGapWindows([
      { kind: 'timed', start: weekStart.getTime(), end: weekEnd.getTime() },
    ])[0]!;
    let finishEarlier!: () => void;
    const earlierDone = new Promise<void>((resolve) => {
      finishEarlier = resolve;
    });
    const earlier = fetchCalendarWindow(host, window, async () => {
      await earlierDone;
      return page({ syncStatus: 'READY' });
    });
    await fetchCalendarWindow(host, window, async () =>
      page({ syncStatus: 'SYNCING' })
    );
    finishEarlier();
    await earlier;
    expect(latestCalendarSyncStatus()).toBe(CalendarSyncStatus.syncing);
  });
});
