import { onElementConnect } from '@core/util/onElementConnect';
import { makeEventListener } from '@solid-primitives/event-listener';
import { createResizeObserver } from '@solid-primitives/resize-observer';
import { type Accessor, createEffect, createSignal } from 'solid-js';

/** Paint only when native sticky has moved the toolbar out of normal flow. */
export function createStickyDisplacement(
  toolbar: Accessor<HTMLElement | undefined>,
  scroller: Accessor<HTMLElement | undefined>,
  naturalPosition: Accessor<HTMLElement | undefined>,
  resizeTargets: Accessor<ReadonlyArray<HTMLElement | undefined>>
) {
  const [stuck, setStuck] = createSignal(false);
  const measure = () => {
    const element = toolbar();
    const marker = naturalPosition();
    if (!element?.isConnected || !marker?.isConnected) {
      setStuck(false);
      return;
    }
    const root = scroller();
    if (!root?.isConnected) {
      setStuck(false);
      return;
    }
    const top = Number.parseFloat(getComputedStyle(element).top);
    if (!Number.isFinite(top)) {
      setStuck(false);
      return;
    }
    const stickyTop = root.getBoundingClientRect().top + root.clientTop + top;
    // Equality with the inset also occurs at natural rest. The marker stays in
    // normal flow, so only a displaced toolbar has passed it.
    const paintedTop = element.getBoundingClientRect().top;
    const naturalTop = marker.getBoundingClientRect().top;
    setStuck(
      Math.abs(paintedTop - stickyTop) <= 0.5 && paintedTop - naturalTop > 0.5
    );
  };
  createEffect(() => {
    const element = toolbar();
    const root = scroller();
    if (!element) {
      setStuck(false);
      return;
    }
    onElementConnect(element, () => {
      measure();
      const scrollRoot = root;
      makeEventListener(scrollRoot ?? window, 'scroll', measure, {
        passive: true,
      });
      makeEventListener(window, 'resize', measure);
      if (typeof ResizeObserver !== 'undefined') {
        createResizeObserver(
          () =>
            [
              element,
              element.parentElement,
              scrollRoot,
              ...resizeTargets(),
            ].filter((target): target is HTMLElement => target != null),
          measure
        );
      }
    });
  });
  return stuck;
}
