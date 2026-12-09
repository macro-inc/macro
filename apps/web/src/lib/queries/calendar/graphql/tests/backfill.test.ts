import type { CalendarRangeCacheResult } from '@graphql-cache/index';
import type { CalendarRangeInput } from '@service-storage/graphql/generated/graphql';
import { describe, expect, it, vi } from 'vitest';
import { calendarBackfillMonths, runCalendarBackfill } from '../backfill';

vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: vi.fn(),
}));

const covered: CalendarRangeCacheResult = {
  kind: 'range',
  revision: '1' as never,
  occurrenceKeys: [],
  gaps: [],
  freshness: 'fresh',
  uncertainEventKeys: [],
  optimistic: false,
  watermark: [{ linkId: 'link-1', seq: '1' }],
};

describe('calendarBackfillMonths', () => {
  it('starts at this month and alternates outward within the served range', () => {
    const now = new Date(2026, 9, 7, 15);
    const months = calendarBackfillMonths(now, 2);
    expect(months.map((range) => range.startDate)).toEqual([
      '2026-10-01',
      '2026-11-01',
      '2026-09-01',
      '2026-12-01',
      '2026-08-01',
    ]);
    expect(months[0]?.endDate).toBe('2026-11-01');
  });

  it('clamps the oldest month to the served history', () => {
    const now = new Date(2026, 9, 7, 15);
    const oldest = calendarBackfillMonths(now).at(-1);
    expect(oldest?.startDate).toBe('2025-10-08');
    expect(oldest?.endDate).toBe('2025-11-01');
  });
});

