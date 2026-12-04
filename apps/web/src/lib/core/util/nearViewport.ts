import { onElementConnect } from '@core/util/onElementConnect';
import { getScrollParentElement } from '@core/util/scrollParent';
import { type Accessor, createSignal, onCleanup } from 'solid-js';

/**
 * How far outside the visible part of its scroller an element still counts
 * as near by default: one scroller height above and below.
 */
const NEAR_MARGIN = '100% 0px';

/**
 * Whether an element is in or near the visible part of the scroller it sits
 * in, such as a conversation's transcript. Observed against that scroller,
 * not the window: the window would clip at the scroller's edges, where a
 * margin no longer reaches. `margin` is an `IntersectionObserver`
 * `rootMargin`; one scroller height above and below by default. `false`
 * until the element is in the document.
 */
export function createNearViewport(
  margin: string = NEAR_MARGIN
): [ref: (element: HTMLElement) => void, near: Accessor<boolean>] {
  const [near, setNear] = createSignal(false);
  let observer: IntersectionObserver | undefined;
  onCleanup(() => observer?.disconnect());

  const ref = (element: HTMLElement) => {
    // The scroller is found once the element is attached.
    onElementConnect(element, () => {
      observer?.disconnect();
      observer = new IntersectionObserver(
        (entries) => {
          const entry = entries[entries.length - 1];
          if (entry) setNear(entry.isIntersecting);
        },
        {
          root: getScrollParentElement(element.parentElement),
          rootMargin: margin,
        }
      );
      observer.observe(element);
    });
  };
  return [ref, near];
}
