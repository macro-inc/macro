// Take-overs as events: what the harness's files say, against what the agent already handled.
import { describe, expect, test } from 'bun:test';
import {
  type Ack,
  ackOf,
  advisedDrive,
  type DriveRecord,
  nextEvent,
  type Observed,
} from '../control.ts';

const now = '2026-12-01T12:00:09Z';
const record: DriveRecord = {
  driveId: 'd1',
  driver: { name: 'Alex Rivera' },
  takenAt: '2026-12-01T12:00:00Z',
};
const observed = (
  advisory: string | undefined,
  drive?: DriveRecord
): Observed => ({
  advisory,
  drive,
  now,
});

describe('advisedDrive', () => {
  test('reads the drive from the advisory, and none from older harnesses or nobody', () => {
    expect(advisedDrive('human:d1:1796140800000\n')).toEqual({
      driving: true,
      driveId: 'd1',
    });
    expect(advisedDrive('human')).toEqual({
      driving: true,
      driveId: undefined,
    });
    expect(advisedDrive(undefined)).toEqual({ driving: false });
    expect(advisedDrive('humane')).toEqual({ driving: false });
  });
});

describe('nextEvent', () => {
  test('a take-over, once, with who took it and when', () => {
    const taken = nextEvent(observed('human:d1:1', record), undefined);
    expect(taken).toEqual({
      kind: 'controlTaken',
      driveId: 'd1',
      driver: { name: 'Alex Rivera' },
      at: '2026-12-01T12:00:00Z',
    });
    if (taken === undefined) throw new Error('no event');
    expect(nextEvent(observed('human:d1:1', record), ackOf(taken))).toBe(
      undefined
    );
  });

  test('the hand-back, with its note and time, after the take-over it ends', () => {
    const handedBack = {
      ...record,
      returnedAt: '2026-12-01T12:05:00Z',
      note: 'Signed you in to the bank; carry on.',
    };
    const ack: Ack = { driveId: 'd1', phase: 'taken' };
    expect(nextEvent(observed(undefined, handedBack), ack)).toEqual({
      kind: 'controlReturned',
      driveId: 'd1',
      driver: { name: 'Alex Rivera' },
      note: 'Signed you in to the bank; carry on.',
      at: '2026-12-01T12:05:00Z',
    });
    expect(
      nextEvent(observed(undefined, handedBack), {
        driveId: 'd1',
        phase: 'returned',
      })
    ).toBe(undefined);
  });

  test('nothing when nobody drives and nothing is owed', () => {
    expect(nextEvent(observed(undefined), undefined)).toBe(undefined);
    expect(
      nextEvent(observed(undefined, record), {
        driveId: 'd1',
        phase: 'returned',
      })
    ).toBe(undefined);
  });

  test('a drive that ended unseen is handed back before the next is taken', () => {
    const second = {
      ...record,
      driveId: 'd2',
      takenAt: '2026-12-01T12:08:00Z',
    };
    const ack: Ack = { driveId: 'd1', phase: 'taken' };
    const returned = nextEvent(observed('human:d2:2', second), ack);
    expect(returned).toEqual({
      kind: 'controlReturned',
      driveId: 'd1',
      driver: { name: null },
      at: now,
    });
    if (returned === undefined) throw new Error('no event');
    expect(nextEvent(observed('human:d2:2', second), ackOf(returned))).toEqual({
      kind: 'controlTaken',
      driveId: 'd2',
      driver: { name: 'Alex Rivera' },
      at: '2026-12-01T12:08:00Z',
    });
  });

  test("an older harness's bare advisory is still a take-over, named by the record if it has one", () => {
    expect(nextEvent(observed('human', record), undefined)).toMatchObject({
      kind: 'controlTaken',
      driveId: 'd1',
    });
    expect(nextEvent(observed('human'), undefined)).toMatchObject({
      kind: 'controlTaken',
      driveId: 'unknown',
      driver: { name: null },
      at: now,
    });
  });
});
