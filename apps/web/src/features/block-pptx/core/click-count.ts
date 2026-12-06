/**
 * Counts presses into single, double and triple clicks. Pointer events
 * report `detail` 0 in Chrome (only `click` and `mousedown` carry the count,
 * and a handled `pointerdown` suppresses `mousedown`), so the stage counts
 * them itself, the way the platform does: a press soon after the last one,
 * near it, with the same button, adds one, and a fourth starts over.
 */

/** A press: where (CSS pixels), when (ms), and which button. */
export interface Press {
  x: number;
  y: number;
  time: number;
  button: number;
}

/** The last press and the count it made. */
export interface ClickRun extends Press {
  count: number;
}

/** Longest gap between presses of one run (the usual system default). */
export const MULTI_CLICK_MS = 500;
/** Farthest a press may land from the last one and still count, in CSS pixels. */
export const MULTI_CLICK_SLOP_PX = 4;
const MAX_CLICKS = 3;

export function nextClick(last: ClickRun | null, press: Press): ClickRun {
  const continues =
    last !== null &&
    last.button === press.button &&
    press.time - last.time <= MULTI_CLICK_MS &&
    Math.hypot(press.x - last.x, press.y - last.y) <= MULTI_CLICK_SLOP_PX;
  const count = continues ? (last.count % MAX_CLICKS) + 1 : 1;
  return { ...press, count };
}

/**
 * The run after the pointer moved while pressed: a press that became a drag
 * ends the run, so the next press is a single click again.
 */
export function afterMove(
  run: ClickRun | null,
  at: { x: number; y: number }
): ClickRun | null {
  if (!run) return null;
  return Math.hypot(at.x - run.x, at.y - run.y) > MULTI_CLICK_SLOP_PX
    ? null
    : run;
}
