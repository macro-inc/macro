/**
 * How the wasm engines report to devtools: each load and each call is an
 * event of the `wasm` source. The page side of an engine calls these; a
 * worker has its own copy of the registry, so nothing here runs in one.
 */
import { devtoolsActive, devtoolsEvent } from './registry';
import type { DevtoolsEvent, Json } from './types';

export const WASM_SOURCE = 'wasm';

/** The engines, by the name of their wasm package. */
export const WASM_ENGINES = [
  'agent_fold',
  'database_sql',
  'natural_time',
  'password_import',
  'pptx_engine',
  'docx_engine',
  'fig_engine',
  'psd_engine',
  'ai_engine',
  'ironcalc',
] as const;

export type WasmEngine = (typeof WASM_ENGINES)[number];
export type WasmThread = 'main' | 'worker';

/** The median is of this many of an engine's newest calls. */
const MEDIAN_CALLS = 1000;

/** When each engine that is still loading started, on the `performance.now()` clock. */
const loadingSince = new Map<WasmEngine, number>();
/** The engines that reported ready and have not failed since. */
const readyEngines = new Set<WasmEngine>();

/**
 * What an event says about an error: the code a caller passes as a string, or
 * the error's name. Never its message, which can quote the document or the
 * statement the engine failed on.
 */
function errorCode(error: unknown): string {
  if (typeof error === 'string') return error;
  return error instanceof Error ? error.name : 'error';
}

/** Tenths of a millisecond are enough to read, and keep the events short. */
const rounded = (ms: number) => Math.round(ms * 10) / 10;

/**
 * The engine's wasm started to load, or the page started a worker that loads
 * it. One more worker of an engine that is ready is not a new load.
 */
export function wasmEngineLoading(engine: WasmEngine): void {
  if (!devtoolsActive() || readyEngines.has(engine)) return;

  loadingSince.set(engine, performance.now());
  devtoolsEvent(WASM_SOURCE, 'loading', { engine });
}

/** The engine can take calls. `bytes` is the size of its wasm file as sent, where the page knows it. */
export function wasmEngineReady(
  engine: WasmEngine,
  load: { ms: number; bytes?: number; thread: WasmThread }
): void {
  loadingSince.delete(engine);
  readyEngines.add(engine);
  devtoolsEvent(WASM_SOURCE, 'ready', {
    engine,
    ms: rounded(load.ms),
    thread: load.thread,
    ...(load.bytes !== undefined && { bytes: load.bytes }),
  });
}

/** The engine's load failed, or its worker died. `error` is a code or an `Error`, kept by name. */
export function wasmEngineFailed(engine: WasmEngine, error: unknown): void {
  loadingSince.delete(engine);
  readyEngines.delete(engine);
  devtoolsEvent(
    WASM_SOURCE,
    'failed',
    { engine, error: errorCode(error) },
    'error'
  );
}

/**
 * One call to the engine took `ms` and succeeded or not.
 *
 * A worker engine loads its wasm inside the worker, where the page cannot see
 * it. So its first call that succeeds after `wasmEngineLoading` also reports
 * it ready: the load time then runs from the worker's start to that answer.
 */
export function wasmEngineCall(
  engine: WasmEngine,
  op: string,
  ms: number,
  ok: boolean,
  error?: unknown
): void {
  if (!devtoolsActive()) return;

  const loadStarted = loadingSince.get(engine);
  if (ok && loadStarted !== undefined) {
    wasmEngineReady(engine, {
      ms: performance.now() - loadStarted,
      thread: 'worker',
    });
  }

  const call = { engine, op, ms: rounded(ms), ok };
  if (ok) devtoolsEvent(WASM_SOURCE, 'call', call);
  else
    devtoolsEvent(
      WASM_SOURCE,
      'call',
      { ...call, error: errorCode(error) },
      'error'
    );
}

/** Runs a synchronous engine call and reports how long it took. */
export function timeWasmCall<T>(
  engine: WasmEngine,
  op: string,
  run: () => T
): T {
  if (!devtoolsActive()) return run();

  const started = performance.now();
  try {
    const result = run();
    wasmEngineCall(engine, op, performance.now() - started, true);
    return result;
  } catch (error) {
    wasmEngineCall(engine, op, performance.now() - started, false, error);
    throw error;
  }
}

