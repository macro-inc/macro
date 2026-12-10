import { describe, expect, it } from 'vitest';
import { placeInside } from './floating';

const VIEWPORT = { width: 1280, height: 800 };
const PILL = { width: 90, height: 28 };

describe('placeInside', () => {
  it('leaves a point that already fits where it is', () => {
    expect(placeInside({ x: 400, y: 300 }, PILL, VIEWPORT, 8)).toEqual({
      x: 400,
      y: 300,
    });
  });

  it('stops the box a gap short of the top left edges', () => {
    expect(placeInside({ x: -50, y: 3 }, PILL, VIEWPORT, 8)).toEqual({
      x: 8,
      y: 8,
    });
  });

  it('stops the far side of the box a gap short of the bottom right edges', () => {
    expect(placeInside({ x: 5000, y: 5000 }, PILL, VIEWPORT, 8)).toEqual({
      x: 1280 - 90 - 8,
      y: 800 - 28 - 8,
    });
  });

  it('moves a point back inside a viewport that shrank', () => {
    const placed = placeInside({ x: 1100, y: 700 }, PILL, VIEWPORT, 8);
    expect(placed).toEqual({ x: 1100, y: 700 });

    expect(placeInside(placed, PILL, { width: 600, height: 400 }, 8)).toEqual({
      x: 600 - 90 - 8,
      y: 400 - 28 - 8,
    });
  });

  it('lets the box touch the edges with no gap', () => {
    const window = { width: 720, height: 420 };
    expect(placeInside({ x: -1, y: 9999 }, window, VIEWPORT)).toEqual({
      x: 0,
      y: 800 - 420,
    });
  });

  it('keeps the top left corner in view when the box cannot fit', () => {
    expect(
      placeInside({ x: 40, y: 40 }, PILL, { width: 60, height: 20 }, 8)
    ).toEqual({ x: 8, y: 8 });
  });
});
