import { onElementConnect } from '@core/util/onElementConnect';
import { makeEventListener } from '@solid-primitives/event-listener';
import { createResizeObserver } from '@solid-primitives/resize-observer';
import { type Accessor, createEffect, createSignal } from 'solid-js';

/** Read the painted sticky position, including pane borders and phone pager offsets. */
export function createPrStickyToolbar(
  toolbar: Accessor<HTMLElement | undefined>,
  scroller: Accessor<HTMLElement | undefined>
) {
  const [stuck, setStuck] = createSignal(false);
  const measure = () => {
    const element = toolbar();
    if (!element?.isConnected) {
      setStuck(false);
      return;
    }
    const root = scroller() ?? element.closest<HTMLElement>('[data-pr-pinned]');
    const top = Number.parseFloat(getComputedStyle(element).top);
    if (!Number.isFinite(top)) {
      setStuck(false);
      return;
    }
    const stickyTop =
      (root?.getBoundingClientRect().top ?? 0) + (root?.clientTop ?? 0) + top;
    // Browsers round sticky placement to device pixels, including fractional zoom.
    setStuck(Math.abs(element.getBoundingClientRect().top - stickyTop) <= 0.5);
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
      const scrollRoot =
        root ?? element.closest<HTMLElement>('[data-pr-pinned]');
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
              scrollRoot?.querySelector<HTMLElement>(
                '[data-pr-band], [data-pr-phone-band]'
              ),
            ].filter((target): target is HTMLElement => target != null),
          measure
        );
      }
    });
  });
  return stuck;
}
