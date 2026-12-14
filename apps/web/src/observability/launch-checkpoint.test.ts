import { Telemetry } from '@macro-inc/observability';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { frontendInstanceId } from './frontend-instance';
import {
  type LaunchCheckpoint,
  type LaunchRecord,
  recordLaunchRoute,
  startLaunchCheckpoint,
} from './launch-checkpoint';
import { perfMark } from './perf-marks';

const key = 'macro-launch-checkpoint';
const frozenId = '11111111-1111-4111-8111-111111111111';
const nativeId = '33333333-3333-4333-8333-333333333333';
const otherNativeId = '44444444-4444-4444-8444-444444444444';
const reloadId = '55555555-5555-4555-8555-555555555555';
const olderIds = [
  '66666666-6666-4666-8666-666666666661',
  '66666666-6666-4666-8666-666666666662',
  '66666666-6666-4666-8666-666666666663',
];

let started: LaunchCheckpoint | undefined;
let pageVisible = true;
let pageFocused = true;
let monotonicMs = 0;

function start() {
  started?.dispose();
  started = startLaunchCheckpoint({
    elapsed: () => monotonicMs,
    visible: () => pageVisible,
    focused: () => pageFocused,
    webVersion: '2.5.0+new',
  });
  return started;
}

function launch(overrides: Partial<LaunchRecord> = {}): LaunchRecord {
  return {
    id: frozenId,
    nativeInstanceId: nativeId,
    webVersion: '2.5.0+old',
    startedAtMs: 80_000,
    seenAtMs: 90_000,
    visible: true,
    exited: false,
    route: 'view-calendar',
    phase: 'route.mounted',
    phaseAtMs: 89_000,
    ...overrides,
  };
}

function save(current: LaunchRecord, unreported: LaunchRecord[] = []) {
  localStorage.setItem(key, JSON.stringify({ current, unreported }));
}

function saved() {
  return JSON.parse(localStorage.getItem(key) ?? 'null');
}

function unreportedIds() {
  return start()
    .unreported()
    .map((entry) => entry.id);
}

function advance(ms: number, stallMs = 0) {
  monotonicMs += ms + stallMs;
  vi.setSystemTime(Date.now() + ms + stallMs);
  vi.advanceTimersByTime(ms);
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(100_000);
  localStorage.clear();
  pageVisible = true;
  pageFocused = true;
  monotonicMs = 0;
});

afterEach(() => {
  started?.dispose();
  started = undefined;
  vi.restoreAllMocks();
  vi.useRealTimers();
});

it('lists the previous launch only when it ended on screen', () => {
  save(launch());
  expect(unreportedIds()).toEqual([frozenId]);
  expect(saved().current).toMatchObject({
    id: frontendInstanceId,
    phase: 'launch.started',
  });

  // The OS killing a backgrounded app is a clean end.
  save(launch({ visible: false }));
  expect(unreportedIds()).toEqual([]);

  save(launch({ exited: true }));
  expect(unreportedIds()).toEqual([]);
});

it('keeps the three latest unreported launches, each once', () => {
  save(
    launch(),
    olderIds.map((id) => launch({ id }))
  );
  expect(unreportedIds()).toEqual([olderIds[1], olderIds[2], frozenId]);

  save(launch(), [launch({ id: olderIds[0] }), launch()]);
  expect(unreportedIds()).toEqual([olderIds[0], frozenId]);
});

it('keeps a launch seen after the clock was set back, and drops one a week old', () => {
  save(launch({ seenAtMs: 160_000 }));
  expect(unreportedIds()).toEqual([frozenId]);

  vi.setSystemTime(8 * 24 * 60 * 60_000);
  save(launch());
  expect(unreportedIds()).toEqual([]);
});

it('keeps the last route, the last phase and how far the cache open got', () => {
  start();
  vi.setSystemTime(101_000);
  perfMark('cache.native-open-start');
  vi.setSystemTime(101_005);
  perfMark('boot.render-start');
  recordLaunchRoute('view-calendar');
  expect(saved().current).toMatchObject({
    phase: 'boot.render-start',
    phaseAtMs: 101_005,
    cacheOpen: 'cache.native-open-start',
    cacheOpenAtMs: 101_000,
    route: 'view-calendar',
  });

  recordLaunchRoute('https://example.com/not-a-route');
  perfMark('not a code name');
  expect(saved().current).toMatchObject({
    phase: 'boot.render-start',
    route: 'view-calendar',
  });
});

