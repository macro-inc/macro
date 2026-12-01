import { afterEach, expect, it, vi } from 'vitest';
import {
  CACHE_READ_DEADLINE_MS,
  cacheReadSummary,
  createCacheReadSummary,
  recordCacheRead,
  withinReadDeadline,
} from './cache-read';

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

function setVisibility(state: DocumentVisibilityState) {
  Object.defineProperty(document, 'visibilityState', {
    configurable: true,
    get: () => state,
  });
  document.dispatchEvent(new Event('visibilitychange'));
}

it('counts every read by surface, source, reason and wait, and reports them together', () => {
  let time = 0;
  const report = vi.fn();
  const summary = createCacheReadSummary({
    now: () => time,
    report,
    whenHidden: () => {},
  });
  for (let i = 0; i < 1_000; i++)
    summary.record('soup-by-id', {
      kind: 'ready',
      source: 'cache',
      waitedMs: 40,
      elapsedMs: 40,
    });
  summary.record('soup-by-id', {
    kind: 'ready',
    source: 'direct',
    waitedMs: 1_200,
    elapsedMs: 1_200,
  });
  summary.record('soup-by-id', { kind: 'direct', event: 'cache-won' });
  summary.record('soup-list', { kind: 'skipped', reason: 'no-next-page' });
  summary.record('soup-list', {
    kind: 'ready',
    source: 'no-cache',
    waitedMs: 12_000,
    elapsedMs: 12_000,
  });
  summary.record('calendar', {
    kind: 'ready',
    source: 'direct',
    reason: 'not-ready',
    waitedMs: 1_050,
    elapsedMs: 4_200,
  });
  expect(report).not.toHaveBeenCalled();

  time = 300_000;
  summary.record('soup-by-id', { kind: 'skipped', reason: 'waiting' });
  expect(report).toHaveBeenCalledExactlyOnceWith({
    'cache_read.summary_interval_ms': 300_000,
    'cache_read.soup_by_id.ready.cache.lt_100ms': 1_000,
    'cache_read.soup_by_id.ready.direct.lt_3s': 1,
    'cache_read.soup_by_id.direct.cache_won': 1,
    'cache_read.soup_list.next_page_skipped.no_next_page': 1,
    'cache_read.soup_list.ready.no_cache.ge_10s': 1,
    'cache_read.calendar.ready.direct.not_ready.lt_3s': 1,
    'cache_read.soup_by_id.next_page_skipped.waiting': 1,
  });

  // The next summary starts from zero.
  time = 600_000;
  summary.record('soup-by-id', { kind: 'direct', event: 'started' });
  expect(report).toHaveBeenLastCalledWith({
    'cache_read.summary_interval_ms': 300_000,
    'cache_read.soup_by_id.direct.started': 1,
  });
});

it('keeps its counts when the report fails, and never fails the read', () => {
  let time = 0;
  const report = vi.fn().mockImplementationOnce(() => {
    throw new Error('offline exporter');
  });
  const summary = createCacheReadSummary({
    now: () => time,
    report,
    whenHidden: () => {},
  });
  time = 300_000;
  expect(() =>
    summary.record('soup-by-id', { kind: 'direct', event: 'failed' })
  ).not.toThrow();
  summary.record('soup-by-id', { kind: 'direct', event: 'failed' });
  expect(report).toHaveBeenCalledTimes(1);
  time = 600_000;
  summary.record('soup-by-id', { kind: 'direct', event: 'failed' });
  expect(report).toHaveBeenLastCalledWith({
    'cache_read.summary_interval_ms': 600_000,
    'cache_read.soup_by_id.direct.failed': 3,
  });
});

it('sends its counts when the page is hidden, and only when it has some', () => {
  let time = 0;
  const report = vi.fn();
  let hide: (() => void) | undefined;
  const whenHidden = vi.fn((callback: () => void) => {
    hide = callback;
  });
  const summary = createCacheReadSummary({
    now: () => time,
    report,
    whenHidden,
  });
  // Nothing subscribes until the tab reads through the cache.
  expect(whenHidden).not.toHaveBeenCalled();
  time = 2_000;
  summary.record('soup-by-id', { kind: 'direct', event: 'started' });
  summary.record('soup-by-id', { kind: 'direct', event: 'cache-won' });
  expect(whenHidden).toHaveBeenCalledOnce();

  time = 10_000;
  hide?.();
  expect(report).toHaveBeenCalledExactlyOnceWith({
    'cache_read.summary_interval_ms': 10_000,
    'cache_read.soup_by_id.direct.started': 1,
    'cache_read.soup_by_id.direct.cache_won': 1,
  });
  hide?.();
  expect(report).toHaveBeenCalledOnce();

  // The interval starts again from the hidden summary.
  time = 20_000;
  summary.record('soup-by-id', { kind: 'direct', event: 'failed' });
  time = 300_000;
  summary.record('soup-by-id', { kind: 'direct', event: 'failed' });
  expect(report).toHaveBeenCalledOnce();
  time = 310_000;
  summary.record('soup-by-id', { kind: 'direct', event: 'failed' });
  expect(report).toHaveBeenLastCalledWith({
    'cache_read.summary_interval_ms': 300_000,
    'cache_read.soup_by_id.direct.failed': 3,
  });
  expect(whenHidden).toHaveBeenCalledOnce();
});

it('puts a ready read on its span, and a direct read outcome as an event', () => {
  const recorded = vi.spyOn(cacheReadSummary, 'record');
  const span = { setAttr: vi.fn(), event: vi.fn() };

  recordCacheRead(span, 'calendar', {
    kind: 'ready',
    source: 'cache-error',
    reason: 'fetch-error',
    waitedMs: 12.6,
    elapsedMs: 40.2,
  });
  recordCacheRead(span, 'calendar', { kind: 'direct', event: 'cache-won' });

  expect(span.setAttr.mock.calls).toEqual([
    ['cache_read.surface', 'calendar'],
    ['cache_read.source', 'cache-error'],
    ['cache_read.waited_ms', 13],
    ['cache_read.elapsed_ms', 40],
    ['cache_read.reason', 'fetch-error'],
  ]);
  expect(span.event).toHaveBeenCalledExactlyOnceWith(
    'cache_read.direct.cache-won',
    { 'cache_read.surface': 'calendar' }
  );
  expect(recorded).toHaveBeenCalledTimes(2);
});

it('gives a read the deadline in visible time only', async () => {
  vi.useFakeTimers();
  const late = withinReadDeadline(new Promise<string>(() => {}));
  const settled = () => Promise.race([late, Promise.resolve('pending')]);

  await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS / 2);
  setVisibility('hidden');
  await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS * 5);
  await expect(settled()).resolves.toBe('pending');
  setVisibility('visible');
  await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS / 2);
  await expect(settled()).resolves.toBe('deadline');

  await expect(withinReadDeadline(Promise.resolve('cached'))).resolves.toBe(
    'cached'
  );
});
