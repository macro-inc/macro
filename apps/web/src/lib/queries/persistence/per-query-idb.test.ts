import 'fake-indexeddb/auto';
import { IDBObjectStore } from 'fake-indexeddb';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  createPerQueryIDBStore,
  type PersistedQueryEntry,
} from './per-query-idb';

const entry = (id: string): PersistedQueryEntry => ({
  queryHash: id,
  queryKey: [id],
  data: id,
  dataUpdatedAt: 1,
  persistedAt: 1,
  buster: 'test',
});
const store = () =>
  createPerQueryIDBStore({
    dbName: `query-clear-test-${crypto.randomUUID()}`,
    debounceMs: 60_000,
  });

let connections: IDBDatabase[];
beforeEach(() => {
  connections = [];
  const open = indexedDB.open.bind(indexedDB);
  vi.spyOn(indexedDB, 'open').mockImplementation((...args) => {
    const request = open(...args);
    request.addEventListener('success', () => connections.push(request.result));
    return request;
  });
});
afterEach(() => {
  vi.restoreAllMocks();
  for (const db of connections) db.close();
});

describe('query persistence connection recovery', () => {
  it('recovers reads, writes, deletes and clear without losing cached entries', async () => {
    const db = store();
    db.set(entry('original'));
    await db.flush({ throwOnError: true });
    connections.at(-1)!.close();
    expect(await db.get('original')).toEqual(entry('original'));
    connections.at(-1)!.close();
    db.set(entry('next'));
    await db.flush({ throwOnError: true });
    expect(await db.get('original')).toEqual(entry('original'));
    connections.at(-1)!.close();
    db.remove('original');
    await db.flush({ throwOnError: true });
    expect(await db.get('original')).toBeUndefined();
    expect(await db.get('next')).toEqual(entry('next'));
    connections.at(-1)!.close();
    await db.clear();
    expect(await db.get('next')).toBeUndefined();
    expect(connections).toHaveLength(5);
  });

  it('shares the replacement across stores for the same database', async () => {
    const name = crypto.randomUUID();
    const first = createPerQueryIDBStore({ dbName: name });
    const second = createPerQueryIDBStore({ dbName: name });
    await Promise.all([first.get('missing'), second.get('missing')]);
    expect(connections).toHaveLength(1);
    connections[0].close();
    await Promise.all([first.get('missing'), second.get('missing')]);
    expect(connections).toHaveLength(2);
  });

  it('does not write an old generation when clear runs during recovery', async () => {
    const db = store();
    await db.clear();
    let clearing: Promise<void> | undefined;
    vi.spyOn(connections[0], 'transaction').mockImplementationOnce(() => {
      clearing = db.clear();
      throw new DOMException('Closing', 'InvalidStateError');
    });
    const put = vi.spyOn(IDBObjectStore.prototype, 'put');
    db.set(entry('old'));
    await db.flush({ throwOnError: true });
    await clearing;
    expect(put).not.toHaveBeenCalled();
    db.set(entry('new'));
    await db.flush({ throwOnError: true });
    expect(await db.get('old')).toBeUndefined();
    expect(await db.get('new')).toEqual(entry('new'));
  });

  it('retains pending writes after recovery is exhausted', async () => {
    const db = store();
    await db.clear();
    vi.spyOn(console, 'error').mockImplementation(() => {});
    const transaction = vi
      .spyOn(IDBDatabase.prototype, 'transaction')
      .mockImplementation(() => {
        throw new DOMException('Closing', 'InvalidStateError');
      });
    db.set(entry('pending'));
    await expect(db.flush({ throwOnError: true })).rejects.toMatchObject({
      name: 'InvalidStateError',
    });
    expect(transaction).toHaveBeenCalledTimes(2);
    transaction.mockRestore();
    await db.flush({ throwOnError: true });
    expect(await db.get('pending')).toEqual(entry('pending'));
  });
});

