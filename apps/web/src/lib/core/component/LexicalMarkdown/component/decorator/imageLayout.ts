import type { ImageAlign, ImageCrop } from '@macro-inc/lexical-core';
import { match } from 'ts-pattern';

/** Scale bounds shared with the side resize bars of other media. */
export const MIN_IMAGE_SCALE = 0.1;
export const MAX_IMAGE_SCALE = 10;
/** Narrowest an image can be dragged to with a corner grip. */
export const MIN_IMAGE_WIDTH = 48;
/** Default width cap of an image inside a list item. */
export const LIST_ITEM_IMAGE_MAX_WIDTH = 480;
/** Smallest crop side, as a fraction of the image. */
export const MIN_CROP_SIZE = 0.05;

export type ImagePlacement = 'left' | 'center' | 'right';

/**
 * Where an image sits in its column. A list item image always sits at the
 * item's text. Without a stored alignment an image is centered, except one
 * with constrained dimensions (an email image), which keeps to the left.
 */
export function imagePlacement(params: {
  align: ImageAlign | undefined;
  constrained: boolean;
  inListItem: boolean;
}): ImagePlacement {
  if (params.inListItem) return 'left';
  if (params.align) return params.align;
  return params.constrained ? 'left' : 'center';
}

/** The whole image, as a crop. */
export const FULL_CROP: ImageCrop = { x: 0, y: 0, width: 1, height: 1 };

const clamp = (value: number, min: number, max: number) =>
  Math.min(Math.max(value, min), max);

export function clampScale(scale: number) {
  return clamp(scale, MIN_IMAGE_SCALE, MAX_IMAGE_SCALE);
}

/**
 * The scale that shows an image `fraction` of the column wide. `croppedWidth`
 * is the natural width of the visible (cropped) part.
 */
export function presetScale(params: {
  columnWidth: number;
  croppedWidth: number;
  fraction: number;
}): number | undefined {
  if (params.columnWidth <= 0 || params.croppedWidth <= 0) return undefined;
  return clampScale(
    (params.columnWidth * params.fraction) / params.croppedWidth
  );
}

/**
 * The scale after dragging a corner grip `dx` pixels. A centered image grows
 * on both sides, so it widens by twice the drag.
 */
export function gripScale(params: {
  startWidth: number;
  dx: number;
  corner: 'left' | 'right';
  placement: ImagePlacement;
  columnWidth: number;
  croppedWidth: number;
}): number | undefined {
  if (params.croppedWidth <= 0) return undefined;
  const outward = params.corner === 'right' ? params.dx : -params.dx;
  const factor = params.placement === 'center' ? 2 : 1;
  const maxWidth = Math.max(params.columnWidth, MIN_IMAGE_WIDTH);
  const width = clamp(
    params.startWidth + outward * factor,
    MIN_IMAGE_WIDTH,
    maxWidth
  );
  return clampScale(width / params.croppedWidth);
}

/**
 * Inline position of the full picture inside a box showing only `crop`, in
 * percentages of that box.
 */
export function croppedImageStyle(crop: ImageCrop) {
  return {
    width: `${100 / crop.width}%`,
    height: `${100 / crop.height}%`,
    left: `${(-crop.x / crop.width) * 100}%`,
    top: `${(-crop.y / crop.height) * 100}%`,
  };
}

/** A crop handle: an edge or a corner, by the sides it moves. */
export type CropHandle = 'n' | 's' | 'e' | 'w' | 'ne' | 'nw' | 'se' | 'sw';

export const CROP_HANDLES: CropHandle[] = [
  'nw',
  'n',
  'ne',
  'e',
  'se',
  's',
  'sw',
  'w',
];

/** Decimal places a saved crop keeps. */
const CROP_PRECISION = 10_000;

/**
 * The crop to save: rounded so drags and key steps don't store float noise,
 * and none when it covers the whole image.
 */
