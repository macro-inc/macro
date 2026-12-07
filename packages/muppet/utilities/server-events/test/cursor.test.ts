import { describe, expect, test } from 'bun:test';
import {
  type CursorEffect,
  type CursorInput,
  type CursorState,
  readAfter,
  type ServerEvent,
  startAt,
  step,
} from '../cursor.ts';

const at = '2026-12-06T10:00:00Z';
const event = (seq: number): ServerEvent => ({
  id: `e${seq}`,
  seq,
  occurredAt: at,
});
const receipt = (seq: number) => ({ seq, id: `e${seq}`, occurredAt: at });

const state = (
  fields: Partial<CursorState<ServerEvent>>
): CursorState<ServerEvent> => ({ ...startAt(undefined), ...fields });

const cases: readonly {
  readonly name: string;
  readonly before: CursorState<ServerEvent>;
  readonly input: CursorInput<ServerEvent>;
  readonly after: CursorState<ServerEvent>;
  readonly effects: readonly CursorEffect<ServerEvent>[];
}[] = [
  {
    name: 'a first pull delivers the page in seq order',
    before: state({}),
    input: { kind: 'pulled', events: [event(3), event(1)] },
    after: state({ inFlight: [event(1), event(3)] }),
    effects: [{ kind: 'deliver', events: [event(1), event(3)] }],
  },
  {
    name: 'a pull drops what is at or before the cursor',
    before: state({ cursor: receipt(2), acked: 2 }),
    input: { kind: 'pulled', events: [event(1), event(2), event(4)] },
    after: state({ cursor: receipt(2), acked: 2, inFlight: [event(4)] }),
    effects: [{ kind: 'deliver', events: [event(4)] }],
  },
  {
    name: 'a pull drops what is already in flight',
    before: state({ inFlight: [event(1), event(2)] }),
    input: { kind: 'pulled', events: [event(2), event(3)] },
    after: state({ inFlight: [event(1), event(2), event(3)] }),
    effects: [{ kind: 'deliver', events: [event(3)] }],
  },
  {
    name: 'an empty pull after a restart acks the cursor from disk',
    before: state({ cursor: receipt(5) }),
    input: { kind: 'pulled', events: [] },
    after: state({ cursor: receipt(5), acking: 5 }),
    effects: [{ kind: 'ack', receipt: receipt(5) }],
  },
  {
    name: 'settling the head writes the cursor, then acks it',
    before: state({ inFlight: [event(1), event(2)] }),
    input: { kind: 'settled', id: 'e1' },
    after: state({ cursor: receipt(1), inFlight: [event(2)], acking: 1 }),
    effects: [
      { kind: 'writeCursor', receipt: receipt(1) },
      { kind: 'ack', receipt: receipt(1) },
    ],
  },
  {
    name: 'while an ack waits, a settle only writes the cursor',
    before: state({ cursor: receipt(1), inFlight: [event(2)], acking: 1 }),
    input: { kind: 'settled', id: 'e2' },
    after: state({ cursor: receipt(2), acking: 1 }),
    effects: [{ kind: 'writeCursor', receipt: receipt(2) }],
  },
  {
    name: 'an answered ack sends the newest receipt that waited',
    before: state({ cursor: receipt(3), acking: 1 }),
    input: { kind: 'acked', seq: 1 },
    after: state({ cursor: receipt(3), acked: 1, acking: 3 }),
    effects: [{ kind: 'ack', receipt: receipt(3) }],
  },
  {
    name: 'an answered ack that caught up sends nothing',
    before: state({ cursor: receipt(3), acking: 3 }),
    input: { kind: 'acked', seq: 3 },
    after: state({ cursor: receipt(3), acked: 3 }),
    effects: [],
  },
  {
    name: 'a failed ack waits for the next step',
    before: state({ cursor: receipt(3), acking: 3 }),
    input: { kind: 'ackFailed' },
    after: state({ cursor: receipt(3) }),
    effects: [],
  },
  {
    name: 'the next pull sends a failed ack again',
    before: state({ cursor: receipt(3), acked: 1 }),
    input: { kind: 'pulled', events: [event(4)] },
    after: state({
      cursor: receipt(3),
      acked: 1,
      acking: 3,
      inFlight: [event(4)],
    }),
    effects: [
      { kind: 'ack', receipt: receipt(3) },
      { kind: 'deliver', events: [event(4)] },
    ],
  },
];

describe('step', () => {
  for (const { name, before, input, after, effects } of cases)
    test(name, () => {
      expect(step(before, input)).toEqual({ state: after, effects });
    });

  test('settling anything but the event being handled throws', () => {
    expect(() =>
      step(state({ inFlight: [event(1), event(2)] }), {
        kind: 'settled',
        id: 'e2',
      })
    ).toThrow('event e2 settled out of order: e1 was being handled');
    expect(() => step(state({}), { kind: 'settled', id: 'e1' })).toThrow(
      'nothing was being handled'
    );
  });
});

test('a read starts after the last event known, or the server ack on a first run', () => {
  expect(readAfter(state({}))).toBeUndefined();
  expect(readAfter(state({ cursor: receipt(4) }))).toBe(4);
  expect(readAfter(state({ cursor: receipt(4), inFlight: [event(6)] }))).toBe(
    6
  );
});
