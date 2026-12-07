/**
 * Pointer cursors for the stage's selection handles. Browsers have no rotate
 * cursor, so it is drawn here (the same curved arrow the Figma and
 * Illustrator blocks use); resize cursors follow the shape's rotation.
 */

import type { Handle } from './geometry';

/** A curved arrow with its hotspot in the middle. */
export const ROTATE_CURSOR = `url("data:image/svg+xml,${encodeURIComponent(
  '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M6 15a7 7 0 1 1 3 4" fill="none" stroke="white" stroke-width="4" stroke-linecap="round"/><path d="M6 15a7 7 0 1 1 3 4" fill="none" stroke="black" stroke-width="1.6" stroke-linecap="round"/><path d="M3 12l3 4 3-4z" fill="black" stroke="white" stroke-width="0.8"/></svg>'
)}") 12 12, auto`;

/** Each handle's outward direction, clockwise degrees from east (y down). */
const HANDLE_ANGLES: Record<Handle, number> = {
  e: 0,
  se: 45,
  s: 90,
  sw: 135,
  w: 180,
  nw: 225,
  n: 270,
  ne: 315,
};

/** The two-headed cursors, every 45 degrees from east. */
const RESIZE_CURSORS = [
  'ew-resize',
  'nwse-resize',
  'ns-resize',
  'nesw-resize',
] as const;

/**
 * The resize cursor for `handle` on a box turned `rotation` degrees
 * clockwise: the two-headed arrow nearest the handle's direction on screen.
 */
export function resizeCursor(handle: Handle, rotation: number): string {
  const angle = (((HANDLE_ANGLES[handle] + rotation) % 180) + 180) % 180;
  return RESIZE_CURSORS[Math.round(angle / 45) % RESIZE_CURSORS.length];
}
