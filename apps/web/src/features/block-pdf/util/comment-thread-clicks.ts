/**
 * Wraps the part of a native click listener on the page or the viewer that
 * resets the active thread, so that it skips clicks inside a comment card or
 * on the badge that opens one. The cards and badges sit inside those
 * elements, and a native listener runs before Solid's
 * delegated handlers: resetting there would discard a new comment's draft
 * before its Send button posts it.
 */
export function skipCommentThreadClicks(
  handler: (event: MouseEvent) => void
): (event: MouseEvent) => void {
  return (event) => {
    if (
      event.target instanceof Element &&
      event.target.closest('[data-comment-thread], [data-comment-badge]')
    )
      return;
    handler(event);
  };
}
