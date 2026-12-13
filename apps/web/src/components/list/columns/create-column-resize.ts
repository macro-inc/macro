import { onCleanup } from 'solid-js';

export type ColumnResizeOptions = {
  /** The narrowest and the widest width a resize gives, in CSS pixels. */
  minWidth: number;
  maxWidth: number;
  /** The column's width on screen, read once when a resize starts. */
  startWidth: () => number;
  /**
   * Draws a width during a drag, at most once per animation frame.
   * `undefined` ends the preview of a drag that stores nothing.
   */
  onPreview: (width: number | undefined) => void;
  /** Stores the width a resize ends on, once. It also ends the preview. */
  onCommit: (width: number) => void;
};

/** One Left or Right key press, in CSS pixels. */
const KEY_STEP = 8;

type Drag = {
  handle: HTMLElement;
  pointerId: number;
  startX: number;
  startWidth: number;
  /** The width under the pointer. */
  width: number;
  /** The width last drawn, and the frame that will draw the next one. */
  drawn: number | undefined;
  frame: number | undefined;
  // Held from the press, so ending a drag as its owner is disposed reads no prop.
  onPreview: ColumnResizeOptions['onPreview'];
};

function keyStep(event: KeyboardEvent): number {
  if (event.altKey || event.ctrlKey || event.metaKey) return 0;
  if (event.key === 'ArrowLeft') return -KEY_STEP;
  if (event.key === 'ArrowRight') return KEY_STEP;
  return 0;
}

/**
 * The handlers of a column's resize handle, for mouse, touch and pen.
 *
 * A drag previews whole-pixel widths as the pointer moves and stores one on
 * release. Escape, a cancelled pointer, or a release at the width the drag
 * started with stores nothing and ends the preview. Left and Right store a
 * width 8px narrower or wider.
 *
 * Bind the handlers as native listeners (`on:pointerdown`): the press stops
 * there, so nothing under the handle takes it for a click or a drag of its own.
 */
export function createColumnResize(options: ColumnResizeOptions) {
  let drag: Drag | undefined;

  const clamp = (width: number) =>
    Math.min(Math.max(Math.round(width), options.minWidth), options.maxWidth);
  const widthUnder = (held: Drag, event: PointerEvent) =>
    clamp(held.startWidth + event.clientX - held.startX);

  /** Ends the drag without a word to the caller, and returns it. */
  function stop(): Drag | undefined {
    const ended = drag;
    if (!ended) return undefined;

    drag = undefined;
    if (ended.frame !== undefined) cancelAnimationFrame(ended.frame);
    window.removeEventListener('keydown', cancelOnEscape, true);
    if (ended.handle.hasPointerCapture(ended.pointerId))
      ended.handle.releasePointerCapture(ended.pointerId);
    return ended;
  }

  function cancel() {
    stop()?.onPreview(undefined);
  }

  // On the window, ahead of every other Escape handler: this Escape ends the
  // drag and nothing else.
  function cancelOnEscape(event: KeyboardEvent) {
    if (event.key !== 'Escape') return;

    event.preventDefault();
    event.stopPropagation();
    cancel();
  }

  function drawFrame() {
    if (!drag) return;

    drag.frame = undefined;
    // Back at the width the press began with, nothing is previewed: a press
    // that never leaves it must not write a layout, and a drag that returns
    // to it ends the preview it had.
    const shown =
      drag.width === clamp(drag.startWidth) ? undefined : drag.width;
    if (shown === drag.drawn) return;

    drag.drawn = shown;
    drag.onPreview(shown);
  }

  function onPointerDown(event: PointerEvent) {
    const handle = event.currentTarget;
    if (drag || event.button !== 0 || !(handle instanceof HTMLElement)) return;

    event.stopPropagation();
    handle.setPointerCapture(event.pointerId);
    window.addEventListener('keydown', cancelOnEscape, true);

    const startWidth = options.startWidth();
    drag = {
      handle,
      pointerId: event.pointerId,
      startX: event.clientX,
      startWidth,
      width: clamp(startWidth),
      drawn: undefined,
      frame: undefined,
      onPreview: options.onPreview,
    };
  }

  function onPointerMove(event: PointerEvent) {
    if (event.pointerId !== drag?.pointerId) return;

    drag.width = widthUnder(drag, event);
    drag.frame ??= requestAnimationFrame(drawFrame);
  }

  function onPointerUp(event: PointerEvent) {
    if (event.pointerId !== drag?.pointerId) return;

    const width = widthUnder(drag, event);
    // A press, or a drag back to where it began, changes nothing.
    if (width === clamp(drag.startWidth)) {
      cancel();
      return;
    }

    stop();
    options.onCommit(width);
  }

  /** For `pointercancel` and `lostpointercapture`: the drag lost its pointer. */
  function onPointerLost(event: PointerEvent) {
    if (event.pointerId === drag?.pointerId) cancel();
  }

  function onKeyDown(event: KeyboardEvent) {
    const step = keyStep(event);
    if (step === 0 || drag) return;

    event.preventDefault();
    event.stopPropagation();

    const start = clamp(options.startWidth());
    const width = clamp(start + step);
    if (width !== start) options.onCommit(width);
  }

  onCleanup(cancel);

  return {
    onPointerDown,
    onPointerMove,
    onPointerUp,
    onPointerLost,
    onKeyDown,
  };
}
