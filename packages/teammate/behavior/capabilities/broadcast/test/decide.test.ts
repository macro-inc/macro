import { expect, test } from 'bun:test';
import {
  atBoot,
  type BroadcastState,
  type Delivery,
  decide,
  follow,
  initialState,
  read,
} from '../broadcast.ts';

const delivery = (
  seq: number,
  kind: Delivery['kind'],
  text = ''
): Delivery => ({
  id: `0190e3b0-0000-7000-8000-00000000000${seq}`,
  seq,
  kind,
  text,
  sentAt: '2026-12-01T10:00:00Z',
});

/** Each delivery decided in turn: the outcomes, what was woken, and the end state. */
const run = (deliveries: readonly Delivery[], from = initialState) =>
  deliveries.reduce(
    (
      { state, outcomes, woken },
      next
    ): {
      state: BroadcastState;
      outcomes: string[];
      woken: number[];
    } => {
      const decided = decide(state, next);
      return {
        state: decided.state,
        outcomes: [...outcomes, decided.outcome],
        woken: [...woken, ...decided.wake.map(({ seq }) => seq)],
      };
    },
    { state: from, outcomes: [], woken: [] }
  );

test('a notice is woken at once, moves the fence, and stays pending until its wake has run', () => {
  const ran = run([delivery(1, 'notice', 'Read the incident doc now.')]);
  expect(ran.outcomes).toEqual(['woken']);
  expect(ran.woken).toEqual([1]);
  expect(ran.state.lastSeq).toBe(1);
  expect(ran.state.pending.map(({ seq }) => seq)).toEqual([1]);
  expect(atBoot(ran.state).map(({ seq }) => seq)).toEqual([1]);
  const done = read(ran.state, '0190e3b0-0000-7000-8000-000000000001');
  expect(done).toEqual({ lastSeq: 1, stopped: false, pending: [] });
  expect(read(done, '0190e3b0-0000-7000-8000-000000000001')).toBe(done);
});

test('stopped follows the standing, not the deliveries: a stop or resume delivered is only acknowledged', () => {
  const ran = run([delivery(5, 'stop'), delivery(6, 'resume')]);
  expect(ran.outcomes).toEqual(['standing', 'standing']);
  expect(ran.state).toBe(initialState);
  // An older stop that still stands at the harness stops the teammate.
  const stopped = follow(initialState, { kind: 'stop', seq: 3 });
  expect(stopped.outcome).toBe('stopped');
  expect(stopped.state.stopped).toBe(true);
  expect(follow(stopped.state, { kind: 'stop', seq: 3 }).outcome).toBe(
    'unchanged'
  );
  // A stop that no longer matches reads as no standing: the teammate works again.
  expect(follow(stopped.state, null).state.stopped).toBe(false);
  expect(follow(initialState, null).outcome).toBe('unchanged');
});

test('a notice during a stop is kept, then woken on the resume, in order', () => {
  const { state: stopped } = follow(initialState, { kind: 'stop', seq: 1 });
  const ran = run(
    [delivery(2, 'notice', 'first'), delivery(3, 'notice', 'second')],
    stopped
  );
  expect(ran.outcomes).toEqual(['kept', 'kept']);
  expect(ran.woken).toEqual([]);
  expect(atBoot(ran.state)).toEqual([]);
  const resumed = follow(ran.state, { kind: 'resume', seq: 4 });
  expect(resumed.outcome).toBe('resumed');
  expect(resumed.wake.map(({ text }) => text)).toEqual(['first', 'second']);
  expect(resumed.state.stopped).toBe(false);
  expect(resumed.state.pending).toBe(ran.state.pending);
});

test('a duplicate notice is handled once', () => {
  const ran = run([
    delivery(1, 'notice', 'once'),
    delivery(1, 'notice', 'once'),
  ]);
  expect(ran.outcomes).toEqual(['woken', 'replayed']);
  expect(ran.woken).toEqual([1]);
  expect(ran.state.pending.map(({ seq }) => seq)).toEqual([1]);
});
