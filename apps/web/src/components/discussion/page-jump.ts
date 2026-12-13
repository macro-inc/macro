import { type Accessor, createEffect, createSignal, onCleanup } from 'solid-js';
import { createStore } from 'solid-js/store';

/** Which end of the page the jump button takes the reader to. */
type PageJumpDirection = 'down' | 'up';

type ScrollMetrics = Pick<
  HTMLElement,
  'scrollTop' | 'scrollHeight' | 'clientHeight'
>;

/** Browsers report fractional scroll positions at some zoom levels. */
const EDGE_TOLERANCE_PX = 1;
/**
 * How far the reader scrolls against the arrow before it turns round: smaller
 * moves (trackpad jitter, an edge bounce settling) leave it as it is.
 */
export const DIRECTION_FLIP_PX = 12;

function distanceFromBottom(metrics: ScrollMetrics) {
  return metrics.scrollHeight - metrics.clientHeight - metrics.scrollTop;
}

/** Whether the page scrolls at all: without overflow there is no button. */
export function overflows(metrics: ScrollMetrics) {
  return metrics.scrollHeight - metrics.clientHeight > EDGE_TOLERANCE_PX;
}

/**
 * The way the reader is scrolling: `turn` is the furthest point reached going
 * that way, and the direction flips once they come back more than
 * `DIRECTION_FLIP_PX` from it.
 */
export type ScrollTrend = { direction: PageJumpDirection; turn: number };

/**
 * The arrow: the way the reader is scrolling, except at the very top (down)
 * and the very bottom (up), where the other way would do nothing.
 */
export function pageJumpDirection(
  trend: ScrollTrend,
  metrics: ScrollMetrics
): PageJumpDirection {
  if (metrics.scrollTop <= EDGE_TOLERANCE_PX) return 'down';
  if (distanceFromBottom(metrics) <= EDGE_TOLERANCE_PX) return 'up';
  return trend.direction;
}

/** Down until the reader scrolls up; the arrow follows from there. */
export function nextScrollTrend(
  trend: ScrollTrend | undefined,
  scrollTop: number
): ScrollTrend {
  if (!trend) return { direction: 'down', turn: scrollTop };

  if (trend.direction === 'down') {
    if (scrollTop >= trend.turn) return { direction: 'down', turn: scrollTop };
    if (trend.turn - scrollTop > DIRECTION_FLIP_PX) {
      return { direction: 'up', turn: scrollTop };
    }
    return trend;
  }

  if (scrollTop <= trend.turn) return { direction: 'up', turn: scrollTop };
  if (scrollTop - trend.turn > DIRECTION_FLIP_PX) {
    return { direction: 'down', turn: scrollTop };
  }
  return trend;
}

/** What keeps the button shown past the idle delay. */
type RevealHold = 'hover' | 'focus' | 'near';

/**
 * Shown while the reader scrolls and for `hideDelayMs` after the last scroll,
 * and for as long as something holds it: a pointer over it or near it,
 * keyboard focus on it. Releasing a hold starts the delay again rather than
 * hiding at once, so moving off the button doesn't snap it away.
 */
export function createIdleReveal(hideDelayMs: number) {
  const [recent, setRecent] = createSignal(false);
  const [holds, setHolds] = createStore<Record<RevealHold, boolean>>({
    hover: false,
    focus: false,
    near: false,
  });
  let idleTimer: ReturnType<typeof setTimeout> | undefined;

  function reveal() {
    clearTimeout(idleTimer);
    setRecent(true);
    idleTimer = setTimeout(() => setRecent(false), hideDelayMs);
  }

  function hold(reason: RevealHold, held: boolean) {
    if (holds[reason] === held) return;
    setHolds(reason, held);
    if (!held) reveal();
  }

  /** Drop every hold at once, without a fresh delay. */
  function release() {
    setHolds({ hover: false, focus: false, near: false });
  }

  onCleanup(() => clearTimeout(idleTimer));

  return {
    shown: () => recent() || holds.hover || holds.focus || holds.near,
    reveal,
    hold,
    release,
  };
}

/** Keys that scroll the page wherever focus is, editors included. */
const PAGE_KEYS = new Set(['End', 'Home', 'PageDown', 'PageUp']);
/** Keys that scroll the page only when focus isn't in a text field or editor. */
const LINE_KEYS = new Set(['ArrowDown', 'ArrowUp', ' ']);

function isTextEntry(target: EventTarget | null) {
  if (!(target instanceof HTMLElement)) return false;
  return (
    target.isContentEditable ||
    target instanceof HTMLInputElement ||
    target instanceof HTMLTextAreaElement
  );
}

function isScrollKey(event: KeyboardEvent) {
  if (PAGE_KEYS.has(event.key)) return true;
  return LINE_KEYS.has(event.key) && !isTextEntry(event.target);
}

/**
 * The jump button's state for one scroll area: its direction, kept current as
 * the reader scrolls and as content or the viewport resizes, and whether it
 * shows.
 */
