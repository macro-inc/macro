import {
  clipCalendarDisplayRange,
  getCalendarSupportedRange,
  isCalendarRangeSupported,
} from '@app/features/calendar/utils/calendar-supported-range';
import type { CacheHost } from '@graphql-cache/index';
import { Telemetry } from '@macro-inc/observability';
import type { CalendarOccurrenceQueryRange } from '../keys';
import { createCalendarOccurrenceQueryRange } from '../occurrences';
import {
  type CalendarFetchWindow,
  calendarGapWindows,
  type FetchCalendarOccurrencePage,
  fetchCalendarWindow,
  hydrateCalendarOccurrencePage,
  toCalendarRangeArgs,
} from './range';

const BACKFILL_MONTHS = 12;
const CHUNK_DELAY_MS = 2_000;
const WINDOW_ATTEMPTS = 3;

/**
 * Months to cover, nearest first: this month, then alternating forward and
 * back to twelve months each way, clamped to the range the server serves.
 */
export function calendarBackfillMonths(
  now = new Date(),
  months = BACKFILL_MONTHS
): CalendarOccurrenceQueryRange[] {
  const supported = getCalendarSupportedRange(now);
  const offsets = [0];
  for (let offset = 1; offset <= months; offset += 1) {
    offsets.push(offset, -offset);
  }
  return offsets.flatMap((offset) => {
    const start = new Date(now.getFullYear(), now.getMonth() + offset, 1);
    const end = new Date(now.getFullYear(), now.getMonth() + offset + 1, 1);
    const clampedStart = start < supported.start ? supported.start : start;
    const clampedEnd = end > supported.end ? supported.end : end;
    return clampedStart < clampedEnd
      ? [createCalendarOccurrenceQueryRange(clampedStart, clampedEnd)]
      : [];
  });
}

const sleep = (ms: number, signal: AbortSignal) =>
  new Promise<void>((resolve) => {
    const timer = setTimeout(resolve, ms);
    signal.addEventListener(
      'abort',
      () => {
        clearTimeout(timer);
        resolve();
      },
      { once: true }
    );
  });

/**
 * The part of a planned month the server still serves. A lane can outlive
 * the day it planned on (a long run, a sleeping laptop), and the served
 * history moves forward at every local midnight.
 */
function servedPart(
  month: CalendarOccurrenceQueryRange,
  now: Date
): CalendarOccurrenceQueryRange | undefined {
  const served = clipCalendarDisplayRange(
    new Date(month.start),
    new Date(month.end),
    now
  );
  return served && createCalendarOccurrenceQueryRange(served.start, served.end);
}

/**
 * Fetches one gap window, retrying with backoff. A hydration can fail for
 * transient reasons, such as a foreground write superseding it, so one failed
 * window must not end the lane; a window that keeps failing, or that the
 * served range has moved past, is left as a gap for the next lane.
 */
async function backfillWindow(
  host: Pick<CacheHost, 'calendarCommit'>,
  window: CalendarFetchWindow,
  options: {
    signal: AbortSignal;
    fetchPage: FetchCalendarOccurrencePage;
    delayMs: number;
    now: () => Date;
  }
): Promise<void> {
  const { signal } = options;
  await Telemetry.span('calendar.backfill_window', async (span) => {
    span.setAttr('calendar.backfill.start_date', window.input.startDate ?? '');
    span.setAttr('calendar.backfill.end_date', window.input.endDate ?? '');
    for (let attempt = 1; ; attempt += 1) {
      span.setAttr('calendar.backfill.attempts', attempt);
      if (!isCalendarRangeSupported(window.input, options.now())) {
        span.setAttr('calendar.backfill.outcome', 'out_of_range');
        return;
      }
      try {
        await fetchCalendarWindow(
          host,
          window,
          options.fetchPage,
          signal,
          span
        );
        span.setAttr('calendar.backfill.outcome', 'fetched');
        return;
      } catch (error) {
        if (signal.aborted) {
          span.setAttr('calendar.backfill.outcome', 'aborted');
          return;
        }
        if (attempt >= WINDOW_ATTEMPTS) {
          console.warn('Calendar backfill skipped a window', error);
          span.setAttr('calendar.backfill.outcome', 'failed');
          span.error(error);
          return;
        }
        await sleep(options.delayMs * attempt, signal);
      }
    }
  });
}

/**
 * Widens calendar coverage month by month in the background. Coverage is the
 * checkpoint: a month with no gaps costs one local read, so a restarted lane
 * resumes where the last one stopped.
 */
export async function runCalendarBackfill(
  host: Pick<CacheHost, 'calendarRange' | 'calendarCommit'>,
  options: {
    signal: AbortSignal;
    now?: () => Date;
    fetchPage?: FetchCalendarOccurrencePage;
    delayMs?: number;
  }
): Promise<void> {
  const { signal } = options;
  const delayMs = options.delayMs ?? CHUNK_DELAY_MS;
  const now = options.now ?? (() => new Date());
  if (delayMs > 0) await sleep(delayMs, signal);
  for (const month of calendarBackfillMonths(now())) {
    if (signal.aborted) return;
    const range = servedPart(month, now());
    if (!range) continue;
    const result = await host.calendarRange(toCalendarRangeArgs(range));
    if (result.kind === 'unsupported') return;
    if (result.gaps.length === 0) continue;
    for (const window of calendarGapWindows(result.gaps)) {
      if (signal.aborted) return;
      await backfillWindow(host, window, {
        signal,
        fetchPage: options.fetchPage ?? hydrateCalendarOccurrencePage,
        delayMs,
        now,
      });
    }
    await sleep(delayMs, signal);
  }
}
