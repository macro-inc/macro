/** Where the floating devtools window and its pill can sit. Pure geometry. */

export type Point = { x: number; y: number };

export type Size = { width: number; height: number };

/**
 * `point` moved so that a box of `size` with its top left corner there lies
 * inside `viewport`, `gap` px clear of every edge. A box too large to fit
 * keeps its top left corner in view.
 */
export function placeInside(
  point: Point,
  size: Size,
  viewport: Size,
  gap = 0
): Point {
  const inside = (at: number, length: number, room: number) =>
    Math.max(gap, Math.min(at, room - length - gap));

  return {
    x: inside(point.x, size.width, viewport.width),
    y: inside(point.y, size.height, viewport.height),
  };
}
