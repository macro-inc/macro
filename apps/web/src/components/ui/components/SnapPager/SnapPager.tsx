import { isTouchDevice } from '@core/mobile/isTouchDevice';
import {
  type Accessor,
  batch,
  createContext,
  createSignal,
  For,
  type JSX,
  onCleanup,
  onMount,
  type ParentProps,
  splitProps,
  useContext,
} from 'solid-js';
import { createStore } from 'solid-js/store';
import './snap-pager.css';

const DESKTOP_RADIUS = 1000;
// The last idle stop may be nine pages off center. Leave room for 48
// uninterrupted steps and three rendered neighbors on the leading side.
const TOUCH_RADIUS = 60;
const TOUCH_RECENTER = 10;
const SLOT_COUNT = 7;
const INITIAL_POSITIONS = [0, -1, 1, -2, 2, -3, 3];
const QUIET_MS = 350;
const NO_SCROLL_MS = 150;
const DIRECTION_LOCK_DISTANCE = 8;
const HORIZONTAL_DIRECTION_RATIO = 1.5;
const WHEEL_LINE_HEIGHT = 16;
// These stationary snap areas never change identity when a calendar slot moves.
const DESKTOP_MARKERS = Array.from(
  { length: DESKTOP_RADIUS * 2 + 1 },
  (_, index) => index
);
const TOUCH_MARKERS = Array.from(
  { length: TOUCH_RADIUS * 2 + 1 },
  (_, index) => index
);

// CSS sizes each page to the viewport's fractional width and places page N at
// N widths, so offsets use that width. clientWidth rounds it, which put page
// 1,000 up to 500px off screen.
const pageWidth = (element: HTMLElement) =>
  element.getBoundingClientRect().width;

type SnapPagerPhase = 'idle' | 'scrolling';
interface PagerState {
  position: number;
  fractionalPosition: number;
  phase: SnapPagerPhase;
  locked: boolean;
  nativeScrolling: boolean;
  trackOrigin: number;
}

export interface SnapPage {
  /** Stable mounted identity; its logical position changes during scrolling. */
  key: number;
  position: Accessor<number>;
}

export type SnapPagerOptions = {
  touch?: boolean;
  onSettle?: (moved: number) => void;
  onNavigationCancel?: () => void;
};

export type SnapPagerController = {
  markers: readonly number[];
  middle: number;
  pages: Accessor<readonly SnapPage[]>;
  activePage: Accessor<number>;
  position: Accessor<number>;
  fractionalPosition: Accessor<number>;
  targetPosition: () => number;
  phase: Accessor<SnapPagerPhase>;
  nativeScrolling: Accessor<boolean>;
  canStep: () => boolean;
  next: () => void;
  previous: () => void;
  goTo: (offset: number) => void;
  reset: () => void;
  setLocked: (value: boolean) => void;
  locked: Accessor<boolean>;
  resize: () => void;
  attachViewport: (element: HTMLDivElement) => () => void;
  /** Logical origin of the physical track, used to position the seven slots. */
  trackOrigin: Accessor<number>;
};

