import { expect, test } from 'bun:test';
import {
  atBoot,
  type BroadcastState,
  type Delivery,
  decide,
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

test('a notice during a stop is kept, then woken on the resume, in order', () => {
  const ran = run([
    delivery(1, 'stop'),
    delivery(2, 'notice', 'first'),
    delivery(3, 'notice', 'second'),
  ]);
  expect(ran.outcomes).toEqual(['stopped', 'kept', 'kept']);
  expect(ran.woken).toEqual([]);
  expect(ran.state.stopped).toBe(true);
  expect(ran.state.pending.map(({ text }) => text)).toEqual([
    'first',
    'second',
  ]);
  const resumed = decide(ran.state, delivery(4, 'resume'));
  expect(resumed.outcome).toBe('resumed');
  expect(resumed.wake.map(({ text }) => text)).toEqual(['first', 'second']);
  expect(resumed.state.stopped).toBe(false);
  expect(resumed.state.pending).toBe(ran.state.pending);
  expect(atBoot(ran.state)).toEqual([]);
});

test('a replayed old stop after a newer resume is ignored', () => {
  const ran = run([delivery(5, 'stop'), delivery(6, 'resume')]);
  const replayed = decide(ran.state, delivery(5, 'stop'));
  expect(replayed.outcome).toBe('replayed');
  expect(replayed.state).toBe(ran.state);
  expect(replayed.state.stopped).toBe(false);
});

test('a duplicate is handled once', () => {
  const ran = run([
    delivery(1, 'notice', 'once'),
    delivery(1, 'notice', 'once'),
    delivery(2, 'stop'),
    delivery(2, 'stop'),
  ]);
  expect(ran.outcomes).toEqual(['woken', 'replayed', 'stopped', 'replayed']);
  expect(ran.woken).toEqual([1]);
  expect(ran.state.lastSeq).toBe(2);
  expect(ran.state.stopped).toBe(true);
  expect(ran.state.pending.map(({ seq }) => seq)).toEqual([1]);
});

test('a stop with no wake running, and a resume with nothing stopped, only move the fence', () => {
  expect(decide(initialState, delivery(3, 'stop')).state).toEqual({
    lastSeq: 3,
    stopped: true,
    pending: [],
  });
  expect(decide(initialState, delivery(4, 'resume'))).toEqual({
    state: { lastSeq: 4, stopped: false, pending: [] },
    wake: [],
    outcome: 'resumed',
  });
});