it('writes a stall before the slow heartbeat and keeps its phase across navigation', () => {
  const samples = vi.spyOn(Telemetry, 'recordSample');
  start();
  recordLaunchRoute('view-calendar');
  perfMark('calendar.pages-staged');
  const before = saved().current.seenAtMs;
  advance(1000);
  expect(saved().current.seenAtMs).toBe(before);

  advance(1000, 4_000);
  expect(saved().current).toMatchObject({
    longestStallMs: 4_000,
    longestStallRoute: 'view-calendar',
    longestStallPhase: 'calendar.pages-staged',
  });
  perfMark('calendar.mounted');
  recordLaunchRoute('view-home');
  perfMark('route.matched');
  advance(1000, 2_000);
  advance(1000, 2_001);
  expect(samples.mock.calls.map(([name, fields]) => [name, fields])).toEqual([
    [
      'native.webview.stall',
      {
        'route.id': 'view-calendar',
        'launch.phase': 'calendar.pages-staged',
        'stall.duration_ms': 4_000,
      },
    ],
    [
      'native.webview.stall',
      {
        'route.id': 'view-home',
        'launch.phase': 'route.matched',
        'stall.duration_ms': 2_001,
      },
    ],
  ]);
  expect(saved().current.longestStallPhase).toBe('calendar.pages-staged');
  expect(saved().current.longestStallRoute).toBe('view-calendar');
});

it('attributes a stall ending before the timer fires to the previous phase exactly once', () => {
  const samples = vi.spyOn(Telemetry, 'recordSample');
  start();
  perfMark('calendar.view-loaded');
  monotonicMs += 6_000;
  perfMark('calendar.mounted');
  vi.advanceTimersByTime(1_000);
  expect(saved().current).toMatchObject({
    longestStallMs: 5_000,
    longestStallPhase: 'calendar.view-loaded',
    phase: 'calendar.mounted',
  });
  expect(samples).toHaveBeenCalledTimes(1);
});

it('keeps the slow heartbeat and ignores hidden gaps and wall clock jumps', () => {
  start();
  for (let tick = 0; tick < 15; tick++) advance(1_000);
  expect(saved().current.seenAtMs).toBeGreaterThan(100_000);
  vi.setSystemTime(Date.now() + 60 * 60_000);
  advance(1_000);

  pageVisible = false;
  document.dispatchEvent(new Event('visibilitychange'));
  expect(saved().current.visible).toBe(false);
  advance(1_000, 60_000);
  pageVisible = true;
  document.dispatchEvent(new Event('visibilitychange'));
  advance(1_000);
  expect(saved().current.longestStallMs).toBeUndefined();
});

it('records losing focus, a clean exit, and a return from the back-forward cache', () => {
  start();
  pageFocused = false;
  window.dispatchEvent(new Event('blur'));
  expect(saved().current.focused).toBe(false);

  window.dispatchEvent(
    new PageTransitionEvent('pagehide', { persisted: true })
  );
  expect(saved().current.exited).toBe(true);

  window.dispatchEvent(
    new PageTransitionEvent('pageshow', { persisted: true })
  );
  expect(saved().current.exited).toBe(false);
});

it('drops reported launches only after this launch outlives its flush', () => {
  save(launch());
  start().markReported([frozenId]);
  expect(saved().unreported).toHaveLength(1);
  vi.advanceTimersByTime(20_000);
  expect(saved().unreported).toEqual([]);
});

it('names the bundle switch by a reload id this process had not served yet', () => {
  save(launch({ exited: true }));
  expect(
    start().noteNativeStart({
      nativeInstanceId: nativeId,
      bundleReloadId: reloadId,
      bundleReloadSource: 'command',
      reloaded: true,
    })
  ).toMatchObject({
    nativeReloadId: reloadId,
    bundleReloadSource: 'command',
    bundleReloadFromVersion: '2.5.0+old',
  });

  // A WebContent recovery reloads without a new id.
  save(launch({ exited: true, nativeReloadId: reloadId }));
  expect(
    start().noteNativeStart({
      nativeInstanceId: nativeId,
      bundleReloadId: reloadId,
      bundleReloadSource: 'command',
      reloaded: true,
    })
  ).not.toHaveProperty('bundleReloadSource');

  save(launch({ exited: true, nativeReloadId: reloadId }));
  expect(
    start().noteNativeStart({
      nativeInstanceId: otherNativeId,
      bundleReloadId: undefined,
      bundleReloadSource: undefined,
      reloaded: false,
    })
  ).not.toHaveProperty('bundleReloadSource');
});
