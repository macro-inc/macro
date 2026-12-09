import {
  timeWasmRequest,
  wasmEngineLoading,
  wasmEngineReady,
} from '@app/lib/devtools/wasm';
import type {
  CalculationOperation,
  CalculationRequest,
  CalculationResponse,
} from '../core/calculation-protocol';

export type CalculationWorker = Pick<
  Worker,
  'postMessage' | 'terminate' | 'onmessage' | 'onerror' | 'onmessageerror'
>;
export const CALCULATION_TIMEOUT_MS = 3_000;
const ENGINE_LOAD_TIMEOUT_MS = 15_000;

/** A hung WASM call can only be interrupted by terminating its worker. */
export function createCalculationClient(
  makeWorker: () => CalculationWorker = () =>
    new Worker(new URL('../workers/calculation.worker.ts', import.meta.url), {
      type: 'module',
    }),
  timeoutMs = CALCULATION_TIMEOUT_MS
) {
  let worker: CalculationWorker | undefined;
  let initialized = false;
  let workerStarted = 0;
  let sequence = 0;
  // Counts stopped workers; a new worker has none of the previous one's state.
  let epoch = 0;
  let pending:
    | {
        id: number;
        timer: ReturnType<typeof setTimeout>;
        /** This request's calculation budget, once the engine has started. */
        budgetMs: number;
        resolve: (result: CalculationResponse) => void;
        reject: (error: Error) => void;
      }
    | undefined;

  function stop(error = new Error('Calculation cancelled.')) {
    if (worker) epoch++;
    worker?.terminate();
    worker = undefined;
    initialized = false;
    if (pending) {
      clearTimeout(pending.timer);
      pending.reject(error);
      pending = undefined;
    }
  }

  function run(
    operation: CalculationOperation,
    budgetMs = timeoutMs
  ): Promise<CalculationResponse> {
    if (pending) stop();
    const answer = new Promise<CalculationResponse>((resolve, reject) => {
      try {
        if (!worker) {
          worker = makeWorker();
          workerStarted = performance.now();
          wasmEngineLoading('ironcalc');
          worker.onmessage = (event: MessageEvent<CalculationResponse>) => {
            if (event.data.id !== pending?.id) return;
            const current = pending;
            clearTimeout(current.timer);
            if (event.data.type === 'started') {
              if (!initialized) {
                const ms = performance.now() - workerStarted;
                wasmEngineReady('ironcalc', { ms, thread: 'worker' });
              }
              initialized = true;
              // The handler outlives the request that created the worker.
              current.timer = setTimeout(
                () =>
                  stop(
                    new Error(
                      `Calculation exceeded ${Math.round(current.budgetMs / 1000)} seconds. Simplify or undo the last formula, then retry.`
                    )
                  ),
                current.budgetMs
              );
              return;
            }
            if (event.data.type === 'error') {
              stop(new Error(event.data.message));
              return;
            }
            pending = undefined;
            current.resolve(event.data);
          };
          worker.onerror = () =>
            stop(
              new Error(
                'The calculation engine stopped. Edit a formula or retry.'
              )
            );
          worker.onmessageerror = () =>
            stop(new Error('The calculation result could not be read.'));
        }
        const id = ++sequence;
        pending = {
          id,
          budgetMs,
          resolve,
          reject,
          timer: setTimeout(
            () =>
              stop(
                new Error(
                  initialized
                    ? `Calculation exceeded ${Math.round(budgetMs / 1000)} seconds. Simplify or undo the last formula, then retry.`
                    : 'The calculation engine took too long to load. Check your connection and retry.'
                )
              ),
            initialized ? budgetMs : ENGINE_LOAD_TIMEOUT_MS
          ),
        };
        const request: CalculationRequest = { ...operation, id };
        worker.postMessage(request);
      } catch (error) {
        const cause =
          error instanceof Error
            ? error
            : new Error('Unable to start calculation.');
        stop(cause);
        reject(cause);
      }
    });
    return timeWasmRequest('ironcalc', operation.type, answer);
  }
  return { run, dispose: stop, epoch: () => epoch, busy: () => !!pending };
}