export function createPageJump(options: {
  scroller: Accessor<HTMLElement | undefined>;
  hideDelayMs: number;
}) {
  const [direction, setDirection] = createSignal<PageJumpDirection>();
  const reveal = createIdleReveal(options.hideDelayMs);
  // Set by a jump down until the bottom is reached or the reader scrolls:
  // content that grows on the way (the discussion loading, Word pages
  // rendering) moves the bottom, so the scroll is aimed again.
  let headingForBottom = false;

  createEffect(() => {
    const element = options.scroller();
    if (!element) return;

    // Starts from where the page already is (a restored position, a linked
    // message), and again whenever overflow returns.
    let trend = nextScrollTrend(undefined, element.scrollTop);
    const measure = () => {
      if (distanceFromBottom(element) <= EDGE_TOLERANCE_PX) {
        headingForBottom = false;
      }
      if (!overflows(element)) {
        headingForBottom = false;
        trend = nextScrollTrend(undefined, element.scrollTop);
        setDirection(undefined);
        // Without overflow the button unmounts with no pointerleave or
        // focusout, so drop its holds or it would come back pinned.
        reveal.release();
        return;
      }
      setDirection(pageJumpDirection(trend, element));
    };
    const onResize = () => {
      measure();
      if (headingForBottom) scrollToEnd(element, 'down');
    };

    // Content grows and shrinks without scrolling (the document loads, a
    // message arrives, a section collapses), so the scroll area and each of
    // its direct children are watched for size changes too. Children mounted
    // later (a footer behind a Show) join the watch as they appear.
    const sizes = new ResizeObserver(onResize);
    const observeChildren = () => {
      for (const child of element.children) sizes.observe(child);
    };
    sizes.observe(element);
    observeChildren();
    const children = new MutationObserver(observeChildren);
    children.observe(element, { childList: true });

    // Only the reader's own scrolling reveals the button: a caret keeping
    // itself in view while typing, or a jump to a linked comment, scrolls too
    // but must not pop it up over the text. Scroll events then keep an
    // already shown button up through momentum and smooth scrolling.
    const onIntent = () => {
      headingForBottom = false;
      reveal.reveal();
    };
    // Keys go to whatever has focus, often the page body rather than this
    // pane, so a scroll key only arms a reveal: this pane's next scroll
    // spends it. Any key also stops re-aiming a jump, so typing on the way
    // down doesn't pull the reader back to the bottom.
    let keyScrollPending = false;
    const onKeyDown = (event: KeyboardEvent) => {
      headingForBottom = false;
      if (isScrollKey(event)) keyScrollPending = true;
    };
    const onKeyUp = () => {
      keyScrollPending = false;
    };
    // A press on a scrollbar: the scroller itself for a native one, or the
    // custom `ScrollArea` bar beside it.
    const host = element.parentElement ?? element;
    const onPointerDown = (event: PointerEvent) => {
      const target = event.target;
      if (!(target instanceof Element)) return;
      if (target === element || target.closest('[data-custom-scrollbar]'))
        onIntent();
    };
    const onScroll = () => {
      // On the way down to the bottom, content shrinking above can clamp the
      // position back up: that isn't the reader turning round.
      trend = headingForBottom
        ? { direction: 'down', turn: element.scrollTop }
        : nextScrollTrend(trend, element.scrollTop);
      measure();
      if (keyScrollPending) onIntent();
      else if (reveal.shown()) reveal.reveal();
    };

    element.addEventListener('wheel', onIntent, { passive: true });
    element.addEventListener('touchmove', onIntent, { passive: true });
    document.addEventListener('keydown', onKeyDown, true);
    document.addEventListener('keyup', onKeyUp, true);
    host.addEventListener('pointerdown', onPointerDown);
    element.addEventListener('scroll', onScroll, { passive: true });
    measure();

    onCleanup(() => {
      element.removeEventListener('wheel', onIntent);
      element.removeEventListener('touchmove', onIntent);
      document.removeEventListener('keydown', onKeyDown, true);
      document.removeEventListener('keyup', onKeyUp, true);
      host.removeEventListener('pointerdown', onPointerDown);
      element.removeEventListener('scroll', onScroll);
      children.disconnect();
      sizes.disconnect();
    });
  });

  function jump() {
    const element = options.scroller();
    const target = direction();
    if (!element || !target) return;

    headingForBottom = target === 'down';
    scrollToEnd(element, target);
  }

  return {
    direction,
    visible: reveal.shown,
    jump,
    hold: reveal.hold,
  };
}

function scrollToEnd(element: HTMLElement, target: PageJumpDirection) {
  const reducedMotion = window.matchMedia(
    '(prefers-reduced-motion: reduce)'
  ).matches;
  element.scrollTo({
    top: target === 'down' ? element.scrollHeight : 0,
    behavior: reducedMotion ? 'auto' : 'smooth',
  });
}

/** The button's gap from the left edge of the content column. */
export const COLUMN_GAP_PX = 16;
/** The least gap it keeps from the pane's own edges. */
export const PANE_EDGE_PX = 16;

/**
 * The button's left offset in its pane: just left of the content column, or
 * `PANE_EDGE_PX` in from the pane's left edge when the column leaves no room
 * (a narrow pane, a phone). `beside` says whether it sits clear of the column.
 */
export function columnLeftOf(input: {
  pane: { left: number };
  column: { left: number };
  buttonWidth: number;
}): { left: number; beside: boolean } {
  const { pane, column, buttonWidth } = input;
  const left = column.left - pane.left - COLUMN_GAP_PX - buttonWidth;
  if (left < PANE_EDGE_PX) return { left: PANE_EDGE_PX, beside: false };
  return { left, beside: true };
}
