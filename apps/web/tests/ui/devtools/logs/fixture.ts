import type { DevtoolsEvent, Json, Level } from '../../../../src/lib/devtools';
import type { DevtoolsFixture } from '../fake-client';

let seq = 0;

/** An event of the `logs` source, in the shape the console tap reports. */
export function logEvent(
  name: string,
  level: Level,
  data: Json
): DevtoolsEvent {
  seq += 1;
  return {
    seq,
    at: 1_700_000_000_000 + seq,
    source: 'logs',
    level,
    name,
    data,
  };
}

/** The `logs` source of a page that logged one event of each kind. */
export default {
  id: 'logs',
  title: 'Logs',
  events: [
    logEvent('console', 'info', { args: ['App Version', '1.2.3'] }),
    logEvent('console', 'debug', { args: ['cache hit', { key: 'k1', ms: 4 }] }),
    logEvent('telemetry', 'warn', {
      message: 'the sync is slow',
      attributes: { ms: 5200 },
    }),
    logEvent('uncaught', 'error', {
      message: 'Unhandled rejection: Error: the request failed',
      error: { name: 'Error', message: 'the request failed', stack: 'Error' },
    }),
  ],
  actions: {
    // The fake client keeps its own copy of the events, so the spec reads
    // this mark to see that the tab asked the source to clear.
    clear: () => {
      document.documentElement.dataset.logsCleared = 'true';
      return null;
    },
  },
} satisfies DevtoolsFixture;
