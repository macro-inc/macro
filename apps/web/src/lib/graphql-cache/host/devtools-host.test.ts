import {
  createLocalClient,
  type DevtoolsEvent,
  setDevtoolsActive,
} from '@app/lib/devtools';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { CACHE_SOURCE, createDevtoolsCacheHost } from './devtools-host';
import { createNoopCacheHost } from './noop-host';
import type { CacheHost, CacheWriteArgs } from './types';

const SECRET = 'subject-of-a-private-email';
const READ = {
  query: 'query Inbox($search: String) { threads(search: $search) { id } }',
  operationName: 'Inbox',
  variables: { search: SECRET },
};
const WRITE: CacheWriteArgs = {
  ...READ,
  generation: 'generation-1',
  data: { threads: [{ id: SECRET }] },
};

/** The events the `cache` source reported during the test. */
let heard: DevtoolsEvent[];
let unsubscribe: () => void;

beforeEach(() => {
  heard = [];
  unsubscribe = createLocalClient().subscribe(CACHE_SOURCE, (event) =>
    heard.push(event)
  );
});

afterEach(() => {
  unsubscribe();
  setDevtoolsActive(false);
});

function innerHost(overrides: Partial<CacheHost> = {}): CacheHost {
  return {
    ...createNoopCacheHost(),
    readQuery: vi.fn(async () => ({
      kind: 'hit' as const,
      data: { threads: [{ id: SECRET }] },
    })),
    ...overrides,
  };
}

describe('createDevtoolsCacheHost', () => {
  it('returns what the wrapped host returns and records nothing while devtools is off', async () => {
    const inner = innerHost();
    const host = createDevtoolsCacheHost(inner);

    await expect(host.readQuery(READ)).resolves.toEqual({
      kind: 'hit',
      data: { threads: [{ id: SECRET }] },
    });

    expect(inner.readQuery).toHaveBeenCalledWith(READ);
    expect(heard).toEqual([]);
  });

  it('records one call event for a read, with its operation and duration', async () => {
    setDevtoolsActive(true);
    const host = createDevtoolsCacheHost(innerHost());

    await host.readQuery(READ);

    expect(heard).toHaveLength(1);
    expect(heard[0]).toMatchObject({
      name: 'call',
      level: 'info',
      data: { method: 'readQuery', operation: 'Inbox', ok: true },
    });
    expect(heard[0].data).toHaveProperty('ms', expect.any(Number));
  });

  it('records a failed write as one error event and rejects as the wrapped host does', async () => {
    setDevtoolsActive(true);
    const failure = new Error('cache worker timeout: write-query');
    const host = createDevtoolsCacheHost(
      innerHost({ writeQuery: () => Promise.reject(failure) })
    );

    await expect(host.writeQuery(WRITE)).rejects.toBe(failure);

    expect(heard).toHaveLength(1);
    expect(heard[0]).toMatchObject({
      name: 'call',
      level: 'error',
      data: {
        method: 'writeQuery',
        operation: 'Inbox',
        ok: false,
        error: 'cache worker timeout: write-query',
      },
    });
    expect(heard[0].data).toHaveProperty('ms', expect.any(Number));
  });

  it('counts the keys of an invalidation', async () => {
    setDevtoolsActive(true);
    const host = createDevtoolsCacheHost(innerHost());

    await host.invalidate([`Thread:${SECRET}`, 'Thread:2']);

    expect(heard[0].data).toMatchObject({ method: 'invalidate', count: 2 });
  });

  it('never puts variables, keys or data in an event', async () => {
    setDevtoolsActive(true);
    const host = createDevtoolsCacheHost(innerHost());

    await host.readQuery(READ);
    await host.writeQuery(WRITE);
    await host.invalidate([`Thread:${SECRET}`]);

    expect(heard).toHaveLength(3);
    expect(JSON.stringify(heard)).not.toContain(SECRET);
  });

  it('keeps the wrapped host capabilities and leaves other methods unrecorded', async () => {
    setDevtoolsActive(true);
    let paused = false;
    const inner: CacheHost = {
      ...innerHost(),
      get paused() {
        return paused;
      },
    };
    const host = createDevtoolsCacheHost(inner);
    paused = true;

    expect(host.paused).toBe(true);
    expect(host.watchQuery).toBeUndefined();
    expect(host.clientId).toBe('noop');
    await host.currentRevision();
    expect(heard).toEqual([]);
  });
});