describe('runCalendarBackfill', () => {
  it('skips covered months and fetches gaps through hydration', async () => {
    const now = new Date(2026, 9, 7, 15);
    const months = calendarBackfillMonths(now, 1);
    const gapStart = Date.parse(months[1]?.start ?? '');
    const gapEnd = Date.parse(months[1]?.end ?? '');
    const host = {
      calendarRange: vi
        .fn()
        .mockResolvedValue(covered)
        .mockResolvedValueOnce(covered)
        .mockResolvedValueOnce({
          ...covered,
          gaps: [{ kind: 'timed', start: gapStart, end: gapEnd }],
        }),
      calendarCommit: vi.fn(async () => ({
        kind: 'committed' as const,
        revision: '2' as never,
        changed: [],
      })),
    };
    const fetchPage = vi.fn(async (_input: CalendarRangeInput) => ({
      nodes: [],
      hasNextPage: false,
      endCursor: null,
      syncStatus: 'READY' as const,
      watermark: [{ linkId: 'link-1', seq: '3' }],
    }));

    await runCalendarBackfill(host, {
      signal: new AbortController().signal,
      now: () => now,
      fetchPage,
      delayMs: 0,
    });

    // Twenty-five months, each read once; only the gap month fetched.
    expect(host.calendarRange).toHaveBeenCalledTimes(25);
    expect(fetchPage).toHaveBeenCalledTimes(1);
    expect(fetchPage.mock.calls[0]?.[0]).toMatchObject({
      start: new Date(gapStart).toISOString(),
      end: new Date(gapEnd).toISOString(),
    });
    expect(host.calendarCommit).toHaveBeenCalledTimes(1);
  });

  it('retries a window whose hydration a foreground write superseded', async () => {
    const now = new Date(2026, 9, 7, 15);
    const months = calendarBackfillMonths(now);
    const host = {
      calendarRange: vi.fn(
        async (args: { startMs: number; endMs: number }) => ({
          ...covered,
          gaps: [
            { kind: 'timed' as const, start: args.startMs, end: args.endMs },
          ],
        })
      ),
      calendarCommit: vi.fn(async () => ({
        kind: 'committed' as const,
        revision: '2' as never,
        changed: [],
      })),
    };
    const page = {
      nodes: [],
      hasNextPage: false,
      endCursor: null,
      syncStatus: 'READY' as const,
      watermark: [{ linkId: 'link-1', seq: '3' }],
    };
    const fetchPage = vi
      .fn(async (_input: CalendarRangeInput) => page)
      .mockResolvedValueOnce(page)
      .mockRejectedValueOnce(
        new Error(
          'cache hydration superseded by a foreground write; refetch the page'
        )
      );

    await runCalendarBackfill(host, {
      signal: new AbortController().signal,
      now: () => now,
      fetchPage,
      delayMs: 0,
    });

    // Every month is still fetched and committed; the superseded one twice.
    expect(fetchPage).toHaveBeenCalledTimes(months.length + 1);
    expect(fetchPage.mock.calls[2]?.[0]).toMatchObject(
      fetchPage.mock.calls[1]?.[0] ?? {}
    );
    expect(host.calendarCommit).toHaveBeenCalledTimes(months.length);
  });

  it('moves on to the remaining months when a window keeps failing', async () => {
    const now = new Date(2026, 9, 7, 15);
    const months = calendarBackfillMonths(now);
    const host = {
      calendarRange: vi.fn(
        async (args: { startMs: number; endMs: number }) => ({
          ...covered,
          gaps: [
            { kind: 'timed' as const, start: args.startMs, end: args.endMs },
          ],
        })
      ),
      calendarCommit: vi.fn(async () => ({
        kind: 'committed' as const,
        revision: '2' as never,
        changed: [],
      })),
    };
    const failing = months[0]?.start;
    const fetchPage = vi.fn(async (input: CalendarRangeInput) => {
      if (input.start === failing) throw new Error('network down');
      return {
        nodes: [],
        hasNextPage: false,
        endCursor: null,
        syncStatus: 'READY' as const,
        watermark: [{ linkId: 'link-1', seq: '3' }],
      };
    });
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});

    await runCalendarBackfill(host, {
      signal: new AbortController().signal,
      now: () => now,
      fetchPage,
      delayMs: 0,
    });
    warn.mockRestore();

    expect(host.calendarCommit).toHaveBeenCalledTimes(months.length - 1);
  });

  describe('a lane that runs past local midnight', () => {
    const DAY_MS = 86_400_000;
    const planned = new Date(2026, 11, 4, 23, 40);
    const afterMidnight = new Date(2026, 11, 5, 0, 0, 21);

    // The server's rule (`OccurrenceRange::is_materialized_at`): no earlier
    // than 365 days before its own clock, by instant and by UTC date.
    const servedAt = (input: CalendarRangeInput, now: Date) => {
      const earliest = new Date(now.getTime() - 365 * DAY_MS);
      return (
        Date.parse(input.start) >= earliest.getTime() &&
        (input.startDate ?? '') >= earliest.toISOString().slice(0, 10)
      );
    };

    const lane = (advanceOnRead: number) => {
      let clock = planned;
      let reads = 0;
      const sent: { input: CalendarRangeInput; at: Date }[] = [];
      const host = {
        calendarRange: vi.fn(
          async (args: { startMs: number; endMs: number }) => {
            reads += 1;
            if (reads === advanceOnRead) clock = afterMidnight;
            return {
              ...covered,
              gaps: [
                {
                  kind: 'timed' as const,
                  start: args.startMs,
                  end: args.endMs,
                },
              ],
            };
          }
        ),
        calendarCommit: vi.fn(async () => ({
          kind: 'committed' as const,
          revision: '2' as never,
          changed: [],
        })),
      };
      const fetchPage = vi.fn(async (input: CalendarRangeInput) => {
        sent.push({ input, at: clock });
        return {
          nodes: [],
          hasNextPage: false,
          endCursor: null,
          syncStatus: 'READY' as const,
          watermark: [{ linkId: 'link-1', seq: '3' }],
        };
      });
      const run = () =>
        runCalendarBackfill(host, {
          signal: new AbortController().signal,
          now: () => clock,
          fetchPage,
          delayMs: 0,
        });
      return { host, sent, run };
    };

    it('fetches only the part of the oldest month the server still serves', async () => {
      const months = calendarBackfillMonths(planned);
      // Midnight passes while the month before the oldest is read.
      const { host, sent, run } = lane(months.length - 1);

      await run();

      expect(sent).toHaveLength(months.length);
      expect(sent.filter(({ input, at }) => !servedAt(input, at))).toEqual([]);
      expect(sent.at(-1)?.input.startDate).toBe('2025-12-06');
      expect(host.calendarCommit).toHaveBeenCalledTimes(months.length);
    });

    it('leaves a window to the next lane when midnight passes before its fetch', async () => {
      const months = calendarBackfillMonths(planned);
      // Midnight passes between reading the oldest month and fetching it.
      const { host, sent, run } = lane(months.length);

      await run();

      expect(sent).toHaveLength(months.length - 1);
      expect(sent.filter(({ input, at }) => !servedAt(input, at))).toEqual([]);
      expect(host.calendarCommit).toHaveBeenCalledTimes(months.length - 1);
    });
  });

  it('stops when aborted or when the host cannot serve ranges', async () => {
    const abort = new AbortController();
    abort.abort();
    const host = {
      calendarRange: vi.fn(),
      calendarCommit: vi.fn(),
    };
    await runCalendarBackfill(host, { signal: abort.signal, delayMs: 0 });
    expect(host.calendarRange).not.toHaveBeenCalled();

    host.calendarRange.mockResolvedValue({ kind: 'unsupported' });
    await runCalendarBackfill(host, {
      signal: new AbortController().signal,
      delayMs: 0,
    });
    expect(host.calendarRange).toHaveBeenCalledTimes(1);
  });

  it('waits one chunk delay before starting the first background month', async () => {
    vi.useFakeTimers();
    try {
      const abort = new AbortController();
      const host = {
        calendarRange: vi.fn(async () => covered),
        calendarCommit: vi.fn(),
      };
      const done = runCalendarBackfill(host, {
        signal: abort.signal,
        delayMs: 2_000,
      });

      await vi.advanceTimersByTimeAsync(1_999);
      expect(host.calendarRange).not.toHaveBeenCalled();

      await vi.advanceTimersByTimeAsync(1);
      expect(host.calendarRange).toHaveBeenCalled();
      abort.abort();
      await done;
    } finally {
      vi.useRealTimers();
    }
  });
});
