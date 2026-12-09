import {
  createLocalClient,
  type DevtoolsEvent,
  registerDevtoolsSource,
} from '@app/lib/devtools';
import { createWasmFold, WASM_SOURCE } from '@app/lib/devtools/wasm';

/** A deck's renders alone can fill the default 500 within a minute. */
const BUFFERED_EVENTS = 2000;

/**
 * Registers the `wasm` source. The engines report their own events
 * (`@app/lib/devtools/wasm`); the snapshot is one row per engine, folded from
 * those events as they arrive.
 */
export default function install(): () => void {
  const client = createLocalClient();
  const fold = createWasmFold();
  /** New events wait here until the buffered ones are folded, to keep the order. */
  let waiting: DevtoolsEvent[] | undefined = [];

  const unsubscribe = client.subscribe(WASM_SOURCE, (event) => {
    if (waiting) waiting.push(event);
    else fold.add(event);
  });

  // An engine can report before this runs: devtools records from startup
  // when it was left on.
  const foldBuffered = async () => {
    const buffered = await client.events(WASM_SOURCE);
    const last = buffered.at(-1)?.seq ?? Number.NEGATIVE_INFINITY;
    for (const event of buffered) fold.add(event);
    for (const event of waiting ?? []) if (event.seq > last) fold.add(event);
    waiting = undefined;
  };
  const folded = foldBuffered();

  const unregister = registerDevtoolsSource({
    id: WASM_SOURCE,
    title: 'Engines',
    bufferSize: BUFFERED_EVENTS,
    snapshot: async () => {
      await folded;
      return fold.snapshot();
    },
  });

  return () => {
    unsubscribe();
    unregister();
  };
}
