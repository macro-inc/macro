import { createResizeObserver } from '@solid-primitives/resize-observer';
import {
  type Accessor,
  createEffect,
  createSignal,
  on,
  onCleanup,
  untrack,
} from 'solid-js';

/**
 * Collapses labels one at a time until the row fits, starting from none, and
 * returns how many it collapsed: all of them when even that does not fit.
 */
export function collapseUntilFits(
  total: number,
  apply: (count: number) => void,
  fits: () => boolean
): number {
  for (let count = 0; count < total; count++) {
    apply(count);
    if (fits()) return count;
  }
  apply(total);
  return total;
}

/**
 * Whether a row neither overflows nor wraps a child onto a second line.
 * Children without a box of their own (`display: contents` wrappers, hidden
 * controls) have an empty rect, so they are left out of the line check.
 */
export function fitsOnOneLine(row: HTMLElement): boolean {
  if (row.scrollWidth > row.clientWidth + 1) return false;
  const [first, ...rest] = Array.from(row.children).filter(
    (child) => child.getClientRects().length > 0
  );
  if (!first) return true;
  const firstBottom = first.getBoundingClientRect().bottom;
  return rest.every((child) => child.getBoundingClientRect().top < firstBottom);
}

/**
 * Drops the labels of a row of icon-and-label controls one at a time, in
 * `order`, until the row fits on one line, and brings them back as it widens.
 * `collapsed(id)` says which controls show only their icon.
 *
 * Solid updates the DOM synchronously, so each step is measured before the
 * browser paints and the row never shows a wrapped intermediate state.
 *
 * `watchContent` also measures again when a control in the row changes size
 * while the row's width does not, such as a search field opening in it.
 */
export function createLabelCollapse(
  row: Accessor<HTMLElement | undefined>,
  order: Accessor<readonly string[]>,
  options: { watchContent?: boolean } = {}
) {
  const [count, setCount] = createSignal(0);
  let width: number | undefined;
  let frame: number | undefined;
  let skipOwnChanges = () => {};

  const measure = () => {
    frame = undefined;
    const element = row();
    if (!element) return;
    collapseUntilFits(untrack(order).length, setCount, () =>
      fitsOnOneLine(element)
    );
    // The elements this measure showed and hid are not new content.
    skipOwnChanges();
  };

  // Collapsing changes the row's height, never its width; skipping
  // height-only changes keeps the observer from re-entering itself.
  createResizeObserver(row, (rect) => {
    if (rect.width === width) return;
    width = rect.width;
    measure();
  });
  const schedule = () => {
    if (frame === undefined) frame = requestAnimationFrame(measure);
  };
  // New controls render before the next frame; measure them then.
  createEffect(on(order, schedule, { defer: true }));
  if (options.watchContent) skipOwnChanges = watchChildren(row, schedule);
  // A web font that swaps in widens the labels without resizing the row.
  document.fonts?.addEventListener('loadingdone', schedule);
  onCleanup(() => {
    document.fonts?.removeEventListener('loadingdone', schedule);
    if (frame !== undefined) cancelAnimationFrame(frame);
  });

  return (id: string) => {
    const index = order().indexOf(id);
    return index !== -1 && index < count();
  };
}

/**
 * The row's laid-out items: its children, with `display: contents` wrappers
 * replaced by what they hold.
 */
function rowItems(element: Element): Element[] {
  return Array.from(element.children).flatMap((child) =>
    getComputedStyle(child).display === 'contents' ? rowItems(child) : [child]
  );
}

/** An item's laid-out size, unaffected by transforms. */
function boxSize(item: Element): string {
  if (item instanceof HTMLElement)
    return `${item.offsetWidth}x${item.offsetHeight}`;
  const rect = item.getBoundingClientRect();
  return `${rect.width}x${rect.height}`;
}

/**
 * Calls `onChange` when an item of the row resizes, or items come and go
 * anywhere in it (a control a group shows only on some tabs). Returns a
 * function that drops the changes made since the last call, so the caller's
 * own collapsing does not report itself.
 *
 * Only what can change the fit counts: an item whose size differs from the
 * one last seen, or a changed set of items. Observing an item reports its
 * size once, and a control the collapse remounts (a Button whose tooltip
 * comes and goes with its label) is a new item after every measure; other
 * nodes come and go without moving anything (the marker a tooltip's portal
 * leaves in the row while it is open). Counting either measured again every
 * frame, remounting the control each time.
 */
function watchChildren(
  row: Accessor<HTMLElement | undefined>,
  onChange: () => void
): () => void {
  let skipPending = () => {};
  createEffect(
    on(row, (element) => {
      if (!element) return;
      const seen = new WeakMap<Element, string>();
      const sizes = new ResizeObserver((entries) => {
        let changed = false;
        for (const { target } of entries) {
          const size = boxSize(target);
          if (seen.get(target) === size) continue;
          seen.set(target, size);
          changed = true;
        }
        if (changed) onChange();
      });
      let observed: Element[] = [];
      /** Observes the row's items anew when they changed, and says whether they did. */
      const observeChildren = () => {
        const items = rowItems(element);
        if (
          items.length === observed.length &&
          items.every((item, index) => item === observed[index])
        )
          return false;
        observed = items;
        sizes.disconnect();
        for (const item of items) sizes.observe(item);
        return true;
      };
      const children = new MutationObserver(() => {
        if (observeChildren()) onChange();
      });
      observeChildren();
      children.observe(element, { childList: true, subtree: true });
      skipPending = () => {
        children.takeRecords();
        observeChildren();
        for (const item of observed) seen.set(item, boxSize(item));
      };
      onCleanup(() => {
        sizes.disconnect();
        children.disconnect();
        skipPending = () => {};
      });
    })
  );
  return () => skipPending();
}
