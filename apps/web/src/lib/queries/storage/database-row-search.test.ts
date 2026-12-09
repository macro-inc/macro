import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import {
  createDatabaseRowSearchSource,
  type DatabaseRowSearchHit,
} from './database-row-search';

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function hit(id: string, title: string): DatabaseRowSearchHit {
  return {
    id,
    tableId: 'table-1',
    databaseId: 'db-1',
    title,
    tableName: 'Tasks',
    databaseName: 'Ops',
    updatedAt: '2026-12-09T18:00:00Z',
  };
}

async function flushMicrotasks() {
  await Promise.resolve();
  await Promise.resolve();
}

describe('createDatabaseRowSearchSource', () => {
  it('discards out-of-order responses and aborts superseded requests', async () => {
    const calls: Array<{
      query: string;
      signal: AbortSignal;
      pending: ReturnType<typeof deferred<DatabaseRowSearchHit[]>>;
    }> = [];

    const harness = createRoot((dispose) => {
      const [term, setTerm] = createSignal('launch');
      const [enabled, setEnabled] = createSignal(true);
      const source = createDatabaseRowSearchSource(term, enabled, {
        debounceMs: 0,
        fetcher: ({ query, signal }) => {
          const pending = deferred<DatabaseRowSearchHit[]>();
          calls.push({ query, signal, pending });
          return pending.promise;
        },
      });
      return { dispose, setTerm, setEnabled, source };
    });

    await flushMicrotasks();
    expect(calls).toHaveLength(1);
    expect(calls[0]?.query).toBe('launch');
    expect(harness.source.isLoading()).toBe(true);

    // Supersede the first search before it resolves.
    harness.setTerm('roadmap');
    await flushMicrotasks();
    expect(calls).toHaveLength(2);
    expect(calls[0]?.signal.aborted).toBe(true);
    expect(calls[1]?.query).toBe('roadmap');

    // Second request settles first with the current results.
    const roadmapHit = hit('row-2', 'Roadmap');
    calls[1]?.pending.resolve([roadmapHit]);
    await flushMicrotasks();
    expect(harness.source.rows()).toEqual([roadmapHit]);
    expect(harness.source.isLoading()).toBe(false);

    // Stale first request settles late and must NOT overwrite newer rows.
    calls[0]?.pending.resolve([hit('row-1', 'Old Launch')]);
    await flushMicrotasks();
    expect(harness.source.rows()).toEqual([roadmapHit]);

    harness.dispose();
  });

  it('clears results and aborts in-flight requests when disabled or disposed', async () => {
    const calls: Array<{
      signal: AbortSignal;
      pending: ReturnType<typeof deferred<DatabaseRowSearchHit[]>>;
    }> = [];

    const harness = createRoot((dispose) => {
      const [term] = createSignal('alpha');
      const [enabled, setEnabled] = createSignal(true);
      const source = createDatabaseRowSearchSource(term, enabled, {
        debounceMs: 0,
        fetcher: ({ signal }) => {
          const pending = deferred<DatabaseRowSearchHit[]>();
          calls.push({ signal, pending });
          return pending.promise;
        },
      });
      return { dispose, setEnabled, source };
    });

    await flushMicrotasks();
    calls[0]?.pending.resolve([hit('row-1', 'Alpha')]);
    await flushMicrotasks();
    expect(harness.source.rows()).toHaveLength(1);

    harness.setEnabled(false);
    await flushMicrotasks();
    expect(harness.source.rows()).toEqual([]);
    expect(harness.source.isLoading()).toBe(false);

    harness.setEnabled(true);
    await flushMicrotasks();
    expect(calls).toHaveLength(2);
    expect(calls[1]?.signal.aborted).toBe(false);

    harness.dispose();
    expect(calls[1]?.signal.aborted).toBe(true);
  });

  it('recovers from errors via retry and drops responses after a viewer switch', async () => {
    const calls: Array<{
      pending: ReturnType<typeof deferred<DatabaseRowSearchHit[]>>;
    }> = [];

    const harness = createRoot((dispose) => {
      const [term] = createSignal('ops');
      const [viewer, setViewer] = createSignal<string | undefined>('user-a');
      const source = createDatabaseRowSearchSource(term, () => true, {
        debounceMs: 0,
        viewerId: viewer,
        fetcher: () => {
          const pending = deferred<DatabaseRowSearchHit[]>();
          calls.push({ pending });
          return pending.promise;
        },
      });
      return { dispose, setViewer, source };
    });

    await flushMicrotasks();
    calls[0]?.pending.reject(new Error('network down'));
    await flushMicrotasks();
    expect(harness.source.error()?.message).toBe('network down');
    expect(harness.source.isLoading()).toBe(false);

    // Retry clears error and succeeds.
    await harness.source.retry();
    await flushMicrotasks();
    expect(calls).toHaveLength(2);
    const recovered = hit('row-recovered', 'Ops runbook');
    calls[1]?.pending.resolve([recovered]);
    await flushMicrotasks();
    expect(harness.source.error()).toBeUndefined();
    expect(harness.source.rows()).toEqual([recovered]);

    // Switching viewers directly clears the previous viewer's rows immediately,
    // before the new viewer's request settles, and keeps them empty on failure.
    harness.setViewer('user-b');
    await flushMicrotasks();
    expect(calls).toHaveLength(3);
    expect(harness.source.rows()).toEqual([]);

    calls[2]?.pending.reject(new Error('user-b fetch failed'));
    await flushMicrotasks();
    expect(harness.source.rows()).toEqual([]);
    expect(harness.source.error()?.message).toBe('user-b fetch failed');

    await harness.source.retry();
    await flushMicrotasks();
    expect(calls).toHaveLength(4);
    const userBHit = hit('row-b', 'User B row');
    calls[3]?.pending.resolve([userBHit]);
    await flushMicrotasks();
    expect(harness.source.rows()).toEqual([userBHit]);

    harness.dispose();
  });
});
