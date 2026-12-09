import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  createLocalClient,
  devtoolsEvent,
  registerDevtoolsSource,
  setDevtoolsActive,
} from '../registry';
import type { DevtoolsEvent } from '../types';
import { devtoolsTabId, startDevtoolsBridge } from './bridge';
import type { DevtoolsTransport } from './protocol';
import { createRemoteClient } from './remote-client';

/** A channel in this page: what one end posts, every other end receives. */
function createMemoryTransport(): DevtoolsTransport {
  const ends = new Set<(data: unknown) => void>();

  return (receive) => {
    ends.add(receive);
    return {
      post: (data) => {
        for (const end of ends) if (end !== receive) end(data);
      },
      close: () => ends.delete(receive),
    };
  };
}

const local = createLocalClient();
let transport: DevtoolsTransport;
let cleanups: (() => void)[];

/** A window's client for the tab the bridge runs in. */
function attach() {
  const remote = createRemoteClient(devtoolsTabId(), transport);
  cleanups.push(remote.close);
  return remote;
}

/** An end that only records, as a window that listens to the channel would. */
function listen() {
  const heard: unknown[] = [];
  const end = transport((data) => heard.push(data));
  cleanups.push(end.close);
  return { heard, post: end.post };
}

beforeEach(() => {
  transport = createMemoryTransport();
  setDevtoolsActive(true);
  cleanups = [
    registerDevtoolsSource({
      id: 'cache',
      title: 'Cache',
      snapshot: () => ({ entries: 2 }),
      actions: { double: (args) => (typeof args === 'number' ? args * 2 : 0) },
    }),
    startDevtoolsBridge(transport),
  ];
});

afterEach(() => {
  for (const cleanup of cleanups.reverse()) cleanup();
  vi.useRealTimers();
});

describe('a remote client and the bridge', () => {
  it('answer sources, snapshot, events and act as the local client does', async () => {
    const remote = attach();
    devtoolsEvent('cache', 'read', { key: 'doc:1' });
    devtoolsEvent('cache', 'evict', null, 'warn');
    const [first] = await local.events('cache');

    expect(remote.kind).toBe('remote');
    expect(await remote.sources()).toEqual(await local.sources());
    expect(await remote.snapshot('cache')).toEqual({ entries: 2 });
    expect(await remote.snapshot('missing')).toBeNull();
    expect(await remote.events('cache')).toEqual(await local.events('cache'));
    expect(await remote.events('cache', { afterSeq: first.seq })).toEqual(
      await local.events('cache', { afterSeq: first.seq })
    );
    expect(await remote.act('cache', 'double', 21)).toBe(42);
    await expect(remote.act('cache', 'missing')).rejects.toThrow(
      'devtools source "cache" has no action "missing"'
    );
  });

  it('hear the events the local client hears, until they unsubscribe', async () => {
    const remote = attach();
    const other = attach();
    const heardLocal: DevtoolsEvent[] = [];
    const heardRemote: DevtoolsEvent[] = [];
    const heardOther: DevtoolsEvent[] = [];
    cleanups.push(local.subscribe('cache', (event) => heardLocal.push(event)));
    const unsubscribe = remote.subscribe('cache', (event) =>
      heardRemote.push(event)
    );
    other.subscribe('cache', (event) => heardOther.push(event));

    devtoolsEvent('cache', 'read');
    devtoolsEvent('flags', 'not subscribed');
    expect(heardRemote).toEqual(heardLocal);
    expect(heardRemote.map((event) => event.name)).toEqual(['read']);

    // One window leaving must not cut the other window off.
    unsubscribe();
    devtoolsEvent('cache', 'write');
    expect(heardRemote.map((event) => event.name)).toEqual(['read']);
    expect(heardOther).toEqual(heardLocal);

    other.close();
    const channel = listen();
    devtoolsEvent('cache', 'evict');
    expect(channel.heard).toEqual([]);
  });

  it('drop a message that does not parse', async () => {
    const remote = attach();
    const heard: DevtoolsEvent[] = [];
    remote.subscribe('cache', (event) => heard.push(event));
    const channel = listen();
    const to = devtoolsTabId();

    channel.post({ type: 'req', id: 'bad-op', to, op: 'explode' });
    channel.post({ type: 'req', id: 7, to, op: 'sources' });
    channel.post({ type: 'event', from: to, event: { source: 'cache' } });
    channel.post('who');

    expect(channel.heard).toEqual([]);
    expect(heard).toEqual([]);
    expect(await remote.snapshot('cache')).toEqual({ entries: 2 });
  });

  it('reject a request to a missing tab after 5 seconds', async () => {
    vi.useFakeTimers();
    const remote = createRemoteClient('no-such-tab', transport);
    cleanups.push(remote.close);

    const request = remote.sources();
    const rejected = expect(request).rejects.toThrow(
      'The Macro tab did not answer "sources" in 5 seconds.'
    );
    await vi.advanceTimersByTimeAsync(4_999);
    expect(await Promise.race([request, 'waiting'])).toBe('waiting');

    await vi.advanceTimersByTimeAsync(1);
    await rejected;
  });
});

describe('the bridge', () => {
  it('says hello to who, and bye when its page goes', () => {
    const channel = listen();
    const tabId = devtoolsTabId();

    channel.post({ type: 'who' });
    expect(channel.heard).toEqual([
      { type: 'hello', tabId, title: document.title, url: expect.any(String) },
    ]);

    window.dispatchEvent(new Event('pagehide'));
    expect(channel.heard.at(-1)).toEqual({ type: 'bye', tabId });
  });
});
