import { createEffect, createRoot } from 'solid-js';
import { createStore } from 'solid-js/store';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { DevtoolsEvent, Json } from './types';

const METHODS = ['debug', 'log', 'info', 'warn', 'error'] as const;

// The tap and the registry are module state. Each test loads fresh copies,
// which is also what a new visit to the app gets.
let installConsoleTap: () => () => void;
let logged: () => Promise<DevtoolsEvent[]>;
let removeTap: (() => void) | undefined;
/** Stands in for the browser's console, so the test output stays clean. */
let realConsole: Record<(typeof METHODS)[number], ReturnType<typeof vi.fn>>;

beforeEach(async () => {
  realConsole = {
    debug: vi.spyOn(console, 'debug').mockImplementation(() => {}),
    log: vi.spyOn(console, 'log').mockImplementation(() => {}),
    info: vi.spyOn(console, 'info').mockImplementation(() => {}),
    warn: vi.spyOn(console, 'warn').mockImplementation(() => {}),
    error: vi.spyOn(console, 'error').mockImplementation(() => {}),
  };
  vi.resetModules();
  const registry = await import('./registry');
  ({ installConsoleTap } = await import('./console-tap'));
  registry.setDevtoolsActive(true);
  logged = () => registry.createLocalClient().events('logs');
});

afterEach(() => {
  removeTap?.();
  removeTap = undefined;
  vi.restoreAllMocks();
});

function install() {
  removeTap = installConsoleTap();
}

/** The `data` of the only event reported, as the object it must be. */
async function onlyData(): Promise<{ [key: string]: Json }> {
  const events = await logged();
  expect(events).toHaveLength(1);
  return events[0].data as { [key: string]: Json };
}

it('passes each console call to the real console and reports it', async () => {
  install();

  for (const method of METHODS) console[method]('saved', { id: 7 });

  for (const method of METHODS)
    expect(realConsole[method]).toHaveBeenCalledExactlyOnceWith('saved', {
      id: 7,
    });
  const events = await logged();
  expect(events.map((event) => event.level)).toEqual([
    'debug',
    'info',
    'info',
    'warn',
    'error',
  ]);
  expect(events[0]).toMatchObject({
    name: 'console',
    data: { args: ['saved', { id: 7 }] },
  });
});

it('stores a circular object and a 1 MB string bounded', async () => {
  install();
  const circular: Record<string, unknown> = { name: 'root' };
  circular.self = circular;

  console.log(circular, 'x'.repeat(1_000_000));

  const { args } = await onlyData();
  expect(args).toEqual([
    {
      name: 'root',
      self: { name: 'root', self: { name: 'root', self: '[Object]' } },
    },
    `${'x'.repeat(2000)}…`,
  ]);
});

it('keeps the first 50 items of a long array', async () => {
  install();

  console.log(Array.from({ length: 80 }, (_, index) => index));

  const { args } = await onlyData();
  expect(args).toEqual([
    [...Array.from({ length: 50 }, (_, index) => index), '… 30 more'],
  ]);
});

it('stores an Error as its name, message and stack', async () => {
  install();
  const error = new TypeError('no such field');

  console.error('save failed', error);

  const { args } = await onlyData();
  expect(args).toEqual([
    'save failed',
    { name: 'TypeError', message: 'no such field', stack: error.stack },
  ]);
});

it('reports a value it cannot read without throwing into the caller', async () => {
  install();
  const hostile = {
    get id(): number {
      throw new Error('the getter failed');
    },
  };

  expect(() => console.log('before', hostile)).not.toThrow();

  const { args } = await onlyData();
  expect(args).toEqual(['before', '[unreadable]']);
});

it('reports a Telemetry log as a telemetry event with its attributes', async () => {
  install();
  const { Telemetry } = await import('@macro-inc/observability');

  Telemetry.warn('the sync is slow', { ms: 5200, account: 'a1' });

  const events = await logged();
  expect(events).toMatchObject([
    {
      name: 'telemetry',
      level: 'warn',
      data: {
        message: 'the sync is slow',
        attributes: { ms: 5200, account: 'a1' },
      },
    },
  ]);
});

it('reports an unhandled rejection and an uncaught error', async () => {
  install();
  const reason = new Error('the request failed');

  // jsdom has no PromiseRejectionEvent.
  window.dispatchEvent(
    Object.assign(new Event('unhandledrejection'), { reason })
  );
  window.dispatchEvent(
    new ErrorEvent('error', {
      message: 'Uncaught ReferenceError: x is not defined',
      filename: 'app.js',
      lineno: 4,
      colno: 2,
    })
  );

  const events = await logged();
  expect(events).toMatchObject([
    {
      name: 'uncaught',
      level: 'error',
      data: {
        message: 'Unhandled rejection: Error: the request failed',
        error: { name: 'Error', message: 'the request failed' },
      },
    },
    {
      name: 'uncaught',
      level: 'error',
      data: {
        message: 'Uncaught ReferenceError: x is not defined',
        at: 'app.js:4:2',
      },
    },
  ]);
});

it('restores the console and stops reporting on cleanup', async () => {
  const before = { ...console };
  install();
  expect(console.log).not.toBe(before.log);

  removeTap?.();

  for (const method of METHODS) expect(console[method]).toBe(before[method]);
  console.log('after cleanup');
  window.dispatchEvent(new ErrorEvent('error', { message: 'after cleanup' }));
  expect(await logged()).toEqual([]);
});

it('stops reporting on cleanup when other code wrapped the console after it', async () => {
  install();
  const tapped = console.log;
  console.log = (...args: unknown[]) => tapped(...args);

  removeTap?.();
  console.log('after cleanup');

  expect(realConsole.log).toHaveBeenCalledExactlyOnceWith('after cleanup');
  expect(await logged()).toEqual([]);
});

it('wraps the console once when installed twice', async () => {
  install();
  const second = installConsoleTap();

  console.log('once');

  expect(second).toBe(removeTap);
  expect(await logged()).toHaveLength(1);
});

it('does not make an effect depend on the store it logs', () => {
  install();
  const [store, setStore] = createStore({ draft: { title: 'a' } });
  let runs = 0;

  const dispose = createRoot((disposeRoot) => {
    createEffect(() => {
      runs += 1;
      console.log(store);
    });
    return disposeRoot;
  });
  setStore('draft', 'title', 'b');

  expect(runs).toBe(1);
  dispose();
});
