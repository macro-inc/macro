import { expect, it, vi } from 'vitest';
import { createCacheReadSummary } from './cache-read';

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
