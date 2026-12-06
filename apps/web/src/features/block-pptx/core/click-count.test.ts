import { describe, expect, it } from 'vitest';
import {
  afterMove,
  MULTI_CLICK_MS,
  MULTI_CLICK_SLOP_PX,
  nextClick,
} from './click-count';

describe('click counting', () => {
  it('counts quick presses in one place as double and triple clicks', () => {
    const first = nextClick(null, { x: 10, y: 10, time: 0, button: 0 });
    const second = nextClick(first, { x: 11, y: 10, time: 200, button: 0 });
    const third = nextClick(second, { x: 11, y: 11, time: 400, button: 0 });
    const fourth = nextClick(third, { x: 11, y: 11, time: 600, button: 0 });
    expect([first, second, third, fourth].map((c) => c.count)).toEqual([
      1, 2, 3, 1,
    ]);
  });

  it('starts over after a pause, a move, or another button', () => {
    const first = nextClick(null, { x: 10, y: 10, time: 0, button: 0 });
    expect(
      nextClick(first, { x: 10, y: 10, time: MULTI_CLICK_MS + 1, button: 0 })
        .count
    ).toBe(1);
    expect(
      nextClick(first, {
        x: 10 + MULTI_CLICK_SLOP_PX + 1,
        y: 10,
        time: 100,
        button: 0,
      }).count
    ).toBe(1);
    expect(nextClick(first, { x: 10, y: 10, time: 100, button: 2 }).count).toBe(
      1
    );
  });
});

describe('dragging', () => {
  it('ends a run once the pressed pointer moves away', () => {
    const run = nextClick(null, { x: 10, y: 10, time: 0, button: 0 });
    expect(afterMove(run, { x: 12, y: 10 })).toBe(run);
    const dragged = afterMove(run, { x: 40, y: 10 });
    expect(dragged).toBeNull();
    expect(
      nextClick(dragged, { x: 10, y: 10, time: 100, button: 0 }).count
    ).toBe(1);
  });
});
