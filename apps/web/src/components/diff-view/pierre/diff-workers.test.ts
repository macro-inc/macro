/** @vitest-environment jsdom */

import { waitFor } from '@solidjs/testing-library';
import { createRoot } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import { createDiffWorkers, useDiffViewWorkers } from './diff-workers';
import { PIERRE_LINE_DIFF_TYPE } from './theme';

const mocks = vi.hoisted(() => ({
  construct: vi.fn(),
  initialize: vi.fn<() => Promise<void>>(),
  terminate: vi.fn(),
  worker: vi.fn(),
}));
vi.mock('@pierre/diffs/worker', () => ({
  WorkerPoolManager: class {
    constructor(...args: unknown[]) {
      mocks.construct(...args);
    }
    initialize = mocks.initialize;
    terminate = mocks.terminate;
  },
}));
vi.mock('@pierre/diffs/worker/worker.js?worker', () => ({
  default: mocks.worker,
}));

describe('diff workers', () => {
  it('starts lazily, shares the pool, and terminates after the last body unmounts', async () => {
    const useDiffWorkers = createDiffWorkers(
      'test-workers',
      {},
      { cacheSize: 4 }
    );
    expect(mocks.construct).not.toHaveBeenCalled();
    let resolve!: () => void;
    mocks.initialize.mockReturnValue(
      new Promise<void>((done) => {
        resolve = done;
      })
    );
    const first = createRoot((dispose) => ({
      dispose,
      state: useDiffWorkers(),
    }));
    const second = createRoot((dispose) => ({
      dispose,
      state: useDiffWorkers(),
    }));
    expect(mocks.construct).toHaveBeenCalledTimes(1);
    expect(first.state).toBe(second.state);
    expect(first.state().kind).toBe('loading');
    resolve();
    await waitFor(() => expect(first.state().kind).toBe('ready'));
    first.dispose();
    await Promise.resolve();
    expect(mocks.terminate).not.toHaveBeenCalled();
    second.dispose();
    await waitFor(() => expect(mocks.terminate).toHaveBeenCalledTimes(1));
  });

  it('reports initialization failure without exposing a pool that falls back to the main thread', async () => {
    const useDiffWorkers = createDiffWorkers(
      'test-workers',
      {},
      { cacheSize: 4 }
    );
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    mocks.initialize.mockRejectedValue(new Error('worker unavailable'));
    const root = createRoot((dispose) => ({
      dispose,
      state: useDiffWorkers(),
    }));
    await waitFor(() => expect(root.state().kind).toBe('failed'));
    root.dispose();
    await Promise.resolve();
    error.mockRestore();
  });

  it('gives each set of render options its own pool, the diff view matching its renderer', async () => {
    mocks.construct.mockClear();
    mocks.initialize.mockResolvedValue(undefined);
    const useAgentWorkers = createDiffWorkers(
      'test-agent-workers',
      { lineDiffType: 'none' },
      { cacheSize: 4 }
    );
    const view = createRoot((dispose) => ({
      dispose,
      state: useDiffViewWorkers(),
    }));
    const agent = createRoot((dispose) => ({
      dispose,
      state: useAgentWorkers(),
    }));
    expect(mocks.construct).toHaveBeenCalledTimes(2);
    expect(mocks.construct.mock.calls.map((call) => call[1])).toEqual([
      { lineDiffType: PIERRE_LINE_DIFF_TYPE },
      { lineDiffType: 'none' },
    ]);
    await waitFor(() => expect(view.state().kind).toBe('ready'));
    await waitFor(() => expect(agent.state().kind).toBe('ready'));
    const pools = [view.state(), agent.state()].map((state) =>
      state.kind === 'ready' ? state.pool : undefined
    );
    expect(pools[0]).not.toBe(pools[1]);
    view.dispose();
    agent.dispose();
  });

  it('fails the pool when a worker cannot load, so callers stop waiting', async () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    mocks.construct.mockClear();
    mocks.terminate.mockClear();
    mocks.initialize.mockReturnValue(new Promise<void>(() => {}));
    const listeners: Array<(event: Event) => void> = [];
    mocks.worker.mockImplementation(function worker() {
      return {
        addEventListener: (_: string, listener: (event: Event) => void) =>
          listeners.push(listener),
      };
    });
    const useWorkers = createDiffWorkers(
      'test-load-error',
      {},
      { cacheSize: 4 }
    );
    const root = createRoot((dispose) => ({ dispose, state: useWorkers() }));
    const options = mocks.construct.mock.calls[0]?.[0] as {
      workerFactory: () => unknown;
    };
    options.workerFactory();
    expect(root.state().kind).toBe('loading');
    for (const listener of listeners) listener(new Event('error'));
    await waitFor(() => expect(root.state().kind).toBe('failed'));
    expect(mocks.terminate).toHaveBeenCalled();
    root.dispose();
    error.mockRestore();
  });

  it('fails a pool with a start timeout once it passes, and waits without one', async () => {
    vi.useFakeTimers();
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    mocks.initialize.mockReturnValue(new Promise<void>(() => {}));
    const useTimed = createDiffWorkers(
      'test-timeout',
      {},
      { cacheSize: 4, startTimeoutMs: 10_000 }
    );
    const useWaiting = createDiffWorkers('test-wait', {}, { cacheSize: 4 });
    const root = createRoot((dispose) => ({ dispose, state: useTimed() }));
    const waiting = createRoot((dispose) => ({
      dispose,
      state: useWaiting(),
    }));
    await vi.advanceTimersByTimeAsync(9_000);
    expect(root.state().kind).toBe('loading');
    await vi.advanceTimersByTimeAsync(60_000);
    expect(root.state().kind).toBe('failed');
    expect(waiting.state().kind).toBe('loading');
    root.dispose();
    waiting.dispose();
    error.mockRestore();
    vi.useRealTimers();
  });
});
