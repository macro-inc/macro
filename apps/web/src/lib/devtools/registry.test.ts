import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type * as Devtools from './registry';
import type { DevtoolsEvent } from './types';

// The registry is module state. Each test loads a fresh copy, which is also
// what a new visit to the app gets.
let devtools: typeof Devtools;

async function loadDevtools() {
  vi.resetModules();
  devtools = await import('./registry');
}

beforeEach(async () => {
  localStorage.clear();
  await loadDevtools();
});

afterEach(() => {
  vi.restoreAllMocks();
});

describe('devtoolsEvent', () => {
  it('drops events while devtools is off', async () => {
    const client = devtools.createLocalClient();
    const heard: DevtoolsEvent[] = [];
    client.subscribe('cache', (event) => heard.push(event));

    devtools.devtoolsEvent('cache', 'read');
    devtools.setDevtoolsActive(true);
    devtools.devtoolsEvent('cache', 'write');
    devtools.setDevtoolsActive(false);
    devtools.devtoolsEvent('cache', 'evict');

    const events = await client.events('cache');
    expect(events.map((event) => event.name)).toEqual(['write']);
    expect(heard.map((event) => event.name)).toEqual(['write']);
  });

  it('records the source, level, data and a rising seq', async () => {
    devtools.setDevtoolsActive(true);

    devtools.devtoolsEvent('cache', 'read', { key: 'doc:1' });
    devtools.devtoolsEvent('native', 'ipc failed', null, 'error');

    const client = devtools.createLocalClient();
    const [read] = await client.events('cache');
    const [failed] = await client.events('native');
    expect(read).toMatchObject({
      source: 'cache',
      level: 'info',
      name: 'read',
      data: { key: 'doc:1' },
    });
    expect(failed).toMatchObject({ source: 'native', level: 'error' });
    expect(failed.seq).toBe(read.seq + 1);
  });

  it('keeps 500 events when the source sets no bufferSize', async () => {
    devtools.setDevtoolsActive(true);

    for (let index = 0; index < 501; index += 1) {
      devtools.devtoolsEvent('cache', `event ${index}`);
    }

    const events = await devtools.createLocalClient().events('cache');
    expect(events).toHaveLength(500);
    expect(events[0].name).toBe('event 1');
    expect(events[499].name).toBe('event 500');
  });

  it('buffers an event for a source that registers later', async () => {
    devtools.setDevtoolsActive(true);
    devtools.devtoolsEvent('cache', 'a');
    devtools.devtoolsEvent('cache', 'b');
    devtools.devtoolsEvent('cache', 'c');

    devtools.registerDevtoolsSource({
      id: 'cache',
      title: 'Cache',
      bufferSize: 2,
    });
    devtools.devtoolsEvent('cache', 'd');

    const events = await devtools.createLocalClient().events('cache');
    expect(events.map((event) => event.name)).toEqual(['c', 'd']);
  });

  it('keeps the newest bufferSize events, in order, through a resize', async () => {
    devtools.registerDevtoolsSource({
      id: 'cache',
      title: 'Cache',
      bufferSize: 3,
    });
    devtools.setDevtoolsActive(true);
    for (const name of ['a', 'b', 'c', 'd', 'e']) {
      devtools.devtoolsEvent('cache', name);
    }
    const client = devtools.createLocalClient();
    const full = await client.events('cache');
    expect(full.map((event) => event.name)).toEqual(['c', 'd', 'e']);

    devtools.registerDevtoolsSource({
      id: 'cache',
      title: 'Cache',
      bufferSize: 4,
    });
    devtools.devtoolsEvent('cache', 'f');
    devtools.devtoolsEvent('cache', 'g');
    const grown = await client.events('cache');
    expect(grown.map((event) => event.name)).toEqual(['d', 'e', 'f', 'g']);

    devtools.registerDevtoolsSource({
      id: 'cache',
      title: 'Cache',
      bufferSize: 2,
    });
    devtools.devtoolsEvent('cache', 'h');
    const shrunk = await client.events('cache');
    expect(shrunk.map((event) => event.name)).toEqual(['g', 'h']);
  });

  it('empties one source’s buffer and goes on buffering', async () => {
    devtools.registerDevtoolsSource({
      id: 'logs',
      title: 'Logs',
      bufferSize: 2,
    });
    devtools.setDevtoolsActive(true);
    // Three events in a buffer of two: the buffer has wrapped.
    for (const name of ['a', 'b', 'c']) devtools.devtoolsEvent('logs', name);
    devtools.devtoolsEvent('cache', 'read');
    const client = devtools.createLocalClient();

    devtools.clearDevtoolsEvents('logs');
    expect(await client.events('logs')).toEqual([]);
    expect(await client.events('cache')).toHaveLength(1);

    for (const name of ['d', 'e', 'f']) devtools.devtoolsEvent('logs', name);
    const events = await client.events('logs');
    expect(events.map((event) => event.name)).toEqual(['e', 'f']);
  });

  it('buffers but does not announce an event a listener causes for its own source', async () => {
    const client = devtools.createLocalClient();
    const heard: string[] = [];
    client.subscribe('logs', (event) => {
      heard.push(event.name);
      devtools.devtoolsEvent('logs', `echo of ${event.name}`);
    });
    devtools.setDevtoolsActive(true);

    devtools.devtoolsEvent('logs', 'first');
    devtools.devtoolsEvent('logs', 'second');

    const events = await client.events('logs');
    expect(heard).toEqual(['first', 'second']);
    expect(events.map((event) => event.name)).toEqual([
      'first',
      'echo of first',
      'second',
      'echo of second',
    ]);
  });

  it('does not throw when a listener throws, and still tells the others', () => {
    const client = devtools.createLocalClient();
    const heard: string[] = [];
    client.subscribe('cache', () => {
      throw new Error('broken listener');
    });
    client.subscribe('cache', (event) => heard.push(event.name));
    devtools.setDevtoolsActive(true);

    expect(() => devtools.devtoolsEvent('cache', 'read')).not.toThrow();
    expect(heard).toEqual(['read']);
  });
});