describe('clearable query persistence', () => {
  it('rejects a strict flush on storage failure and retries the pending data', async () => {
    const db = store();
    vi.spyOn(console, 'error').mockImplementation(() => {});
    vi.spyOn(IDBObjectStore.prototype, 'put').mockImplementationOnce(() => {
      throw new Error('Storage unavailable');
    });
    db.set(entry('pending'));
    await expect(db.flush({ throwOnError: true })).rejects.toThrow(
      'Storage unavailable'
    );
    await db.flush({ throwOnError: true });
    expect(await db.get('pending')).toEqual(entry('pending'));
  });

  it('strict flush waits for an already started write with an empty pending queue', async () => {
    const db = store();
    await db.clear();
    const started = Promise.withResolvers<void>();
    const put = IDBObjectStore.prototype.put;
    let completed = false;
    vi.spyOn(IDBObjectStore.prototype, 'put').mockImplementationOnce(function (
      this: IDBObjectStore,
      value,
      key
    ) {
      this.transaction.addEventListener('complete', () => {
        completed = true;
      });
      started.resolve();
      return put.call(this, value, key);
    });
    db.set(entry('pending'));
    const background = db.flush();
    await started.promise;
    await db.flush({ throwOnError: true });
    expect(completed).toBe(true);
    await background;
  });

  it('fences pending puts and deletes', async () => {
    const db = store();
    db.set(entry('old'));
    await db.flush();
    db.set(entry('pending'));
    db.remove('old');
    await db.clear();
    await db.flush();
    expect(await db.get('old')).toBeUndefined();
    expect(await db.get('pending')).toBeUndefined();
  });

  it('orders clear after old writes and before new-session writes', async () => {
    const db = store();
    db.set(entry('old'));
    const flushing = db.flush();
    const clearing = db.clear();
    db.set(entry('new'));
    const newWrite = db.flush();
    await Promise.all([flushing, clearing, newWrite]);
    expect(await db.get('old')).toBeUndefined();
    expect(await db.get('new')).toEqual(entry('new'));
    await db.clear();
  });

  it('waits for an already started transaction before clearing', async () => {
    const db = store();
    await db.clear();
    const started = Promise.withResolvers<void>();
    const put = IDBObjectStore.prototype.put;
    vi.spyOn(IDBObjectStore.prototype, 'put').mockImplementationOnce(function (
      this: IDBObjectStore,
      value,
      key
    ) {
      const request = put.call(this, value, key);
      started.resolve();
      return request;
    });
    db.set(entry('old'));
    const flushing = db.flush();
    await started.promise;
    const clearing = db.clear();
    await Promise.all([flushing, clearing]);
    expect(await db.get('old')).toBeUndefined();
  });

  it('does not resurrect failed old writes after clear', async () => {
    const db = store();
    await db.clear();
    let clearing: Promise<void> | undefined;
    vi.spyOn(IDBObjectStore.prototype, 'put').mockImplementationOnce(() => {
      clearing = db.clear();
      throw new Error('Simulated storage failure');
    });
    db.set(entry('old'));
    await db.flush();
    await clearing;
    await db.flush();
    expect(await db.get('old')).toBeUndefined();
  });
});

describe('removing query key prefixes', () => {
  it('deletes a prefix and the keys that extend it, and nothing that only shares its text', async () => {
    const db = store();
    const removed = ['["a","b"]', '["a","b","user-1"]', '["a","b",{"x":1}]'];
    const kept = ['["a","bc"]', '["a","b-"]', '["a"]', '["a","c","user-1"]'];
    for (const hash of [...removed, ...kept]) db.set(entry(hash));
    await db.flush();

    await db.removeKeyPrefixes([['a', 'b']]);

    for (const hash of removed) expect(await db.get(hash)).toBeUndefined();
    for (const hash of kept) expect(await db.get(hash)).toEqual(entry(hash));
  });

  it('reads no stored entry', async () => {
    const db = store();
    db.set(entry('["a","b"]'));
    await db.flush();
    const openCursor = vi.spyOn(IDBObjectStore.prototype, 'openCursor');
    const get = vi.spyOn(IDBObjectStore.prototype, 'get');

    await db.removeKeyPrefixes([['a', 'b']]);

    expect(openCursor).not.toHaveBeenCalled();
    expect(get).not.toHaveBeenCalled();
    expect(await db.get('["a","b"]')).toBeUndefined();
  });
});

describe('disposed query persistence', () => {
  const names = async () =>
    (await indexedDB.databases()).flatMap((database) =>
      database.name ? [database.name] : []
    );

  it('drops pending writes and never reopens its database', async () => {
    vi.useFakeTimers();
    try {
      const dbName = `query-dispose-test-${crypto.randomUUID()}`;
      const db = createPerQueryIDBStore({ dbName, debounceMs: 10 });
      db.set(entry('before'));
      db.dispose();
      db.set(entry('after'));
      db.remove('before');
      await vi.advanceTimersByTimeAsync(50);
      await db.flush();
      await db.clear();

      expect(await names()).not.toContain(dbName);
      await expect(db.get('before')).rejects.toThrow('Query store disposed');
      expect(await names()).not.toContain(dbName);
    } finally {
      vi.useRealTimers();
    }
  });

  it('fences a write already waiting for its transaction', async () => {
    const dbName = `query-dispose-test-${crypto.randomUUID()}`;
    const db = createPerQueryIDBStore({ dbName, debounceMs: 60_000 });
    db.set(entry('old'));
    await db.flush();
    db.set(entry('late'));
    const flushing = db.flush();
    db.dispose();
    await flushing;
    // Another owner may open the same database again on purpose.
    const reader = createPerQueryIDBStore({ dbName });
    expect(await reader.get('late')).toBeUndefined();
    expect(await reader.get('old')).toEqual(entry('old'));
  });

  it.each([
    [
      'prune',
      (db: ReturnType<typeof createPerQueryIDBStore>) => db.prune(() => false),
    ],
    [
      'removeKeyPrefixes',
      (db: ReturnType<typeof createPerQueryIDBStore>) =>
        db.removeKeyPrefixes([['old']]),
    ],
  ] as const)(
    'makes %s a no-op, queued before or called after',
    async (_, run) => {
      const dbName = `query-dispose-test-${crypto.randomUUID()}`;
      const db = createPerQueryIDBStore({ dbName, debounceMs: 60_000 });
      db.set(entry('old'));
      await db.flush();
      db.set(entry('late'));
      const flushing = db.flush();
      const queued = run(db);
      db.dispose();

      await expect(queued).resolves.toBeUndefined();
      await expect(run(db)).resolves.toBeUndefined();
      await flushing;
      const reader = createPerQueryIDBStore({ dbName });
      expect(await reader.get('old')).toEqual(entry('old'));
    }
  );
});
