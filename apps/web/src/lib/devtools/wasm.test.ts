import { beforeEach, describe, expect, it, vi } from 'vitest';
import type * as Registry from './registry';
import type * as Wasm from './wasm';

// The registry and the engines' load times are module state. Each test loads
// a fresh copy, with devtools recording.
let registry: typeof Registry;
let wasm: typeof Wasm;

beforeEach(async () => {
  vi.resetModules();
  registry = await import('./registry');
  wasm = await import('./wasm');
  registry.setDevtoolsActive(true);
});

/** The row of `engine` after a fold of every event reported so far. */
async function rowOf(engine: Wasm.WasmEngine) {
  const fold = wasm.createWasmFold();
  const events = await registry.createLocalClient().events(wasm.WASM_SOURCE);
  for (const event of events) fold.add(event);
  return fold.snapshot().engines.find((row) => row.engine === engine);
}

describe('the fold of wasm events', () => {
  it('gives every engine a row, not loaded until it reports', async () => {
    const fold = wasm.createWasmFold();

    expect(fold.snapshot().engines.map((row) => row.engine)).toEqual([
      ...wasm.WASM_ENGINES,
    ]);
    expect(await rowOf('psd_engine')).toMatchObject({
      status: 'not loaded',
      calls: 0,
      medianMs: null,
    });
  });

  it('follows a load from loading to ready', async () => {
    wasm.wasmEngineLoading('natural_time');
    expect(await rowOf('natural_time')).toMatchObject({ status: 'loading' });

    wasm.wasmEngineReady('natural_time', {
      ms: 12.34,
      bytes: 2048,
      thread: 'main',
    });
    expect(await rowOf('natural_time')).toMatchObject({
      status: 'ready',
      loadMs: 12.3,
      bytes: 2048,
      thread: 'main',
    });
  });

  it('shows a failed load with its code', async () => {
    wasm.wasmEngineLoading('docx_engine');
    wasm.wasmEngineFailed('docx_engine', 'worker died');

    expect(await rowOf('docx_engine')).toMatchObject({
      status: 'failed',
      lastError: 'worker died',
    });
  });

  it('records an error by its name, never its message', async () => {
    const quoting = new TypeError('invalid type: string "the user wrote this"');
    wasm.wasmEngineCall('agent_fold', 'push', 2, false, quoting);
    wasm.wasmEngineFailed('agent_fold', quoting);

    const events = await registry.createLocalClient().events(wasm.WASM_SOURCE);
    expect(JSON.stringify(events)).not.toContain('the user wrote this');
    expect(await rowOf('agent_fold')).toMatchObject({ lastError: 'TypeError' });
  });

  it('counts calls and errors, with the median and the longest call', async () => {
    wasm.wasmEngineCall('pptx_engine', 'render', 4, true);
    wasm.wasmEngineCall('pptx_engine', 'render', 10, true);
    wasm.wasmEngineCall('pptx_engine', 'open', 100, false, 'trapped');
    wasm.wasmEngineCall('pptx_engine', 'render', 6, true);
    wasm.wasmEngineCall('docx_engine', 'open', 999, true);

    expect(await rowOf('pptx_engine')).toMatchObject({
      calls: 4,
      errors: 1,
      medianMs: 8,
      maxMs: 100,
      lastError: 'trapped',
    });
  });

  it('reports a worker engine ready at its first call that succeeds', async () => {
    wasm.wasmEngineLoading('agent_fold');
    expect(await rowOf('agent_fold')).toMatchObject({ status: 'loading' });

    // Only failures so far: its wasm may never have loaded.
    wasm.wasmEngineCall('agent_fold', 'push', 3, false, 'rejected');
    expect(await rowOf('agent_fold')).toMatchObject({ status: 'failed' });

    wasm.wasmEngineCall('agent_fold', 'push', 3, true);
    expect(await rowOf('agent_fold')).toMatchObject({
      status: 'ready',
      loadMs: expect.any(Number),
      bytes: null,
      thread: 'worker',
    });
  });

  it('keeps a ready engine ready when one more of its workers starts', async () => {
    wasm.wasmEngineLoading('ai_engine');
    wasm.wasmEngineReady('ai_engine', { ms: 300, thread: 'worker' });

    wasm.wasmEngineLoading('ai_engine');
    wasm.wasmEngineCall('ai_engine', 'open', 20, true);

    expect(await rowOf('ai_engine')).toMatchObject({
      status: 'ready',
      loadMs: 300,
    });
  });

  it('shows an engine ready when its load was not recorded but it answers', async () => {
    wasm.wasmEngineCall('ironcalc', 'calculate', 5, true);

    expect(await rowOf('ironcalc')).toMatchObject({
      status: 'ready',
      loadMs: null,
    });
  });
});

describe('timing a call', () => {
  it('reports a request that rejects as a failed call and still rejects', async () => {
    const answer = Promise.reject(new Error('no such slide'));

    await expect(
      wasm.timeWasmRequest('pptx_engine', 'render', answer)
    ).rejects.toThrow('no such slide');
    expect(await rowOf('pptx_engine')).toMatchObject({
      calls: 1,
      errors: 1,
      lastError: 'Error',
    });
  });

  it('reports a synchronous call and returns its result', async () => {
    expect(wasm.timeWasmCall('natural_time', 'read', () => 'friday')).toBe(
      'friday'
    );
    expect(await rowOf('natural_time')).toMatchObject({ calls: 1, errors: 0 });
  });

  it('reports nothing while devtools is off', async () => {
    registry.setDevtoolsActive(false);
    const answer = Promise.resolve('outline');

    expect(wasm.timeWasmRequest('docx_engine', 'outline', answer)).toBe(answer);
    wasm.wasmEngineLoading('docx_engine');
    registry.setDevtoolsActive(true);
    expect(await rowOf('docx_engine')).toMatchObject({
      status: 'not loaded',
      calls: 0,
    });
  });
});
