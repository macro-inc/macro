import type { DevtoolsEvent, Json } from '../../../../src/lib/devtools';
import { createWasmFold, WASM_SOURCE } from '../../../../src/lib/devtools/wasm';
import type { DevtoolsFixture } from '../fake-client';

let lastSeq = 0;

/** The next event of the fixture, one millisecond after the last. */
export function wasmEvent(name: string, data: Json): DevtoolsEvent {
  lastSeq += 1;
  const failed = name === 'failed' || (name === 'call' && !field(data, 'ok'));
  return {
    seq: lastSeq,
    at: 1_700_000_000_000 + lastSeq,
    source: WASM_SOURCE,
    level: failed ? 'error' : 'info',
    name,
    data,
  };
}

function field(data: Json, key: string): Json | undefined {
  return data !== null && typeof data === 'object' && !Array.isArray(data)
    ? data[key]
    : undefined;
}

const render = (ms: number) =>
  wasmEvent('call', { engine: 'pptx_engine', op: 'render', ms, ok: true });

const EVENTS = [
  wasmEvent('loading', { engine: 'natural_time' }),
  wasmEvent('ready', {
    engine: 'natural_time',
    ms: 31.5,
    thread: 'main',
    bytes: 212_480,
  }),
  wasmEvent('call', { engine: 'natural_time', op: 'read', ms: 0.2, ok: true }),
  wasmEvent('loading', { engine: 'pptx_engine' }),
  wasmEvent('ready', { engine: 'pptx_engine', ms: 640, thread: 'worker' }),
  wasmEvent('call', { engine: 'pptx_engine', op: 'open', ms: 640, ok: true }),
  render(12),
  render(18),
  wasmEvent('call', {
    engine: 'pptx_engine',
    op: 'render',
    ms: 90,
    ok: false,
    error: 'Error',
  }),
  wasmEvent('loading', { engine: 'docx_engine' }),
  wasmEvent('failed', { engine: 'docx_engine', error: 'worker died' }),
];

const fold = createWasmFold();
for (const event of EVENTS) fold.add(event);

/** The `wasm` source after a few loads and calls, as the app's fold shows them. */
export default {
  id: WASM_SOURCE,
  title: 'Engines',
  snapshot: fold.snapshot(),
  events: EVENTS,
} satisfies DevtoolsFixture;
