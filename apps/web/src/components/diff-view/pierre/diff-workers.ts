import { fireAndForget } from '@core/util/fireAndForget';
import {
  type WorkerInitializationRenderOptions,
  WorkerPoolManager,
} from '@pierre/diffs/worker';
import DiffWorker from '@pierre/diffs/worker/worker.js?worker';
import { createSingletonRoot } from '@solid-primitives/rootless';
import { createSignal, onCleanup } from 'solid-js';
import { PIERRE_LINE_DIFF_TYPE } from './theme';

export type DiffWorkers =
  | { kind: 'loading' }
  | { kind: 'ready'; pool: WorkerPoolManager }
  | { kind: 'failed' };

/**
 * A hook to one bounded pool of Pierre highlighting workers, shared while any
 * caller is mounted and terminated after the last; it never starts on import.
 * A diff highlighted in a pool uses the pool's render options, so each set of
 * options needs its own pool. Callers decide what a failed pool means.
 */
export function createDiffWorkers(
  name: string,
  renderOptions: WorkerInitializationRenderOptions,
  options: {
    cacheSize: number;
    /** Fails a pool still starting after this long; omit to wait for it. */
    startTimeoutMs?: number;
  }
) {
  return createSingletonRoot(() => {
    const [state, setState] = createSignal<DiffWorkers>({ kind: 'loading' });
    // Pierre only logs a worker that fails to load (a missing asset, a CSP
    // block) and keeps waiting for it, so a load error fails the pool here
    // instead of leaving callers loading for good; so does a slow start, for
    // a caller with somewhere better to go.
    let failStart: (error: unknown) => void = () => {};
    const startFailed = new Promise<never>((_, reject) => {
      failStart = reject;
    });
    const timeout =
      options.startTimeoutMs === undefined
        ? undefined
        : setTimeout(
            () => failStart(new Error('worker pool start timed out')),
            options.startTimeoutMs
          );
    const pool = new WorkerPoolManager(
      {
        workerFactory: () => {
          const worker = new DiffWorker();
          worker.addEventListener('error', (event) => failStart(event));
          return worker;
        },
        poolSize: 2,
        totalASTLRUCacheSize: options.cacheSize,
      },
      renderOptions
    );
    onCleanup(() => {
      clearTimeout(timeout);
      pool.terminate();
    });

    async function initialize() {
      try {
        await Promise.race([pool.initialize(), startFailed]);
        setState({ kind: 'ready', pool });
      } catch (error) {
        console.error(`[${name}] worker initialization failed`, error);
        pool.terminate();
        setState({ kind: 'failed' });
      } finally {
        clearTimeout(timeout);
      }
    }
    fireAndForget(initialize(), name);
    return state;
  });
}

/**
 * Highlights long diffs off the main thread. Its options match
 * `PierreFileDiff`'s, so a worker highlights exactly as the main thread would;
 * if it fails or has not started in 10 s, those diffs highlight on the main
 * thread as before.
 */
export const useDiffViewWorkers = createDiffWorkers(
  'diff-view-workers',
  { lineDiffType: PIERRE_LINE_DIFF_TYPE },
  { cacheSize: 8, startTimeoutMs: 10_000 }
);
