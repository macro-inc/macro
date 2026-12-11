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

it('counts a late heartbeat on screen as a stall, but not a hidden gap or a clock jump', () => {
  start();
  advance(15_000);
  expect(saved().current.longestStallMs).toBeUndefined();

  advance(15_000, 5_000);
  expect(saved().current.longestStallMs).toBe(5_000);

  vi.setSystemTime(Date.now() + 60 * 60_000);
  advance(15_000);
  expect(saved().current.longestStallMs).toBe(5_000);

  pageVisible = false;
  document.dispatchEvent(new Event('visibilitychange'));
  expect(saved().current.visible).toBe(false);
  advance(15_000, 60_000);
  pageVisible = true;
  document.dispatchEvent(new Event('visibilitychange'));
  advance(15_000);
  expect(saved().current.longestStallMs).toBe(5_000);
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
