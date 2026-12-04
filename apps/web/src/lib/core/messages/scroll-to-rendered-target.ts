import {
  captureElementScrollAnchor,
  holdScrollAnchor,
  SCROLL_HOLD_MS,
  type ScrollAnchor,
} from '../util/scrollAnchor';
import { getScrollParentElement } from '../util/scrollParent';

const DEFAULT_TIMEOUT_MS = 10_000;

const USER_SCROLL_EVENTS = [
  'wheel',
  'touchmove',
  'keydown',
  'pointerdown',
] as const;

/**
 * Calls `onTakeover` once, the first time the reader scrolls, types or
 * presses anywhere. Returns a function that stops watching.
 */
export function watchReaderTakeover(onTakeover: () => void): () => void {
  const stop = () => {
    for (const type of USER_SCROLL_EVENTS)
      window.removeEventListener(type, takeOver, true);
  };
  const takeOver = () => {
    stop();
    onTakeover();
  };
  for (const type of USER_SCROLL_EVENTS)
    window.addEventListener(type, takeOver, { capture: true, passive: true });
  return stop;
}

/** Whether all of `rect` is inside `view`, or it fills the view. */
function fits(rect: DOMRect, view: { top: number; bottom: number }) {
  return rect.height <= view.bottom - view.top
    ? rect.top >= view.top - 1 && rect.bottom <= view.bottom + 1
    : rect.top <= view.top + 1 && rect.bottom >= view.bottom - 1;
}

/**
 * The band of the window that every ancestor clipping `element` vertically
 * leaves visible. Only ancestors whose content overflows count: a table cell
 * or a code block styled to scroll does not hide a comment that fits in it.
 */
function visibleArea(element: HTMLElement) {
  let top = 0;
  let bottom = window.innerHeight;
  for (
    let parent = element.parentElement;
    parent;
    parent = parent.parentElement
  ) {
    if (getComputedStyle(parent).overflowY === 'visible') continue;
    if (parent.scrollHeight <= parent.clientHeight) continue;
    const rect = parent.getBoundingClientRect();
    top = Math.max(top, rect.top);
    bottom = Math.min(bottom, rect.bottom);
  }
  return { top, bottom };
}

/** Whether all of `element` is visible, or it fills the visible area. */
function isInView(element: HTMLElement) {
  if (!element.isConnected) return false;
  const rect = element.getBoundingClientRect();
  const area = visibleArea(element);
  return rect.height > 0 && area.bottom > area.top && fits(rect, area);
}

/**
 * Whether the reader can see `element` as `isInView` does, with nothing
 * floating over its top or bottom edge, such as a touch layout's header or
 * composer over the scroller.
 */
function isUncovered(element: HTMLElement) {
  if (!isInView(element)) return false;
  const area = visibleArea(element);
  // A comment's highlight can wrap across lines: probe its first line's top
  // and its last line's bottom, not the corners of the box around both.
  const lines = element.getClientRects();
  const first = lines[0];
  const last = lines[lines.length - 1];
  if (!first || !last) return false;
  return [
    { x: first.left + first.width / 2, y: Math.max(first.top, area.top) + 1 },
    {
      x: last.left + last.width / 2,
      y: Math.min(last.bottom, area.bottom) - 1,
    },
  ].every(({ x, y }) => {
    const hit = document.elementFromPoint?.(x, y);
    return !!hit && element.contains(hit);
  });
}

/** The nearest ancestor that scrolls `element`, as `visibleArea` finds them. */
function scrollerOf(element: HTMLElement) {
  for (
    let parent = element.parentElement;
    parent;
    parent = parent.parentElement
  ) {
    if (getComputedStyle(parent).overflowY === 'visible') continue;
    if (parent.scrollHeight > parent.clientHeight) return parent;
  }
  return document.scrollingElement;
}

/**
 * Jumps to a linked element, centering it, unless the reader can already see
 * all of it. A link opens on what it points at, as a channel's does: a long
 * smooth scroll through the document above it only delays the reader. One
 * taller than the view, such as a long comment in a phone's half-height sheet,
 * opens at its start, where its author and first line are.
 *
 * `coveredBelow` is the share of the window's height that a panel about to
 * open over its bottom will cover, such as a phone's comment thread drawer;
 * the element lands centered in the part above it.
 */
export function jumpToLinkedElement(element: HTMLElement, coveredBelow = 0) {
  const area = visibleArea(element);
  area.bottom = Math.min(area.bottom, window.innerHeight * (1 - coveredBelow));
  const rect = element.getBoundingClientRect();
  if (isUncovered(element) && fits(rect, area)) return;
  if (rect.height > area.bottom - area.top) {
    element.scrollIntoView({ block: 'start' });
    return;
  }
  element.scrollIntoView({ block: 'center' });
  if (!coveredBelow) return;
  const scroller = scrollerOf(element);
  const landed = element.getBoundingClientRect();
  if (scroller)
    scroller.scrollTop +=
      (landed.top + landed.bottom - area.top - area.bottom) / 2;
}

