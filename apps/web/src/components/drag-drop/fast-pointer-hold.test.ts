import { simulate } from '@macro-inc/machine';
import { describe, expect, it } from 'vitest';
import {
  FAST_POINTER_START,
  type FastPointerEvent,
  fastPointerHold,
  HOLD_MS,
  rowsPerSecond,
} from './fast-pointer-hold';

/** A row's height, in pixels. */
const ROW = 40;

const moveTo = (at: number, y: number, rowHeight = ROW): FastPointerEvent => ({
  t: 'moved',
  sample: { at, y },
  rowHeight,
});

/** One move a row, `msPerRow` apart. */
const rowByRow = (count: number, msPerRow: number) =>
  Array.from({ length: count }, (_, index) =>
    moveTo(index * msPerRow, index * ROW)
  );

const phases = (events: FastPointerEvent[]) =>
  simulate(fastPointerHold, FAST_POINTER_START, events).steps.map((step) =>
    step.result === 'ignored' ? 'ignored' : step.result.state.t
  );

describe('rowsPerSecond', () => {
  it('is the rows crossed over the time between the oldest and newest sample', () => {
    expect(
      rowsPerSecond(
        [
          { at: 100, y: 80 },
          { at: 150, y: 180 },
        ],
        ROW
      )
    ).toBe(50);
  });

  it('counts a move up as fast as a move down', () => {
    expect(
      rowsPerSecond(
        [
          { at: 0, y: 240 },
          { at: 100, y: 40 },
        ],
        ROW
      )
    ).toBe(50);
  });

  it('counts the way back when the pointer turns around', () => {
    expect(
      rowsPerSecond(
        [
          { at: 0, y: 120 },
          { at: 50, y: 200 },
          { at: 100, y: 120 },
        ],
        ROW
      )
    ).toBe(40);
  });

  it('is 0 with one sample', () => {
    expect(rowsPerSecond([{ at: 10, y: 120 }], ROW)).toBe(0);
  });
});

describe('fastPointerHold', () => {
  it('follows a slow drag on every move', () => {
    expect(phases(rowByRow(8, 250))).toEqual(Array(8).fill('following'));
  });

  it('follows a normal drag of one row every 80 ms on every move', () => {
    expect(phases(rowByRow(8, 80))).toEqual(Array(8).fill('following'));
  });

  it('holds from the second move of a flick of one row every 16 ms', () => {
    expect(phases(rowByRow(6, 16))).toEqual([
      'following',
      ...Array(5).fill('holding'),
    ]);
  });

  it('holds until HOLD_MS after the last fast move', () => {
    const { state } = simulate(
      fastPointerHold,
      FAST_POINTER_START,
      rowByRow(6, 16)
    );
    expect(state).toMatchObject({ t: 'holding', until: 5 * 16 + HOLD_MS });
  });

  it('keeps holding while a fast pointer turns around', () => {
    const turn = [5, 6, 7, 6, 5, 4].map((row, index) =>
      moveTo(index * 25, row * ROW)
    );
    expect(phases(turn)).toEqual(['following', ...Array(5).fill('holding')]);
  });

  it('ends the hold at once on a slow move', () => {
    const flick = rowByRow(6, 16);
    // The pointer slows: no row crossed in the next 100 ms.
    const slowed = simulate(fastPointerHold, FAST_POINTER_START, [
      ...flick,
      moveTo(5 * 16 + 100, 208),
    ]);
    expect(slowed.state.t).toBe('following');
  });

  it('follows again when the hold time is up', () => {
    const { state } = simulate(fastPointerHold, FAST_POINTER_START, [
      ...rowByRow(6, 16),
      { t: 'hold-ended' },
    ]);
    expect(state.t).toBe('following');
  });

  it('does not count a move after a rest as fast', () => {
    expect(phases([moveTo(0, 0), moveTo(1000, 40)])).toEqual([
      'following',
      'following',
    ]);
  });

  it('does not take a slow move onto a row of another height as fast', () => {
    expect(
      phases([moveTo(0, 800, 40), moveTo(20, 804, 60), moveTo(40, 808, 40)])
    ).toEqual(Array(3).fill('following'));
  });

  it('starts a new drag with no speed from the last one', () => {
    const { state } = simulate(fastPointerHold, FAST_POINTER_START, [
      ...rowByRow(6, 16),
      { t: 'reset' },
      moveTo(5 * 16 + 1, 0),
    ]);
    expect(state.t).toBe('following');
  });

  it('ignores hold-ended while it follows', () => {
    expect(phases([{ t: 'hold-ended' }])).toEqual(['ignored']);
  });
});
