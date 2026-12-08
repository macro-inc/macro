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
  cacheSize: number
) {
  return createSingletonRoot(() => {
    const [state, setState] = createSignal<DiffWorkers>({ kind: 'loading' });
    const pool = new WorkerPoolManager(
      {
        workerFactory: () => new DiffWorker(),
        poolSize: 2,
        totalASTLRUCacheSize: cacheSize,
      },
      renderOptions
    );
    onCleanup(() => pool.terminate());

    async function initialize() {
      try {
        await pool.initialize();
        setState({ kind: 'ready', pool });
      } catch (error) {
        console.error(`[${name}] worker initialization failed`, error);
        setState({ kind: 'failed' });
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
