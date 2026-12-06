/**
 * Whether a mouse event comes from the pointer moving. A menu that opens,
 * filters or scrolls under a still pointer gets `mouseover`, and in WebKit a
 * `mousemove`, with no movement; hover must not change the selection then.
 */
export function pointerMoved(e: MouseEvent): boolean {
  return e.movementX !== 0 || e.movementY !== 0;
}
