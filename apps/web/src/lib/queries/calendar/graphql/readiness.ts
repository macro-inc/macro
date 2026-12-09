import type { CacheHost } from '@graphql-cache/index';
import { createSignal } from 'solid-js';

// Whether a host has answered a calendar read yet. Until it has, concurrent
// viewports share its first read (`askCalendarRange`), and once the read
// deadline passes they read the server until that read answers.
const answeredHosts = new WeakSet<object>();
// Hosts that have answered a whole viewport from their own records.
const servedHosts = new WeakSet<object>();
// Bumped when a host first answers or serves, so views can wait for it.
const [revision, setRevision] = createSignal(0);

export function markCalendarCacheAnswered(host: object): void {
  if (answeredHosts.has(host)) return;
  answeredHosts.add(host);
  setRevision((current) => current + 1);
}

export function calendarCacheAnswered(host: object): boolean {
  revision();
  return answeredHosts.has(host);
}

/**
 * Records that `host` answered a viewport itself. A host that answers ranges
 * but whose fills are slow (writes queued behind a backfill) has answered,
 * yet every week it is asked for still reads the server too.
 */
export function markCalendarCacheServed(host: object): void {
  if (servedHosts.has(host)) return;
  servedHosts.add(host);
  setRevision((current) => current + 1);
}

export function calendarCacheServed(host: object): boolean {
  revision();
  return servedHosts.has(host);
}

/** Whether a host's engine has opened and is not paused. */
export function cacheHostOpen(
  host: Pick<CacheHost, 'disabled' | 'isReady'>
): boolean {
  return !host.disabled && host.isReady?.() !== false;
}

/**
 * Whether a host's engine has not opened and is not paused: still starting,
 * or (in the native apps, which do not say) failed to open.
 */
export function cacheHostStarting(
  host: Pick<CacheHost, 'disabled' | 'isReady'>
): boolean {
  return !host.disabled && host.isReady?.() === false;
}

// Viewports the server has answered without the cache on this page. Each one
// shows the server's state at that moment, which a week the cache covered
// earlier can predate.
let directAnswers = 0;

/** Records a viewport the server answered rather than the cache. */
export function recordCalendarDirectAnswer(): void {
  directAnswers += 1;
}

/** How many viewports the server has answered without the cache so far. */
export function calendarDirectAnswers(): number {
  return directAnswers;
}