/** Seven persistent pages on a stationary native snap track. */
export function createSnapPager(
  options: SnapPagerOptions = {}
): SnapPagerController {
  // WebKit lays out every snap target on each forced grid measurement.
  // Keep a fixed set for the lifetime of the viewport: changing the set
  // mid-gesture can make WebKit snap to the wrong page.
  const touch = options.touch ?? isTouchDevice();
  const middle = touch ? TOUCH_RADIUS : DESKTOP_RADIUS;
  const [state, setState] = createStore<PagerState>({
    position: 0,
    fractionalPosition: 0,
    phase: 'idle',
    locked: false,
    nativeScrolling: false,
    trackOrigin: 0,
  });
  const position = () => state.position;
  const fractionalPosition = () => state.fractionalPosition;
  const phase = () => state.phase;
  const locked = () => state.locked;
  const nativeScrolling = () => state.nativeScrolling;
  const trackOrigin = () => state.trackOrigin;
  const [resizeOrigin, setResizeOrigin] = createSignal<number>();
  const setPosition = (value: number) => setState('position', value);
  const setFractionalPosition = (value: number) =>
    setState('fractionalPosition', value);
  const setPhase = (value: SnapPagerPhase) => setState('phase', value);
  const setLockedSignal = (value: boolean) => setState('locked', value);
  const setNativeScrolling = (value: boolean) =>
    setState('nativeScrolling', value);
  const setTrackOrigin = (value: number) => setState('trackOrigin', value);
  const slots = INITIAL_POSITIONS.map((position) => createSignal(position));
  const pages: readonly SnapPage[] = slots.map(([slot], key) => ({
    key,
    position: slot,
  }));
  let viewport: HTMLDivElement | undefined;
  let width = 0;
  let frame: number | undefined;
  let noScrollTimer: ReturnType<typeof setTimeout> | undefined;
  let lastMoveAt = 0;
  let lastLeft = 0;
  let commandTarget: number | undefined;
  let reportedPosition = 0;
  let touchHeld = false;
  let pointerHeld = false;
  let needsAlignment = false;
  let initialScroll = false;
  let resizePending = false;
  let lockedPosition = 0;
  let momentumTimer: ReturnType<typeof setTimeout> | undefined;
  let suppressMomentum = false;
  const suppressOldMomentum = () => {
    suppressMomentum = true;
    if (momentumTimer !== undefined) clearTimeout(momentumTimer);
    momentumTimer = setTimeout(() => {
      momentumTimer = undefined;
      if (held()) {
        suppressOldMomentum();
        return;
      }
      suppressMomentum = false;
    }, QUIET_MS);
  };
  // Keep the last native input source through late, event-only momentum tails.
  let desktopGesture = false;
  let touchGesture = false;
  let snapEndLeft: number | undefined;
  let previousOrigin: number | undefined;
  let wheelAxis: 'x' | 'y' | undefined;
  let wheelX = 0;
  let wheelY = 0;
  let lastWheelAt: number | undefined;

  const clearWheel = () => {
    wheelAxis = undefined;
    wheelX = 0;
    wheelY = 0;
    lastWheelAt = undefined;
  };
  const unclaimed = () =>
    phase() === 'idle' &&
    commandTarget === undefined &&
    !held() &&
    !needsAlignment &&
    !resizePending &&
    !locked();
  const logicalLeft = () =>
    viewport
      ? (middle + fractionalPosition() - trackOrigin()) * pageWidth(viewport)
      : 0;

  const held = () => touchHeld || pointerHeld;
  const touchInMotion = () =>
    (touchGesture || (touch && !desktopGesture)) &&
    (held() || nativeScrolling());
  const targetPosition = () => commandTarget ?? position();
  const activePage = () =>
    pages.find((page) => page.position() === position())?.key ?? 0;

  const cancelRequests = () => {
    commandTarget = undefined;
    options.onNavigationCancel?.();
  };

  const assign = (center: number) => {
    // Reuse only slots outside the new window; a large jump reassigns all seven.
    const needed = Array.from(
      { length: SLOT_COUNT },
      (_, index) => center + index - 3
    );
    const missing = needed.filter(
      (value) => !slots.some(([slot]) => slot() === value)
    );
    const available = slots.filter(([slot]) => !needed.includes(slot()));
    batch(() => {
      available.forEach(([, setSlot], index) => setSlot(missing[index]));
      setPosition(center);
    });
  };

  // During rotation the browser may clamp the old pixel offset to the
  // last marker. Keep the selected slot under the viewport until idle
  // without moving the physical track or changing the selected date.
  const placeDuringResize = (element: HTMLElement, nextWidth: number) => {
    if (touch && nextWidth)
      setResizeOrigin(position() + middle - element.scrollLeft / nextWidth);
  };

  const sample = () => {
    const element = viewport;
    if (!element?.clientWidth || locked()) return;
    const left = element.scrollLeft;
    if (left !== lastLeft) {
      lastLeft = left;
      lastMoveAt = Date.now();
      snapEndLeft = undefined;
    }
    if (resizePending) {
      placeDuringResize(element, pageWidth(element));
      return;
    }
    // Pending and vertical wheel bursts keep the live vertical scroller.
    if (needsAlignment || unclaimed() || pageWidth(element) !== width) return;

    // A sample one pixel short can still belong to a compositor fling.
    // Follow its real offset, recycling all seven slots if necessary. A write
    // here can be undone by a later native sample and double-count the move.
    const relative = left / width - middle;
    batch(() => {
      // A late compositor update can restore the pre-recenter offset even
      // after scrollend. Until new input, recognize the same page in either
      // coordinate system without trying to move the viewport again.
      if (
        previousOrigin !== undefined &&
        Math.round(previousOrigin + relative) === position()
      ) {
        const current = trackOrigin();
        setTrackOrigin(previousOrigin);
        previousOrigin = current;
      }
      const fractional = trackOrigin() + relative;
      assign(Math.round(fractional));
      setFractionalPosition(fractional);
    });
  };

  const clearFrame = () => {
    if (frame !== undefined) cancelAnimationFrame(frame);
    frame = undefined;
  };
  const clearNoScroll = () => {
    if (noScrollTimer !== undefined) clearTimeout(noScrollTimer);
    noScrollTimer = undefined;
  };
  const report = () => {
    const moved = position() - reportedPosition;
    reportedPosition = position();
    options.onSettle?.(moved);
  };
  const recenter = () => {
    const element = viewport;
    if (!element?.clientWidth || nativeScrolling() || held() || locked())
      return;
    const relative = position() - trackOrigin();
    if (Math.abs(relative) < (touch ? TOUCH_RECENTER : 900)) return;
    if (touchGesture) previousOrigin = trackOrigin();
    setTrackOrigin(position());
    element.scrollLeft = middle * pageWidth(element);
    lastLeft = element.scrollLeft;
  };

  const writeTarget = (target: number) => {
    const element = viewport;
    if (!element?.clientWidth) return;
    element.scrollLeft = (middle + target - trackOrigin()) * pageWidth(element);
    sample();
    lastMoveAt = Date.now();
    startFrame();
  };

  const finish = () => {
    if (held() || !viewport?.clientWidth) return;
    snapEndLeft = undefined;
    setNativeScrolling(false);
    if (resizePending) {
      width = pageWidth(viewport);
      resizePending = false;
      setResizeOrigin(undefined);
      viewport.scrollLeft =
        (middle + fractionalPosition() - trackOrigin()) * width;
      lastLeft = viewport.scrollLeft;
    }
    if (needsAlignment && !locked()) {
      needsAlignment = false;
      writeTarget(lockedPosition);
    } else if (!needsAlignment) sample();
    if (commandTarget !== undefined) {
      if (!locked()) {
        // Apply the idle recenter and the queued command in one write.
        // A second write would lose the physical page the fling ended on.
        const center =
          (commandTarget === 0 && trackOrigin() !== 0) ||
          Math.abs(commandTarget - trackOrigin()) >=
            (touch ? TOUCH_RECENTER : middle);
        if (center || Math.abs(fractionalPosition() - commandTarget) > 0.01) {
          const physicalPage = position() - trackOrigin();
          if (center) setTrackOrigin(commandTarget);
          writeTarget(commandTarget);
          if (touchGesture) previousOrigin = commandTarget - physicalPage;
        }
      }
      commandTarget = undefined;
    } else if (
      desktopGesture &&
      !locked() &&
      fractionalPosition() !== position()
    ) {
      // Desktop proximity snapping can stop mid-page. Correct only after
      // native movement is quiet; touch keeps its mandatory native snap.
      writeTarget(position());
    }
    clearFrame();
    clearNoScroll();
    setPhase('idle');
    clearWheel();
    report();
    recenter();
  };

  const startFrame = () => {
    if (frame !== undefined || !viewport) return;
    const tick = () => {
      frame = undefined;
      if (!viewport) return;
      if (unclaimed()) {
        const distance = Math.abs(viewport.scrollLeft - logicalLeft());
        // A scroll event can precede its wheel event. Classify on the next frame;
        // scroll-only input must cross the same deadzone before claiming pages.
        if (
          distance > 0 &&
          (wheelAxis === 'x' ||
            (lastWheelAt === undefined && distance >= DIRECTION_LOCK_DISTANCE))
        )
          beginNative();
      } else if (
        viewport.scrollLeft !== lastLeft &&
        commandTarget === undefined &&
        !needsAlignment &&
        !locked()
      )
        beginNative();
      sample();
      if (held()) {
        startFrame();
      } else if (
        snapEndLeft === viewport.scrollLeft &&
        touchGesture &&
        nativeScrolling()
      ) {
        // A completed native snap stayed still for the next frame. This
        // covers successive flings with no 350 ms pause between them.
        finish();
      } else if (Date.now() - lastMoveAt >= QUIET_MS) {
        if (unclaimed()) {
          // Discard cross-axis drift only after it stops, without a settlement
          // callback or interrupting the browser's native vertical momentum.
          viewport.scrollLeft = logicalLeft();
          lastLeft = viewport.scrollLeft;
          clearWheel();
        } else {
          finish();
        }
      } else {
        startFrame();
      }
    };
    frame = requestAnimationFrame(tick);
  };

  const beginNative = () => {
    if (locked() || nativeScrolling()) return;
    // A queued touch command can predate the first scroll event. Only
    // fresh input cancels it, even if the finger has already lifted.
    if (commandTarget !== undefined && !touchGesture) cancelRequests();
    setNativeScrolling(true);
    setPhase('scrolling');
    lastMoveAt = Date.now();
    startFrame();
  };
  const onScroll = () => {
    if (!viewport?.clientWidth) return;
    if (suppressMomentum) {
      const expected = logicalLeft();
      if (viewport.scrollLeft !== expected) {
        viewport.scrollLeft = expected;
        suppressOldMomentum();
      }
      lastLeft = expected;
      return;
    }
    if (initialScroll) {
      initialScroll = false;
      if (viewport.scrollLeft === lastLeft) return;
    }
    // A layout-driven snap can arrive before ResizeObserver. Let the
    // observer align an idle track instead of starting another fling.
    if (touch && unclaimed() && pageWidth(viewport) !== width) return;
    if (unclaimed() && !touchGesture) {
      sample();
      startFrame();
      return;
    }
    // A scroll event can arrive before the wheel event (or without one).
    if (
      viewport.scrollLeft !== lastLeft &&
      phase() === 'idle' &&
      !needsAlignment &&
      !locked()
    )
      beginNative();
    sample();
    if (phase() !== 'idle') startFrame();
  };
  const onWheel = (event: WheelEvent) => {
    if (locked() || event.ctrlKey || !viewport) return;
    previousOrigin = undefined;
    touchGesture = false;
    const now = Date.now();
    if (lastWheelAt === undefined || now - lastWheelAt >= QUIET_MS) {
      wheelAxis = undefined;
      wheelX = 0;
      wheelY = 0;
    }
    lastWheelAt = now;
    let unitX = 1;
    let unitY = 1;
    if (event.deltaMode === WheelEvent.DOM_DELTA_LINE) {
      unitX = WHEEL_LINE_HEIGHT;
      unitY = WHEEL_LINE_HEIGHT;
    } else if (event.deltaMode === WheelEvent.DOM_DELTA_PAGE) {
      unitX = pageWidth(viewport);
      unitY = viewport.getBoundingClientRect().height;
    }
    const deltaX =
      (event.deltaX || (event.shiftKey ? event.deltaY : 0)) * unitX;
    const deltaY = event.shiftKey ? 0 : event.deltaY * unitY;
    wheelX += Math.abs(deltaX);
    wheelY += Math.abs(deltaY);
    if (
      wheelAxis === undefined &&
      Math.hypot(wheelX, wheelY) >= DIRECTION_LOCK_DISTANCE
    ) {
      wheelAxis = wheelX > HORIZONTAL_DIRECTION_RATIO * wheelY ? 'x' : 'y';
    }
    lastMoveAt = now;
    startFrame();
    if (wheelAxis !== 'x') return;
    if (suppressMomentum) {
      // Suppression ends only after physical input becomes quiet. Impulse size
      // cannot distinguish a new gesture from a fluctuating momentum tail.
      suppressOldMomentum();
      return;
    }
    desktopGesture = true;
    beginNative();
    lastMoveAt = now;
    startFrame();
  };
  const onScrollEnd = () => {
    // A wheel tail can outlive scrollend. Only accept a touch snap near
    // the boundary, after release and exactly at its CSS snap coordinate.
    if (held() || phase() === 'idle' || !viewport) return;
    const relative = position() - trackOrigin();
    const target = (middle + relative) * width;
    if (
      touch &&
      touchGesture &&
      previousOrigin === undefined &&
      !locked() &&
      !resizePending &&
      Math.abs(relative) >= middle - 3 &&
      (viewport.scrollLeft === target ||
        viewport.scrollLeft === Math.round(target))
    ) {
      snapEndLeft = viewport.scrollLeft;
    }
    startFrame();
  };
  const touchStart = () => {
    snapEndLeft = undefined;
    previousOrigin = undefined;
    touchGesture = true;
    if (!touchHeld) {
      if (momentumTimer !== undefined) clearTimeout(momentumTimer);
      suppressMomentum = false;
      cancelRequests();
    }
    desktopGesture = false;
    clearWheel();
    touchHeld = true;
    clearNoScroll();
    startFrame();
  };
  const touchEnd = (event: TouchEvent) => {
    if (!touchHeld || event.touches.length) return;
    touchHeld = false;
    lastMoveAt = Date.now();
    release();
  };
  const pointerStart = (event: PointerEvent) => {
    if (event.pointerType === 'touch') return;
    previousOrigin = undefined;
    touchGesture = false;
    if (!pointerHeld) {
      suppressMomentum = false;
      cancelRequests();
    }
    clearWheel();
    desktopGesture = true;
    pointerHeld = true;
    clearNoScroll();
    startFrame();
  };
  const pointerEnd = (event: PointerEvent) => {
    if (event.pointerType === 'touch') return;
    pointerHeld = false;
    release();
  };
  const release = () => {
    if (held() || !nativeScrolling()) return;
    // A stationary contact has no scrollend; recover without changing scrollLeft.
    if (
      Math.abs((viewport?.scrollLeft ?? lastLeft) - lastLeft) < 1 &&
      !touchGesture
    ) {
      clearNoScroll();
      noScrollTimer = setTimeout(() => {
        noScrollTimer = undefined;
        if (viewport && !held() && Date.now() - lastMoveAt >= NO_SCROLL_MS) {
          finish();
        }
      }, NO_SCROLL_MS);
    }
    startFrame();
  };

  const command = (offset: number) => {
    if (locked() || !Number.isInteger(offset) || offset === 0) return;
    previousOrigin = undefined;
    const target = targetPosition() + offset;
    cancelRequests();
    clearFrame();
    clearNoScroll();
    if (!desktopGesture) clearWheel();
    needsAlignment = false;
    if (touchInMotion()) {
      commandTarget = target;
      startFrame();
      return;
    }
    // A command supersedes motion, but does not release a physical contact.
    if (suppressMomentum || nativeScrolling() || held()) suppressOldMomentum();
    batch(() => {
      if (touch && Math.abs(target - trackOrigin()) >= middle)
        setTrackOrigin(target);
      assign(target);
      setFractionalPosition(target);
      setNativeScrolling(false);
      setPhase('idle');
    });
    if (viewport?.clientWidth) {
      viewport.scrollLeft = logicalLeft();
      lastLeft = viewport.scrollLeft;
    }
    report();
    recenter();
  };

  const detach = (element: HTMLDivElement) => {
    element.removeEventListener('scroll', onScroll);
    element.removeEventListener('scrollend', onScrollEnd);
    element.removeEventListener('wheel', onWheel);
    element.removeEventListener('touchstart', touchStart, true);
    element.removeEventListener('pointerdown', pointerStart, true);
    if (viewport !== element) return;
    window.removeEventListener('touchend', touchEnd, true);
    window.removeEventListener('touchcancel', touchEnd, true);
    window.removeEventListener('pointerup', pointerEnd, true);
    window.removeEventListener('pointercancel', pointerEnd, true);
    clearFrame();
    clearNoScroll();
    if (momentumTimer !== undefined) clearTimeout(momentumTimer);
    suppressMomentum = false;
    viewport = undefined;
    setResizeOrigin(undefined);
    snapEndLeft = undefined;
    previousOrigin = undefined;
    touchGesture = false;
    touchHeld = false;
    pointerHeld = false;
    commandTarget = undefined;
    setNativeScrolling(false);
    desktopGesture = false;
    clearWheel();
    setPhase('idle');
  };

  const resize = () => {
    if (!viewport) return;
    const nextWidth = pageWidth(viewport);
    if (nextWidth === width && !resizePending) return;
    resizePending = true;
    if (!nextWidth) return;
    if (nativeScrolling() || held() || needsAlignment) {
      placeDuringResize(viewport, nextWidth);
      startFrame();
      return;
    }
    const preserved = commandTarget ?? fractionalPosition();
    width = nextWidth;
    resizePending = false;
    setResizeOrigin(undefined);
    viewport.scrollLeft = (middle + preserved - trackOrigin()) * width;
    lastLeft = viewport.scrollLeft;
    sample();
    if (commandTarget !== undefined) {
      writeTarget(commandTarget);
      finish();
    }
  };

  return {
    middle,
    markers: touch ? TOUCH_MARKERS : DESKTOP_MARKERS,
    pages: () => pages,
    activePage,
    position,
    fractionalPosition,
    targetPosition,
    trackOrigin: () => resizeOrigin() ?? trackOrigin(),
    phase,
    nativeScrolling,
    locked,
    canStep: () => !locked(),
    next: () => command(1),
    previous: () => command(-1),
    goTo: command,
    reset() {
      previousOrigin = undefined;
      clearFrame();
      clearNoScroll();
      const defer = touchInMotion();
      if (!defer && (suppressMomentum || nativeScrolling() || held()))
        suppressOldMomentum();
      if (commandTarget !== undefined) {
        options.onNavigationCancel?.();
      }
      commandTarget = defer ? 0 : undefined;
      desktopGesture = false;
      clearWheel();
      reportedPosition = 0;
      needsAlignment = false;
      batch(() => {
        slots.forEach(([, setSlot], index) =>
          setSlot(INITIAL_POSITIONS[index])
        );
        // A new date makes the visible page logical zero. Keep the same
        // physical slot under the finger until native motion settles.
        setTrackOrigin(defer ? trackOrigin() - position() : 0);
        setFractionalPosition(defer ? fractionalPosition() - position() : 0);
        setPosition(0);
        if (!defer) {
          setNativeScrolling(false);
          setPhase('idle');
        }
      });
      if (defer) {
        startFrame();
      } else if (viewport?.clientWidth) {
        viewport.scrollLeft = middle * pageWidth(viewport);
        lastLeft = viewport.scrollLeft;
      }
    },
    setLocked(value) {
      if (value === locked()) return;
      if (value) cancelRequests();
      setLockedSignal(value);
      if (value) {
        lockedPosition = position();
        needsAlignment = true;
      } else if (nativeScrolling() || held()) {
        startFrame();
      } else if (viewport?.clientWidth) {
        needsAlignment = false;
        commandTarget = lockedPosition;
        writeTarget(lockedPosition);
        finish();
      }
    },
    resize,
    attachViewport(element) {
      if (viewport) detach(viewport);
      viewport = element;
      width = pageWidth(element);
      element.addEventListener('scroll', onScroll);
      element.addEventListener('scrollend', onScrollEnd);
      element.addEventListener('wheel', onWheel, { passive: true });
      element.addEventListener('touchstart', touchStart, {
        passive: true,
        capture: true,
      });
      element.addEventListener('pointerdown', pointerStart, {
        passive: true,
        capture: true,
      });
      window.addEventListener('touchend', touchEnd, true);
      window.addEventListener('touchcancel', touchEnd, true);
      window.addEventListener('pointerup', pointerEnd, true);
      window.addEventListener('pointercancel', pointerEnd, true);
      if (width) {
        initialScroll = true;
        element.scrollLeft =
          (middle + fractionalPosition() - trackOrigin()) * width;
        lastLeft = element.scrollLeft;
      }
      return () => detach(element);
    },
  };
}