describe('the latch', () => {
  it('tells the next visit whether devtools was left on', async () => {
    expect(devtools.devtoolsLatched()).toBe(false);
    devtools.setDevtoolsActive(true);

    await loadDevtools();
    expect(devtools.devtoolsLatched()).toBe(true);
    expect(devtools.devtoolsActive()).toBe(false);

    devtools.setDevtoolsActive(false);
    await loadDevtools();
    expect(devtools.devtoolsLatched()).toBe(false);
  });

  it('still records when the browser refuses storage', async () => {
    vi.spyOn(globalThis, 'localStorage', 'get').mockImplementation(() => {
      throw new DOMException('refused', 'SecurityError');
    });

    devtools.setDevtoolsActive(true);
    devtools.devtoolsEvent('cache', 'read');

    const events = await devtools.createLocalClient().events('cache');
    expect(events.map((event) => event.name)).toEqual(['read']);
    expect(devtools.devtoolsLatched()).toBe(false);
  });
});

describe('createLocalClient', () => {
  it('lists the registered sources and their action names', async () => {
    devtools.setDevtoolsActive(true);
    devtools.devtoolsEvent('unregistered', 'a');
    devtools.registerDevtoolsSource({
      id: 'cache',
      title: 'Cache',
      actions: { clear: () => null, warm: () => null },
    });
    const removeFlags = devtools.registerDevtoolsSource({
      id: 'flags',
      title: 'Flags',
    });
    removeFlags();

    const sources = await devtools.createLocalClient().sources();
    expect(sources).toEqual([
      { id: 'cache', title: 'Cache', actions: ['clear', 'warm'] },
    ]);
  });

  it('keeps a newer registration when an older one is removed', async () => {
    const removeOld = devtools.registerDevtoolsSource({
      id: 'cache',
      title: 'Old cache',
    });
    devtools.registerDevtoolsSource({ id: 'cache', title: 'New cache' });
    removeOld();

    const sources = await devtools.createLocalClient().sources();
    expect(sources).toEqual([{ id: 'cache', title: 'New cache', actions: [] }]);
  });

  it('reads a snapshot, sync or async, and null when there is none', async () => {
    devtools.registerDevtoolsSource({
      id: 'cache',
      title: 'Cache',
      snapshot: () => ({ entries: 2 }),
    });
    devtools.registerDevtoolsSource({
      id: 'engines',
      title: 'Engines',
      snapshot: async () => ['pdf'],
    });
    devtools.registerDevtoolsSource({ id: 'flags', title: 'Flags' });

    const client = devtools.createLocalClient();
    expect(await client.snapshot('cache')).toEqual({ entries: 2 });
    expect(await client.snapshot('engines')).toEqual(['pdf']);
    expect(await client.snapshot('flags')).toBeNull();
    expect(await client.snapshot('unregistered')).toBeNull();
  });

  it('returns only the events after a seq', async () => {
    devtools.setDevtoolsActive(true);
    devtools.devtoolsEvent('cache', 'a');
    devtools.devtoolsEvent('cache', 'b');
    devtools.devtoolsEvent('cache', 'c');

    const client = devtools.createLocalClient();
    const [first] = await client.events('cache');
    const later = await client.events('cache', { afterSeq: first.seq });
    expect(later.map((event) => event.name)).toEqual(['b', 'c']);
  });

  it('tells a subscriber each new event of its source until it unsubscribes', () => {
    devtools.setDevtoolsActive(true);
    const client = devtools.createLocalClient();
    const heard: string[] = [];
    const unsubscribe = client.subscribe('cache', (event) =>
      heard.push(event.name)
    );

    devtools.devtoolsEvent('cache', 'read');
    devtools.devtoolsEvent('native', 'ipc');
    unsubscribe();
    devtools.devtoolsEvent('cache', 'write');

    expect(heard).toEqual(['read']);
  });

  it('runs an action with its args and returns the result', async () => {
    devtools.registerDevtoolsSource({
      id: 'flags',
      title: 'Flags',
      actions: {
        override: async (args) => ({ applied: args }),
      },
    });

    const client = devtools.createLocalClient();
    expect(
      await client.act('flags', 'override', { key: 'a', on: true })
    ).toEqual({ applied: { key: 'a', on: true } });
    expect(await client.act('flags', 'override')).toEqual({ applied: null });
  });

  it('rejects an action the source does not have', async () => {
    devtools.registerDevtoolsSource({
      id: 'flags',
      title: 'Flags',
      actions: { override: () => null },
    });

    const client = devtools.createLocalClient();
    await expect(client.act('flags', 'toString')).rejects.toThrow(
      'devtools source "flags" has no action "toString"'
    );
    await expect(client.act('unregistered', 'override')).rejects.toThrow(
      'devtools source "unregistered" has no action "override"'
    );
  });
});
