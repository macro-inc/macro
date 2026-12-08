/**
 * Insert ▸ Text box arms a tool, as in PowerPoint: a click on the slide puts
 * a box of the default width there, and a drag sets its width.
 */

import type { Point } from './geometry';
import type { Rect } from './selection';

/** The width (pt) of a text box placed by a click. */
export const TEXT_BOX_WIDTH = 300;
/** A new text box's height (pt): one line, which typing grows. */
export const TEXT_BOX_HEIGHT = 40;
/** A drag shorter than this (pt) is a click. */
export const TEXT_BOX_DRAG_MIN = 4;

/**
 * The box a click or drag from `start` to `end` places on a slide of `slide`
 * size: from the click point at the default width, or across the drag, kept
 * on the slide when it fits.
 */
export function textBoxFromDrag(
  start: Point,
  end: Point,
  slide: { w: number; h: number }
): Rect {
  const dragged = Math.abs(end.x - start.x) >= TEXT_BOX_DRAG_MIN;
  const w = dragged ? Math.abs(end.x - start.x) : TEXT_BOX_WIDTH;
  const h = TEXT_BOX_HEIGHT;
  const x = dragged ? Math.min(start.x, end.x) : start.x;
  const y = dragged ? Math.min(start.y, end.y) : start.y;
  const clamp = (v: number, size: number, room: number) =>
    size <= room ? Math.min(Math.max(v, 0), room - size) : v;
  return { x: clamp(x, w, slide.w), y: clamp(y, h, slide.h), w, h };
}
