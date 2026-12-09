import { describe, expect, it } from 'vitest';
import {
  TEXT_BOX_HEIGHT,
  TEXT_BOX_WIDTH,
  textBoxFromDrag,
} from './text-box-tool';

const SLIDE = { w: 960, h: 540 };

describe('textBoxFromDrag', () => {
  it('places a default-width box at a click', () => {
    expect(
      textBoxFromDrag({ x: 100, y: 200 }, { x: 101, y: 201 }, SLIDE)
    ).toEqual({ x: 100, y: 200, w: TEXT_BOX_WIDTH, h: TEXT_BOX_HEIGHT });
  });

  it('takes its width from a drag, either way', () => {
    expect(
      textBoxFromDrag({ x: 500, y: 300 }, { x: 200, y: 260 }, SLIDE)
    ).toEqual({ x: 200, y: 260, w: 300, h: TEXT_BOX_HEIGHT });
  });

  it('keeps a click near the edge on the slide', () => {
    expect(
      textBoxFromDrag({ x: 900, y: 530 }, { x: 900, y: 530 }, SLIDE)
    ).toEqual({
      x: SLIDE.w - TEXT_BOX_WIDTH,
      y: SLIDE.h - TEXT_BOX_HEIGHT,
      w: TEXT_BOX_WIDTH,
      h: TEXT_BOX_HEIGHT,
    });
  });
});