const SnapPagerContext = createContext<SnapPagerController>();

export function useSnapPager(): SnapPagerController {
  const controller = useContext(SnapPagerContext);
  if (!controller)
    throw new Error('SnapPager components require SnapPager.Root');
  return controller;
}

export type SnapPagerRootProps = ParentProps<{
  controller: SnapPagerController;
}>;

export function SnapPagerRoot(props: SnapPagerRootProps) {
  return (
    <SnapPagerContext.Provider value={props.controller}>
      {props.children}
    </SnapPagerContext.Provider>
  );
}

export type SnapPagerViewportProps = ParentProps<
  Omit<JSX.HTMLAttributes<HTMLDivElement>, 'children' | 'ref'>
>;

export function SnapPagerViewport(props: SnapPagerViewportProps) {
  const controller = useSnapPager();
  const [local, rest] = splitProps(props, ['children', 'class', 'classList']);
  let element!: HTMLDivElement;
  onMount(() => {
    const detach = controller.attachViewport(element);
    let width = pageWidth(element);
    const observer = new ResizeObserver(() => {
      if (pageWidth(element) === width) return;
      width = pageWidth(element);
      controller.resize();
    });
    observer.observe(element);
    onCleanup(() => {
      observer.disconnect();
      detach();
    });
  });
  return (
    <div
      {...rest}
      ref={element}
      class={`snap-pager ${local.class ?? ''}`}
      classList={{
        ...local.classList,
        'snap-pager-locked': controller.locked(),
      }}
    >
      <div
        class="snap-pager-rail"
        style={{ '--snap-pages': controller.markers.length }}
      >
        <div class="snap-pager-markers" aria-hidden="true">
          <For each={controller.markers}>
            {(index) => (
              <div
                class="snap-pager-marker"
                style={{ '--snap-marker-position': index }}
              />
            )}
          </For>
        </div>
        {local.children}
      </div>
    </div>
  );
}

export type SnapPagerPageProps = ParentProps<{
  page: SnapPage;
  class?: string;
  /** Override interaction ownership for a read-only page projection. */
  inert?: boolean;
}>;

export function SnapPagerPage(props: SnapPagerPageProps) {
  const controller = useSnapPager();
  return (
    <div
      class={`snap-pager-page ${props.class ?? ''}`}
      style={{
        left: `calc(${controller.middle + props.page.position() - controller.trackOrigin()} * 100% / var(--snap-pages))`,
        // All seven frames stay laid out, including the safety-edge pages.
        // A fast touch fling can reach those pages before the next sample.
      }}
      aria-hidden={props.page.key !== controller.activePage()}
      inert={props.inert ?? props.page.key !== controller.activePage()}
    >
      {props.children}
    </div>
  );
}

export const SnapPager = {
  Root: SnapPagerRoot,
  Viewport: SnapPagerViewport,
  Page: SnapPagerPage,
};
