import { describe, expect, it } from 'vitest';
import {
  croppedImageStyle,
  FULL_CROP,
  gripScale,
  imagePlacement,
  MAX_IMAGE_SCALE,
  MIN_CROP_SIZE,
  MIN_IMAGE_WIDTH,
  moveCrop,
  presetScale,
  resizeCrop,
  settledCrop,
} from './imageLayout';

describe('imagePlacement', () => {
  it('keeps a list item image at the item text whatever is stored', () => {
    expect(
      imagePlacement({ align: 'right', constrained: false, inListItem: true })
    ).toBe('left');
  });

  it('uses the stored alignment', () => {
    expect(
      imagePlacement({ align: 'right', constrained: true, inListItem: false })
    ).toBe('right');
  });

  it('centers by default and keeps constrained images left', () => {
    expect(
      imagePlacement({
        align: undefined,
        constrained: false,
        inListItem: false,
      })
    ).toBe('center');
    expect(
      imagePlacement({ align: undefined, constrained: true, inListItem: false })
    ).toBe('left');
  });
});

describe('presetScale', () => {
  it('fits the cropped width to a fraction of the column', () => {
    expect(
      presetScale({ columnWidth: 800, croppedWidth: 400, fraction: 0.5 })
    ).toBe(1);
    expect(
      presetScale({ columnWidth: 800, croppedWidth: 400, fraction: 1 })
    ).toBe(2);
  });

  it('caps the scale and gives up without a size', () => {
    expect(
      presetScale({ columnWidth: 100_000, croppedWidth: 10, fraction: 1 })
    ).toBe(MAX_IMAGE_SCALE);
    expect(
      presetScale({ columnWidth: 0, croppedWidth: 400, fraction: 1 })
    ).toBeUndefined();
  });
});

describe('gripScale', () => {
  const base = { startWidth: 400, columnWidth: 800, croppedWidth: 400 };

  it('grows a left aligned image by the drag on its right corner', () => {
    expect(
      gripScale({ ...base, dx: 100, corner: 'right', placement: 'left' })
    ).toBe(1.25);
  });

  it('grows a centered image on both sides', () => {
    expect(
      gripScale({ ...base, dx: -50, corner: 'left', placement: 'center' })
    ).toBe(1.25);
  });

  it('stays between the minimum width and the column', () => {
    expect(
      gripScale({ ...base, dx: 2000, corner: 'right', placement: 'left' })
    ).toBe(2);
    expect(
      gripScale({ ...base, dx: -2000, corner: 'right', placement: 'left' })
    ).toBe(MIN_IMAGE_WIDTH / 400);
  });
});

describe('croppedImageStyle', () => {
  it('places the full picture so only the crop shows', () => {
    expect(
      croppedImageStyle({ x: 0.25, y: 0.5, width: 0.5, height: 0.25 })
    ).toEqual({ width: '200%', height: '400%', left: '-50%', top: '-200%' });
  });
});

describe('moveCrop', () => {
  it('keeps the crop inside the image', () => {
    const crop = { x: 0.1, y: 0.1, width: 0.5, height: 0.5 };
    expect(moveCrop(crop, 1, -1)).toEqual({ ...crop, x: 0.5, y: 0 });
  });
});

describe('resizeCrop', () => {
  it('moves only the dragged sides', () => {
    expect(resizeCrop(FULL_CROP, 'nw', 0.25, 0.5)).toEqual({
      x: 0.25,
      y: 0.5,
      width: 0.75,
      height: 0.5,
    });
    expect(resizeCrop(FULL_CROP, 'e', -0.5, 0.3)).toEqual({
      x: 0,
      y: 0,
      width: 0.5,
      height: 1,
    });
  });

  it('never makes a side smaller than the minimum', () => {
    const crop = resizeCrop(FULL_CROP, 'se', -2, -2);
    expect(crop.width).toBeCloseTo(MIN_CROP_SIZE);
    expect(crop.height).toBeCloseTo(MIN_CROP_SIZE);
  });
});

describe('settledCrop', () => {
  it('rounds away float noise from key steps', () => {
    expect(
      settledCrop({ x: 0, y: 0.1, width: 0.7999999999999998, height: 0.9 })
    ).toEqual({ x: 0, y: 0.1, width: 0.8, height: 0.9 });
  });

  it('drops a crop that covers the whole image', () => {
    expect(settledCrop({ ...FULL_CROP, width: 0.99999 })).toBeUndefined();
  });
});
