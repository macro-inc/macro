/**
 * Vitest's `vmForks` pool runs each test file in a fresh jsdom window that,
 * unlike the default pool, does not fall back to Node's globals. Give it the
 * web APIs Node has and jsdom lacks, so code behaves as under the default pool.
 * The worker's `process` outlives the file, so its environment is restored
 * after each file.
 */
import { webcrypto } from 'node:crypto';
import {
  performance as nodePerformance,
  PerformanceEntry,
  PerformanceMark,
  PerformanceMeasure,
  PerformanceObserver,
  PerformanceObserverEntryList,
  PerformanceResourceTiming,
} from 'node:perf_hooks';
import * as streams from 'node:stream/web';
import { clearImmediate, setImmediate } from 'node:timers';
import { URLPattern } from 'node:url';
import { afterAll } from 'vitest';

const fallbacks: Record<string, unknown> = {
  ...streams,
  PerformanceEntry,
  PerformanceMark,
  PerformanceMeasure,
  PerformanceObserver,
  PerformanceObserverEntryList,
  PerformanceResourceTiming,
  URLPattern,
  setImmediate,
  clearImmediate,
};
for (const [name, value] of Object.entries(fallbacks)) {
  if (value !== undefined && !(name in globalThis)) {
    Object.defineProperty(globalThis, name, {
      value,
      writable: true,
      configurable: true,
    });
  }
}

// jsdom's `performance` has only `now`, `timeOrigin` and `toJSON`; lend it
// Node's user timing, keeping its own clock so tests can still spy on `now`.
for (const name of [
  'mark',
  'measure',
  'clearMarks',
  'clearMeasures',
  'getEntries',
  'getEntriesByName',
  'getEntriesByType',
] as const) {
  if (typeof globalThis.performance[name] !== 'function') {
    Object.defineProperty(globalThis.performance, name, {
      value: nodePerformance[name].bind(nodePerformance),
      writable: true,
      configurable: true,
    });
  }
}

// jsdom's `crypto` has `getRandomValues` and `randomUUID` but no `subtle`.
if (!globalThis.crypto?.subtle) {
  Object.defineProperty(globalThis, 'crypto', {
    value: webcrypto,
    writable: true,
    configurable: true,
  });
}

// Files set `TZ` and other variables without restoring them; under the
// default pool their process ended with them.
const environment = { ...process.env };
afterAll(() => {
  for (const name of Object.keys(process.env))
    if (!(name in environment)) delete process.env[name];
  Object.assign(process.env, environment);
});
