import { fireAndForget } from '@core/util/fireAndForget';
import {
  type WorkerInitializationRenderOptions,
  WorkerPoolManager,
} from '@pierre/diffs/worker';
import DiffWorker from '@pierre/diffs/worker/worker.js?worker';
import { createSingletonRoot } from '@solid-primitives/rootless';
import { createSignal, onCleanup } from 'solid-js';
import { PIERRE_LINE_DIFF_TYPE } from './theme';

/** How long the pool may take to start before callers treat it as failed. */
const START_TIMEOUT_MS = 10_000;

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
  cacheSize: number
) {
  return createSingletonRoot(() => {
    const [state, setState] = createSignal<DiffWorkers>({ kind: 'loading' });
    // Pierre only logs a worker that fails to load (a missing asset, a CSP
    // block) and keeps waiting for it, so a load error or a slow start fails
    // the pool here instead of leaving callers loading for good.
    let failStart: (error: unknown) => void = () => {};
    const startFailed = new Promise<never>((_, reject) => {
      failStart = reject;
    });
    const timeout = setTimeout(
      () => failStart(new Error('worker pool start timed out')),
      START_TIMEOUT_MS
    );
    const pool = new WorkerPoolManager(
      {
        workerFactory: () => {
          const worker = new DiffWorker();
          worker.addEventListener('error', (event) => failStart(event));
          return worker;
        },
        poolSize: 2,
        totalASTLRUCacheSize: cacheSize,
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
 * if it fails, those diffs highlight on the main thread as before.
 */
export const useDiffViewWorkers = createDiffWorkers(
  'diff-view-workers',
  { lineDiffType: PIERRE_LINE_DIFF_TYPE },
  8
);