export function settledCrop(crop: ImageCrop): ImageCrop | undefined {
  const round = (value: number) =>
    Math.round(value * CROP_PRECISION) / CROP_PRECISION;
  const rounded = {
    x: round(crop.x),
    y: round(crop.y),
    width: round(crop.width),
    height: round(crop.height),
  };
  const isFull =
    rounded.x === 0 &&
    rounded.y === 0 &&
    rounded.width === 1 &&
    rounded.height === 1;
  return isFull ? undefined : rounded;
}

/** Moves the whole crop by a fraction of the image, kept inside it. */
export function moveCrop(crop: ImageCrop, dx: number, dy: number): ImageCrop {
  return {
    ...crop,
    x: clamp(crop.x + dx, 0, 1 - crop.width),
    y: clamp(crop.y + dy, 0, 1 - crop.height),
  };
}

/**
 * Drags one handle of a crop by a fraction of the image. The opposite sides
 * stay put, and no side gets smaller than `MIN_CROP_SIZE`.
 */
export function resizeCrop(
  crop: ImageCrop,
  handle: CropHandle,
  dx: number,
  dy: number
): ImageCrop {
  let left = crop.x;
  let top = crop.y;
  let right = crop.x + crop.width;
  let bottom = crop.y + crop.height;
  if (handle.includes('w')) left = clamp(left + dx, 0, right - MIN_CROP_SIZE);
  if (handle.includes('e')) right = clamp(right + dx, left + MIN_CROP_SIZE, 1);
  if (handle.includes('n')) top = clamp(top + dy, 0, bottom - MIN_CROP_SIZE);
  if (handle.includes('s')) bottom = clamp(bottom + dy, top + MIN_CROP_SIZE, 1);
  return { x: left, y: top, width: right - left, height: bottom - top };
}

/** A crop handle's side, in px, and how far inside the image it stays. */
const HANDLE_SIZE = 10;
const HANDLE_INSET = 4;

/**
 * Where a handle's box starts on one axis of the crop rectangle, as CSS:
 * centered on its edge, but never closer than `HANDLE_INSET` to the image's
 * edge, because the image clips everything outside it, rounded corners
 * included. `start` and `size` are the crop's fractions on that axis.
 */
function handleOffset(
  side: 'start' | 'middle' | 'end',
  start: number,
  size: number
) {
  const half = HANDLE_SIZE / 2;
  return match(side)
    .with('start', () => {
      const imageStart = (-start / size) * 100;
      return `max(${-half}px, calc(${imageStart}% + ${HANDLE_INSET}px))`;
    })
    .with('middle', () => `calc(50% - ${half}px)`)
    .with('end', () => {
      const imageEnd = ((1 - start) / size) * 100;
      return `min(calc(100% - ${half}px), calc(${imageEnd}% - ${HANDLE_INSET + HANDLE_SIZE}px))`;
    })
    .exhaustive();
}

/** Where a handle sits on the crop rectangle, as CSS `left` and `top`. */
export function cropHandlePosition(handle: CropHandle, crop: ImageCrop) {
  const x = match(handle)
    .with('nw', 'w', 'sw', () => 'start' as const)
    .with('n', 's', () => 'middle' as const)
    .with('ne', 'e', 'se', () => 'end' as const)
    .exhaustive();
  const y = match(handle)
    .with('nw', 'n', 'ne', () => 'start' as const)
    .with('w', 'e', () => 'middle' as const)
    .with('sw', 's', 'se', () => 'end' as const)
    .exhaustive();
  return {
    left: handleOffset(x, crop.x, crop.width),
    top: handleOffset(y, crop.y, crop.height),
  };
}

export function cropHandleCursor(handle: CropHandle) {
  return match(handle)
    .with('n', 's', () => 'ns-resize')
    .with('e', 'w', () => 'ew-resize')
    .with('nw', 'se', () => 'nwse-resize')
    .with('ne', 'sw', () => 'nesw-resize')
    .exhaustive();
}
