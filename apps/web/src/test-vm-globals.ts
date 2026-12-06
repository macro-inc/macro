/**
 * Vitest's `vmForks` pool runs each test file in a fresh jsdom window that,
 * unlike the default pool, does not fall back to Node's globals. Give it the
 * web APIs Node has and jsdom lacks, so code behaves as under the default pool.
 * The worker's `process` outlives the file, so each file starts from the
 * environment the worker's first file had.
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

// The worker's `process` outlives each file, and files set `TZ` and other
// variables without restoring them; under the default pool their process
// ended with them. Put back the environment the worker's first file started
// with before each later file runs, which no skipped file or failing hook can
// bypass. Vitest's own variables, such as the worker id, change per file.
const firstEnvironment = Symbol.for('macro.test-vm-globals.environment');
const worker = process as NodeJS.Process & {
  [firstEnvironment]?: NodeJS.ProcessEnv;
};
worker[firstEnvironment] ??= { ...process.env };
const environment = worker[firstEnvironment];
for (const name of Object.keys(process.env))
  if (!name.startsWith('VITEST') && !Object.hasOwn(environment, name))
    delete process.env[name];
for (const [name, value] of Object.entries(environment))
  if (!name.startsWith('VITEST')) process.env[name] = value;