async function timedRequest<T>(
  engine: WasmEngine,
  op: string,
  answer: Promise<T>
): Promise<T> {
  const started = performance.now();
  try {
    const value = await answer;
    wasmEngineCall(engine, op, performance.now() - started, true);
    return value;
  } catch (error) {
    wasmEngineCall(engine, op, performance.now() - started, false, error);
    throw error;
  }
}

/** Reports how long a request took, from now until `answer` settles. */
export function timeWasmRequest<T>(
  engine: WasmEngine,
  op: string,
  answer: Promise<T>
): Promise<T> {
  return devtoolsActive() ? timedRequest(engine, op, answer) : answer;
}

/** The size of a fetched wasm file, when the server gives it. */
export function wasmResponseBytes(response: Response): number | undefined {
  const bytes = Number(response.headers.get('content-length'));
  return bytes > 0 ? bytes : undefined;
}

export type WasmEngineStatus = 'not loaded' | 'loading' | 'ready' | 'failed';

/** What devtools knows about one engine. `null` is not known yet. */
export type WasmEngineRow = {
  engine: string;
  status: WasmEngineStatus;
  loadMs: number | null;
  bytes: number | null;
  thread: WasmThread | null;
  calls: number;
  errors: number;
  medianMs: number | null;
  maxMs: number | null;
  lastError: string | null;
};

export type WasmSnapshot = { engines: WasmEngineRow[] };

const numberOr = <T>(value: Json | undefined, other: T) =>
  typeof value === 'number' ? value : other;

function median(values: number[]): number | null {
  if (values.length === 0) return null;
  const sorted = values.toSorted((a, b) => a - b);
  const middle = Math.floor(sorted.length / 2);
  return sorted.length % 2 === 1
    ? sorted[middle]
    : rounded((sorted[middle - 1] + sorted[middle]) / 2);
}

/**
 * Folds `wasm` events into one row per engine. Give `add` every event, in
 * order. It keeps counts instead of the events, so a row stays right after
 * the source's event buffer has dropped the engine's load.
 */
export function createWasmFold() {
  const rows = new Map<string, WasmEngineRow>();
  const callTimes = new Map<string, number[]>();

  for (const engine of WASM_ENGINES) {
    rows.set(engine, {
      engine,
      status: 'not loaded',
      loadMs: null,
      bytes: null,
      thread: null,
      calls: 0,
      errors: 0,
      medianMs: null,
      maxMs: null,
      lastError: null,
    });
    callTimes.set(engine, []);
  }

  return {
    add(event: DevtoolsEvent): void {
      const data = event.data;
      if (data === null || typeof data !== 'object' || Array.isArray(data))
        return;
      const row = rows.get(String(data.engine));
      const times = callTimes.get(String(data.engine));
      if (!row || !times) return;

      if (event.name === 'loading') row.status = 'loading';

      if (event.name === 'ready') {
        row.status = 'ready';
        row.loadMs = numberOr(data.ms, null);
        row.bytes = numberOr(data.bytes, null);
        row.thread = data.thread === 'main' ? 'main' : 'worker';
      }

      if (event.name === 'failed') {
        row.status = 'failed';
        row.lastError = String(data.error);
      }

      if (event.name === 'call') {
        const ms = numberOr(data.ms, 0);
        row.calls += 1;
        row.maxMs = Math.max(row.maxMs ?? 0, ms);
        times.push(ms);
        if (times.length > MEDIAN_CALLS) times.shift();

        if (data.ok === true) {
          // An engine that answers is loaded, also when devtools started to
          // record after its load, or after one of its workers died.
          row.status = 'ready';
        } else {
          row.errors += 1;
          row.lastError = String(data.error);
          // A worker engine that has only failed so far may never have loaded.
          if (row.status === 'loading') row.status = 'failed';
        }
      }
    },

    snapshot(): WasmSnapshot {
      return {
        engines: [...rows.values()].map((row) => ({
          ...row,
          medianMs: median(callTimes.get(row.engine) ?? []),
        })),
      };
    },
  };
}
