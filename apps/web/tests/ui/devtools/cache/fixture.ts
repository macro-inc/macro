import type { DevtoolsEvent, Json } from '../../../../src/lib/devtools';
import type { DevtoolsFixture } from '../fake-client';

const SOURCE = 'cache';

/** A `call` event as the cache host wrapper reports it. */
export function callEvent(
  seq: number,
  data: { [key: string]: Json }
): DevtoolsEvent {
  return {
    seq,
    at: 1_700_000_000_000 + seq,
    source: SOURCE,
    level: data.ok === false ? 'error' : 'info',
    name: 'call',
    data,
  };
}

const snapshot = {
  backend: 'worker',
  ready: true,
  disabled: false,
  paused: false,
  clientId: 'client-1',
  revision: '42',
  storageGeneration: 'generation-1',
  queue: [
    {
      transactionId: 'transaction-7',
      operationName: 'RenameDocument',
      superseded: false,
      enqueuedAtMs: 1_700_000_000_000,
      leaseExpiresAtMs: null,
    },
  ],
  sync: { run: 3, mode: 'streamed' },
};

/** A browser cache host with one queued mutation and two recorded calls. */
const fixture: DevtoolsFixture = {
  id: SOURCE,
  title: 'Cache',
  snapshot,
  events: [
    callEvent(1, {
      method: 'readQuery',
      operation: 'Inbox',
      ms: 1.5,
      ok: true,
    }),
    callEvent(2, { method: 'invalidate', count: 2, ms: 0.4, ok: true }),
  ],
  actions: {
    // Answers with what it was asked, so a spec sees the arguments.
    inspectQuery: (args) => args,
    inspectQueryVariants: () => [{ variables: { first: 20 } }],
    clear() {
      fixture.snapshot = { ...snapshot, revision: '0', queue: [] };
      return '0';
    },
  },
};

export default fixture;
