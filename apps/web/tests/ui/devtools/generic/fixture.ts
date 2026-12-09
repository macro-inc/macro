import type { DevtoolsEvent, Level } from '../../../../src/lib/devtools';
import type { DevtoolsFixture } from '../fake-client';

export const SOURCE = 'generic-fixture';
export const BUFFERED = 5000;

const LEVELS: Level[] = ['debug', 'info', 'warn', 'error'];

/** Event `seq` of the fixture: its level and name follow from the number. */
export function fixtureEvent(seq: number): DevtoolsEvent {
  return {
    seq,
    at: 1_700_000_000_000 + seq,
    source: SOURCE,
    level: LEVELS[seq % LEVELS.length],
    name: `event-${seq}`,
    data: { ms: seq, key: `key-${seq}` },
  };
}

/** A source with no tab definition, a full buffer and two actions. */
export default {
  id: SOURCE,
  title: 'Generic fixture',
  snapshot: { entries: 3, nested: { open: true } },
  events: Array.from({ length: BUFFERED }, (_, index) =>
    fixtureEvent(index + 1)
  ),
  actions: {
    echo: (args) => args,
    fail: () => {
      throw new Error('the action failed');
    },
  },
} satisfies DevtoolsFixture;