/**
 * `anchor` on `element`, raised just enough to keep the element in view when
 * it grows past the bottom of its view and still fits there, such as a comment
 * landed last in a phone's Discussion sheet whose task link then fills in
 * its details on a new line. It rises by at most what the element grew.
 * Growth within the view, or beyond its height, leaves the anchor as captured.
 */
function liftedWhenGrown(
  element: HTMLElement,
  scroller: HTMLElement,
  anchor: ScrollAnchor
): ScrollAnchor {
  const landedHeight = element.getBoundingClientRect().height;
  return {
    measure: anchor.measure,
    get top() {
      const { height } = element.getBoundingClientRect();
      if (height <= landedHeight) return anchor.top;
      const area = visibleArea(element);
      if (height > area.bottom - area.top) return anchor.top;
      const bottom = area.bottom - scroller.getBoundingClientRect().top;
      return Math.max(
        anchor.top - (height - landedHeight),
        Math.min(anchor.top, bottom - height)
      );
    },
  };
}

/**
 * Keeps a linked element where it landed while the content above it settles
 * (an image loading, the editor laying out), until the reader scrolls, types
 * or presses anywhere.
 */
export function holdLinkedElement(element: HTMLElement) {
  const captured = captureElementScrollAnchor(element);
  if (!captured) return;
  const { scroller, anchor } = captured;
  const release = holdScrollAnchor(
    scroller,
    liftedWhenGrown(element, scroller, anchor)
  );
  const stopWatching = watchReaderTakeover(release);
  setTimeout(stopWatching, SCROLL_HOLD_MS);
}

/**
 * Jumps to the message element under `root` whose `data-message-id` is
 * `messageId`, now or as soon as it renders, however long its discussion takes
 * to load, then holds it in place. Once it has rendered, it has `timeoutMs` to
 * land. Gives up as soon as the user scrolls, types or presses, so a slow load
 * never yanks a view the reader has taken over.
 * Returns a cancel function.
 */
export function scrollToRenderedTarget(
  root: HTMLElement,
  messageId: string,
  options?: { timeoutMs?: number; onSettled?: () => void }
): () => void {
  let done = false;
  let observer: MutationObserver | undefined;
  let resizeObserver: ResizeObserver | undefined;
  let scroller: HTMLElement | null = null;
  let target: HTMLElement | undefined;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let stopWatching: (() => void) | undefined;

  const cancel = () => {
    if (done) return;
    done = true;
    observer?.disconnect();
    resizeObserver?.disconnect();
    scroller?.removeEventListener('scroll', onScroll);
    if (timer !== undefined) clearTimeout(timer);
    stopWatching?.();
  };

  // Effect cleanup can pause a request while the editor loads again. Only
  // arrival, user takeover, or timeout consumes the navigation.
  function settle() {
    if (done) return;
    cancel();
    options?.onSettled?.();
  }

  function land(element: HTMLElement) {
    settle();
    holdLinkedElement(element);
  }

  const isPositioned = () => !!target && isInView(target);

  // The deadline starts when the message first renders, however late.
  function startLandingDeadline() {
    timer ??= setTimeout(settle, options?.timeoutMs ?? DEFAULT_TIMEOUT_MS);
  }

  function onScroll() {
    if (target && isPositioned()) land(target);
  }

  const tryScroll = () => {
    if (done) return;
    // Compared, not interpolated into a selector: the id comes from the URL.
    target = Array.from(
      root.querySelectorAll<HTMLElement>('[data-message-id]')
    ).find((element) => element.dataset.messageId === messageId);
    if (!target?.isConnected) return;
    startLandingDeadline();
    if (!scroller) {
      scroller = getScrollParentElement(root);
      if (scroller) {
        scroller.addEventListener('scroll', onScroll, { passive: true });
        resizeObserver = new ResizeObserver(tryScroll);
        // The discussion's wrapper is display:contents. Observe its laid-out
        // ancestors too: loading or suspending the editor changes the target's
        // position without necessarily resizing the message itself.
        for (
          let element: HTMLElement | null = target;
          element;
          element = element.parentElement
        ) {
          resizeObserver.observe(element);
          if (element === scroller) break;
        }
      }
    }
    jumpToLinkedElement(target);
    // A message without a box yet (a collapsed or hidden pane) cannot land.
    // Keep the navigation pending until layout gives it one.
    if (!scroller || isPositioned()) land(target);
  };

  tryScroll();
  if (done) return cancel;

  observer = new MutationObserver(tryScroll);
  observer.observe(root, { childList: true, subtree: true });
  stopWatching = watchReaderTakeover(settle);

  return cancel;
}
