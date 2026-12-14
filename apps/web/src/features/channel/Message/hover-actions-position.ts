import {
  type Boundary,
  detectOverflow,
  type Middleware,
  offset,
  shift,
  size,
} from '@floating-ui/dom';

export type HoverActionsPlacement = 'straddle' | 'above';

export const VIEWPORT_PADDING = 8;

/**
 * Keeps the toolbar in view without letting it onto the next message. While
 * the message's top is scrolled out of the list, the toolbar slides down into
 * view, but never past the message's bottom edge: the next message is a later
 * virtual row with its own stacking context, so a toolbar over it is drawn
 * under it and the pointer can never reach it. While the message's top is at
 * the list's bottom edge, the toolbar rises into view over earlier messages,
 * which are drawn under it, but stays touching its own message so the pointer
 * never crosses another message on the way.
 */
function stayOnMessage(boundary: Boundary): Middleware {
  return {
    name: 'stayOnMessage',
    async fn(state) {
      const overflow = await detectOverflow(state, {
        boundary,
        padding: VIEWPORT_PADDING,
      });
      const { reference, floating } = state.rects;
      if (overflow.top > 0) {
        const lowest = reference.y + reference.height - floating.height;
        return {
          y: Math.max(state.y, Math.min(state.y + overflow.top, lowest)),
        };
      }
      if (overflow.bottom > 0) {
        const highest = reference.y - floating.height;
        return {
          y: Math.min(state.y, Math.max(state.y - overflow.bottom, highest)),
        };
      }
      return {};
    },
  };
}

/**
 * Floating UI middleware for a message's hover toolbar, placed `top-end` of
 * the message row inside the list's scroll viewport. `onAvailableWidth`
 * receives the width the toolbar may take before it would leave the viewport.
 */
export function hoverActionsMiddleware(
  placement: HoverActionsPlacement,
  viewport: Boundary,
  onAvailableWidth: (width: number) => void
): Middleware[] {
  return [
    offset(({ rects }) =>
      placement === 'above' ? 0 : -rects.floating.height / 2
    ),
    shift({ boundary: viewport, padding: VIEWPORT_PADDING }),
    stayOnMessage(viewport),
    size({
      boundary: viewport,
      padding: VIEWPORT_PADDING,
      apply({ availableWidth }) {
        onAvailableWidth(Math.max(0, availableWidth));
      },
    }),
  ];
}
