import { SWIPE_EDGE_THRESHOLD } from '@components/app/split-layout/mobile/createMobileSplitMotion';
import { hapticImpact } from '@core/mobile/haptics';
import { cn } from '@ui';
import {
  type Accessor,
  createContext,
  createEffect,
  createMemo,
  createSignal,
  type JSX,
  onCleanup,
  onMount,
  type ParentProps,
  type Setter,
  useContext,
} from 'solid-js';

const SWIPE_ACTIVATION_DISTANCE = 75; // Threshold, in pixels, of dx past which releasing touch will activate swipe gesture;
const DIRECTIONALITY_THRESHOLD = 5; // Threshold, in pixels, of either dx or dy, past which a gesture is considered "horizontal" or "vertical". Note: it is not obvious that these should both be the same value... we may want to experiment more.
const AUTO_ACTIVATION_PERCENTAGE = 0.75; // Percentage of container width past which the swipe gesture auto activates.

const TRANSLATE_AFTER_TRIGGERED_SPEED = 100; // ms;
const SPRING_BACK_SPEED = 250; // ms;
const COLLAPSE_SPEED = 250; // ms;

const ROW_PHASES = [
  'idle',
  'dragging',
  'threshold',
  'triggered',
  'collapsing',
  'complete',
] as const;

type RowPhase = (typeof ROW_PHASES)[number];

const ROW_PHASE_RANK: Record<RowPhase, number> = {
  idle: 0,
  dragging: 1,
  threshold: 2,
  triggered: 3,
  collapsing: 4,
  complete: 5,
};

const isAtLeastPhase = (phase: RowPhase, minInclusive: RowPhase) =>
  ROW_PHASE_RANK[phase] >= ROW_PHASE_RANK[minInclusive];

type SwipeDirection = 'left' | 'right' | null;

type TriggerBehavior = 'fly-out' | 'spring-back';

type SwipableRowState = {
  direction: SwipeDirection;
  phase: RowPhase;
  /** Sliding open after `expandRow`: the surface keeps its zero minimum. */
  unfolding?: boolean;
};

type RowElements = {
  rowEl: HTMLDivElement;
  swipeEl: HTMLDivElement;
  contentEl: HTMLDivElement;
  leftRevealEl?: Element | null;
  rightRevealEl?: Element | null;
};

type SwipeTouchState = {
  startX: number;
  startY: number;
  currentX: number;
  currentY: number;
  isSwipeGesture: boolean | null;
  /** Started at the left edge, where a right swipe means "go back". */
  fromLeftEdge: boolean;
  /** Which swipes this row allows, decided once when the touch starts. */
  allowRight: boolean;
  allowLeft: boolean;
  id: string | null;
  elements: RowElements | undefined;
};

type SwipableRowContextValue = {
  stateFor: (id: string) => SwipableRowState;
  /** Note a mounted row; the returned function unmounts it and drops its state. */
  mountRow: (id: string) => () => void;
  collapseRow: (id: string) => Promise<void>;
  registerRowHandler: (
    id: string,
    handlers: { onSwipeLeft?: () => void; onSwipeRight?: () => void }
  ) => void;
  unregisterRowHandler: (id: string) => void;
};

export const SwipableRowContext = createContext<SwipableRowContextValue>();

export function SwipableRowProvider(
  props: ParentProps<{
    container: Accessor<HTMLElement | undefined>;
    canSwipeRight?: (entityId: string) => boolean;
    canSwipeLeft?: (entityId: string) => boolean;
    onSwipeRight?: (entityId: string) => void;
    onSwipeLeft?: (entityId: string) => void;
    /**
     * How a row animates once its swipe triggers. 'fly-out' (default)
     * translates the row off-screen, for actions that remove the row from
     * the list (e.g. mark done). 'spring-back' returns the row to rest, for
     * actions that keep it in place (e.g. reply to a message). Give one per
     * direction when the two swipes differ.
     */
    triggerBehavior?:
      | TriggerBehavior
      | { left?: TriggerBehavior; right?: TriggerBehavior };
    /**
     * Receives `collapseRow(id)`, which folds a row's height away. A list
     * that removes a row on an action (mark done) awaits it before removing
     * the row, so the rows below slide up instead of jumping.
     */
    setCollapseEntity?: Setter<((id: string) => Promise<void>) | undefined>;
    /**
     * Receives `expandRow(id)`, which brings back a row that was collapsed
     * but stayed in the list, with its content at rest.
     */
    setExpandEntity?: Setter<((id: string) => void) | undefined>;
  }>
) {
  const [stateById, setStateById] = createSignal<
    Record<string, SwipableRowState>
  >(Object.create(null));

  const setState = (id: string, state: Partial<SwipableRowState>) => {
    setStateById((prev) => ({
      ...prev,
      [id]: { ...prev[id], ...state },
    }));
  };
  const clearState = (id: string) => {
    setStateById((prev) => {
      const newState = { ...prev };
      delete newState[id];
      return newState;
    });
  };
  // How many rows each id has mounted. State is only written for mounted
  // rows: only an unmounting row clears it, so state for an id with no row
  // would outlive it and greet the next row mounted under that id.
  const mountedRows = new Map<string, number>();
  const mountRow = (id: string) => {
    mountedRows.set(id, (mountedRows.get(id) ?? 0) + 1);
    return () => {
      const count = (mountedRows.get(id) ?? 1) - 1;
      if (count > 0) {
        mountedRows.set(id, count);
        return;
      }
      mountedRows.delete(id);
      clearState(id);
    };
  };
  const customRowSwipeHandlers = new Map<
    string,
    { onSwipeLeft?: () => void; onSwipeRight?: () => void }
  >();

  let touchState: SwipeTouchState = {
    startX: 0,
    startY: 0,
    currentX: 0,
    currentY: 0,
    isSwipeGesture: null,
    fromLeftEdge: false,
    allowRight: false,
    allowLeft: false,
    id: null,
    elements: undefined,
  };

  let rafId: number | null = null;

  const resetRowState = () => {
    const els = touchState.elements;
    const id = touchState.id;
    if (!els || !id) return;
    // if row has not been collapsed, reset its styling.
    setTimeout(() => {
      if (!isAtLeastPhase(stateById()[id]?.phase, 'collapsing')) {
        els.contentEl.style.transition = `transform ${SPRING_BACK_SPEED}ms ease-out`;
        els.contentEl.style.transform = 'translateX(0px)';
        setTimeout(() => {
          els.contentEl.style.transition = ``;
          clearState(id);
        }, SPRING_BACK_SPEED);
      }
    }, COLLAPSE_SPEED);
  };

  const resetTouchState = () => {
    touchState = {
      startX: 0,
      startY: 0,
      currentX: 0,
      currentY: 0,
      isSwipeGesture: null,
      fromLeftEdge: false,
      allowRight: false,
      allowLeft: false,
      id: null,
      elements: undefined,
    };
  };

  function springBack() {
    if (!touchState.elements || !touchState.id) return;
    const { contentEl } = touchState.elements;
    const entityId = touchState.id;
    contentEl.style.transition = `transform ${SPRING_BACK_SPEED}ms ease-out`;
    contentEl.style.transform = 'translateX(0px)';

    setTimeout(() => {
      contentEl.style.transition = '';
      setState(entityId, { direction: null, phase: 'idle' });
    }, SPRING_BACK_SPEED);
  }

  // Folds the row's height to nothing (the row's grid goes from 1fr to 0fr)
  // so the rows below slide up before the caller removes it. A row that
  // isn't mounted has nothing to fold. With reduced motion the row has no
  // transition, so it resolves at once.
  const collapseRow = (entityId: string): Promise<void> => {
    if (!mountedRows.has(entityId)) return Promise.resolve();
    if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
      setState(entityId, { phase: 'complete' });
      return Promise.resolve();
    }
    return new Promise((resolve) => {
      setState(entityId, { phase: 'collapsing' });
      setTimeout(() => {
        if (mountedRows.has(entityId)) {
          setState(entityId, { phase: 'complete' });
        }
        resolve();
      }, COLLAPSE_SPEED);
    });
  };

  // The unfold each opening row is waiting on; a newer unfold aborts it.
  const unfolds = new Map<string, AbortController>();
  // Unfolds a collapsed row the list kept, and slides its content back. The
  // surface keeps its zero minimum until the row's grid has finished opening,
  // or the row would jump to full height instead of sliding open. A row that
  // isn't folded, or has no transition (reduced motion), is open at once; a
  // row already opening (even under a finger) keeps opening.
  const expandRow = (entityId: string) => {
    if (!mountedRows.has(entityId)) return;
    const current = stateById()[entityId];
    const folded = isAtLeastPhase(current?.phase ?? 'idle', 'collapsing');
    if (current?.unfolding && !folded) return;
    const rowEl = props
      .container()
      ?.querySelector<HTMLElement>(
        `[data-swipe-row][data-swipe-id="${CSS.escape(entityId)}"]`
      );
    const contentEl = rowEl?.querySelector<HTMLElement>('[data-swipe-content]');
    if (contentEl) {
      contentEl.style.transition = `transform ${SPRING_BACK_SPEED}ms ease-out`;
      contentEl.style.transform = 'translateX(0px)';
      setTimeout(() => {
        contentEl.style.transition = '';
      }, SPRING_BACK_SPEED);
    }
    if (
      !rowEl ||
      !folded ||
      window.matchMedia('(prefers-reduced-motion: reduce)').matches
    ) {
      clearState(entityId);
      return;
    }
    setState(entityId, { phase: 'idle', direction: null, unfolding: true });
    unfolds.get(entityId)?.abort();
    const unfolded = new AbortController();
    unfolds.set(entityId, unfolded);
    const endUnfold = () => {
      if (unfolded.signal.aborted) return;
      unfolded.abort();
      unfolds.delete(entityId);
      const state = stateById()[entityId];
      if (!state?.unfolding) return;
      if (state.phase === 'idle') clearState(entityId);
      else setState(entityId, { unfolding: false });
    };
    // The content's spring-back ends here too; only the grid's own counts.
    rowEl.addEventListener(
      'transitionend',
      (event) => {
        if (
          event.target === rowEl &&
          event.propertyName === 'grid-template-rows'
        ) {
          endUnfold();
        }
      },
      { signal: unfolded.signal }
    );
    // Backstop for a transition that never ends: a hidden row, or one folded
    // again before it opened.
    setTimeout(endUnfold, COLLAPSE_SPEED * 2);
  };

  // Register/unregister the row-collapse hook with our parent (e.g. UnifiedListView).
  onMount(() => {
    props.setCollapseEntity?.(() => collapseRow);
    props.setExpandEntity?.(() => expandRow);
    onCleanup(() => {
      props.setCollapseEntity?.(() => undefined);
      props.setExpandEntity?.(() => undefined);
    });
  });

  const handleSwipe = (id: string) => {
    const els = touchState.elements;
    if (!els) return;
    const direction = stateById()[id]?.direction;
    if (!direction) return;
    const defaultSwipeLeft = props.onSwipeLeft;
    const defaultSwipeRight = props.onSwipeRight;
    const swipeHandler =
      direction === 'left'
        ? (customRowSwipeHandlers.get(id)?.onSwipeLeft ??
          (defaultSwipeLeft ? () => defaultSwipeLeft(id) : undefined))
        : (customRowSwipeHandlers.get(id)?.onSwipeRight ??
          (defaultSwipeRight ? () => defaultSwipeRight(id) : undefined));
    if (!swipeHandler) return;

    // Cancel any pending animation frame
    if (rafId) cancelAnimationFrame(rafId);

    const behavior =
      typeof props.triggerBehavior === 'object'
        ? props.triggerBehavior[direction]
        : props.triggerBehavior;
    if (behavior === 'spring-back') {
      // The row stays in the list: return the content to rest and fire the
      // handler synchronously — still inside the touch gesture, so a
      // handler that focuses an input can open the iOS keyboard.
      els.contentEl.style.transition = `transform ${SPRING_BACK_SPEED}ms ease-out`;
      els.contentEl.style.transform = 'translateX(0px)';
      setState(id, { phase: 'triggered' });
      swipeHandler();
      setTimeout(() => {
        els.contentEl.style.transition = '';
        clearState(id);
      }, SPRING_BACK_SPEED);
      return;
    }

    els.contentEl.style.transition = `transform ${TRANSLATE_AFTER_TRIGGERED_SPEED}ms ease-out`;
    els.contentEl.style.transform = `translateX(${direction === 'left' ? '-100%' : '100%'})`;

    setState(id, { phase: 'triggered' });

    setTimeout(() => {
      swipeHandler();
    }, TRANSLATE_AFTER_TRIGGERED_SPEED);

    // If the row stayed in the list, reset it. A row the handler is
    // collapsing keeps its content off-screen until it unmounts; snapping it
    // back mid-collapse would flash it.
    setTimeout(() => {
      if (isAtLeastPhase(stateById()[id]?.phase, 'collapsing')) return;
      els.contentEl.style.transition = ``;
      els.contentEl.style.transform = 'translateX(0px)';
    }, COLLAPSE_SPEED);

    resetRowState();
  };

  const canSwipeRight = (id: string) => {
    if (touchState.fromLeftEdge) return false;
    if (customRowSwipeHandlers.get(id)?.onSwipeRight !== undefined) return true;
    if (!props.onSwipeRight) return false;
    return props.canSwipeRight ? props.canSwipeRight(id) : true;
  };
  const canSwipeLeft = (id: string) => {
    if (customRowSwipeHandlers.get(id)?.onSwipeLeft !== undefined) return true;
    if (!props.onSwipeLeft) return false;
    return props.canSwipeLeft ? props.canSwipeLeft(id) : true;
  };

  // Touches that begin inside a horizontally scrollable element (a code
  // block, a wide table) must pan that element, not swipe the row.
  const startsInHorizontalScroller = (
    target: Element,
    boundary: Element
  ): boolean => {
    let el: Element | null = target;
    while (el && el !== boundary) {
      if (
        el.scrollWidth > el.clientWidth &&
        /auto|scroll/.test(getComputedStyle(el).overflowX)
      ) {
        return true;
      }
      el = el.parentElement;
    }
    return false;
  };

  const onTouchStart = (e: TouchEvent) => {
    const target = e.target;
    if (!(target instanceof Element)) return;
    const swipeEl = target.closest('[data-swipe-surface]');
    if (!(swipeEl instanceof HTMLDivElement)) return;

    if (startsInHorizontalScroller(target, swipeEl)) return;

    const rowEl = swipeEl.closest('[data-swipe-row]');
    if (!(rowEl instanceof HTMLDivElement)) return;

    const id = rowEl.dataset.swipeId;
    if (!id) return;

    const contentEl = swipeEl.querySelector('[data-swipe-content]');
    if (!(contentEl instanceof HTMLDivElement)) return;

    const leftRevealEl = rowEl.querySelector('[data-left-reveal]');
    const rightRevealEl = rowEl.querySelector('[data-right-reveal]');

    const touch = e.touches[0];
    // Touches at the left edge belong to the split's swipe-back gesture, so
    // they never swipe a row right.
    touchState.fromLeftEdge = touch.clientX < SWIPE_EDGE_THRESHOLD;
    const allowRight = canSwipeRight(id);
    const allowLeft = canSwipeLeft(id);
    if (!allowRight && !allowLeft) return;

    const phase = stateById()[id]?.phase ?? 'idle';
    if (phase === 'triggered' || phase === 'collapsing') return;

    // Clear any existing transition immediately on touch start.
    contentEl.style.transition = '';

    touchState = {
      startX: touch.clientX,
      startY: touch.clientY,
      currentX: touch.clientX,
      currentY: touch.clientY,
      isSwipeGesture: null,
      fromLeftEdge: touchState.fromLeftEdge,
      allowRight,
      allowLeft,
      id: id,
      elements: {
        rowEl,
        swipeEl,
        contentEl,
        leftRevealEl,
        rightRevealEl,
      },
    };
  };

  const onTouchMove = (e: TouchEvent) => {
    if (!touchState.elements || !touchState.id) return;
    if (isAtLeastPhase(stateById()[touchState.id]?.phase, 'triggered')) {
      return;
    }

    const touch = e.touches[0];
    const dx = touch.clientX - touchState.startX;
    const dy = touch.clientY - touchState.startY;

    // Determine direction on first significant movement
    if (
      touchState.isSwipeGesture === null &&
      (Math.abs(dx) > DIRECTIONALITY_THRESHOLD ||
        Math.abs(dy) > DIRECTIONALITY_THRESHOLD)
    ) {
      touchState.isSwipeGesture = Math.abs(dx) > Math.abs(dy);
    }

    if (touchState.isSwipeGesture) {
      e.preventDefault();

      touchState.currentX = touch.clientX;

      const { allowRight, allowLeft } = touchState;

      // Constrain dx based on available callbacks
      let constrainedDx = dx;
      if (dx > 0 && !allowRight) {
        constrainedDx = dx * 0.1;
      } else if (dx < 0 && !allowLeft) {
        constrainedDx = dx * 0.1;
      }

      if (rafId) cancelAnimationFrame(rafId);
      rafId = requestAnimationFrame(() => {
        if (!touchState.elements) return;
        touchState.elements.contentEl.style.transform = `translateX(${constrainedDx}px)`;
        rafId = null;
      });

      // set activation state
      const phase = stateById()[touchState.id]?.phase ?? 'idle';
      const thesholdCrossed =
        (allowRight && dx > SWIPE_ACTIVATION_DISTANCE) ||
        (allowLeft && dx < -SWIPE_ACTIVATION_DISTANCE);

      if (thesholdCrossed) {
        if (phase !== 'threshold') {
          hapticImpact('light');
          setState(touchState.id, {
            direction: dx > 0 ? 'right' : 'left',
            phase: 'threshold',
          });
        }
      } else {
        if (phase !== 'dragging') {
          if (phase === 'threshold') {
            hapticImpact('light');
          }
          setState(touchState.id, {
            direction: dx > 0 ? 'right' : 'left',
            phase: 'dragging',
          });
        }
      }

      // Auto-activate swipe if threshold is reached
      const containerWidth = touchState.elements.swipeEl.clientWidth;
      if (allowRight && dx > containerWidth * AUTO_ACTIVATION_PERCENTAGE) {
        handleSwipe(touchState.id);
      } else if (
        allowLeft &&
        dx < -containerWidth * AUTO_ACTIVATION_PERCENTAGE
      ) {
        handleSwipe(touchState.id);
      }
    }
  };

  const onTouchEnd = (_e: TouchEvent) => {
    if (!touchState.elements || !touchState.id || !touchState.isSwipeGesture) {
      resetTouchState();
      return;
    }
    if (isAtLeastPhase(stateById()[touchState.id]?.phase, 'triggered')) {
      resetTouchState();
      return;
    }

    const deltaX = touchState.currentX - touchState.startX;

    const entityId = touchState.id;
    const { allowRight, allowLeft } = touchState;

    if (allowRight && deltaX > SWIPE_ACTIVATION_DISTANCE) {
      void handleSwipe(entityId);
    } else if (allowLeft && deltaX < -SWIPE_ACTIVATION_DISTANCE) {
      void handleSwipe(entityId);
    } else {
      springBack();
    }

    resetRowState();
    resetTouchState();
  };

  const onTouchCancel = (_e: TouchEvent) => {
    springBack();
    resetRowState();
    resetTouchState();
  };

  createEffect(() => {
    const el = props.container();
    if (!el) return;

    el.addEventListener('touchstart', onTouchStart, { passive: true });
    el.addEventListener('touchmove', onTouchMove, { passive: false });
    el.addEventListener('touchend', onTouchEnd, { passive: true });
    el.addEventListener('touchcancel', onTouchCancel, { passive: true });

    onCleanup(() => {
      el.removeEventListener('touchstart', onTouchStart);
      el.removeEventListener('touchmove', onTouchMove);
      el.removeEventListener('touchend', onTouchEnd);
      el.removeEventListener('touchcancel', onTouchCancel);
    });
  });

  const ctx: SwipableRowContextValue = {
    stateFor: (id) => stateById()[id] ?? { phase: 'idle', direction: null },
    mountRow,
    collapseRow: collapseRow,
    registerRowHandler: (id, handlers) => {
      customRowSwipeHandlers.set(id, handlers);
    },
    unregisterRowHandler: (id) => {
      customRowSwipeHandlers.delete(id);
    },
  };

  return (
    <SwipableRowContext.Provider value={ctx}>
      {props.children}
    </SwipableRowContext.Provider>
  );
}

/**
 * Container for swipe gesture capabilities on touch devices.
 */
export function SwipableRow(
  props: ParentProps<{
    id: string;
    /** Applied to the root row so callers can scope styles to data-swipe-* attributes. */
    class?: string;
    swipeRightRevealedComponent?: JSX.Element;
    swipeLeftRevealedComponent?: JSX.Element;
    swipeLeftColor?: string;
    swipeRightColor?: string;
    /**
     * Background class of the sliding content. Defaults to an opaque panel
     * background so the revealed layer stays hidden at rest. Pass
     * 'bg-transparent' when the row must not paint over decorations behind
     * it (e.g. thread rails); the reveal components then have to manage
     * their own visibility, since nothing covers them at rest.
     */
    rowBgClass?: string;
    onSwipeLeft?: () => void;
    onSwipeRight?: () => void;
  }>
) {
  const ctx = useContext(SwipableRowContext);
  if (!ctx) {
    throw new Error('SwipableRow must be used within SwipableRowProvider');
  }

  const rowState = createMemo(() => ctx.stateFor(props.id));

  createEffect(() => {
    const { onSwipeLeft, onSwipeRight, id: entityId } = props;
    if (!onSwipeLeft && !onSwipeRight) return;
    ctx.registerRowHandler(entityId, { onSwipeLeft, onSwipeRight });
    onCleanup(() => ctx.unregisterRowHandler(entityId));
  });

  // `props.id` can resolve through a parent getter chain (e.g. a message row
  // inside a `<Show>` accessor) that is already stale by the time this row is
  // disposed, so it must not be read inside onCleanup; capture it while
  // mounted and unmount with the captured value.
  createEffect(() => {
    const unmount = ctx.mountRow(props.id);
    onCleanup(unmount);
  });

  const swipePhase = () => rowState().phase;
  const swipeDirection = () => rowState().direction;
  const isSwipeInteracting = () => isAtLeastPhase(swipePhase(), 'dragging');
  // From the start of a fold until the row has slid open again.
  const isFolding = () =>
    isAtLeastPhase(swipePhase(), 'collapsing') || rowState().unfolding === true;

  return (
    <div
      data-swipe-row
      data-swipe-id={props.id}
      data-swipe-phase={swipePhase()}
      data-swipe-direction={swipeDirection() ?? undefined}
      data-swipe-interacting={isSwipeInteracting() ? '' : undefined}
      class={cn(
        'grow w-full grid grid-cols-1 relative overflow-hidden transition-[grid-template-rows] duration-250 ease-in-out motion-reduce:transition-none',
        props.class,
        {
          'bg-transparent': swipePhase() === 'idle',
          [props.swipeLeftColor ?? 'bg-edge-muted']:
            swipeDirection() === 'left',
          [props.swipeRightColor ?? 'bg-edge']: swipeDirection() === 'right',
          'grid-rows-[0fr]': isAtLeastPhase(swipePhase(), 'collapsing'),
          'grid-rows-[1fr]': !isAtLeastPhase(swipePhase(), 'collapsing'),
        }
      )}
    >
      {/* Swipe Right Revealed Component */}
      <div
        class="absolute top-0 left-0 h-full flex items-center justify-center z-user-highlight"
        style={{
          width: `${SWIPE_ACTIVATION_DISTANCE}px`,
        }}
        aria-hidden="true"
      >
        <div
          data-left-reveal
          class={cn('transition-transform duration-300 ease-in-out', {
            'scale-50': !isAtLeastPhase(swipePhase(), 'threshold'),
            'scale-100': isAtLeastPhase(swipePhase(), 'threshold'),
          })}
        >
          {props.swipeRightRevealedComponent}
        </div>
      </div>

      {/* Swipe Left Revealed Component */}
      <div
        class="absolute top-0 right-0 h-full flex items-center justify-center z-user-highlight"
        style={{
          width: `${SWIPE_ACTIVATION_DISTANCE}px`,
        }}
        aria-hidden="true"
      >
        <div
          data-right-reveal
          class={cn('transition-transform duration-300 ease-in-out', {
            'scale-50': !isAtLeastPhase(swipePhase(), 'threshold'),
            'scale-100': isAtLeastPhase(swipePhase(), 'threshold'),
          })}
        >
          {props.swipeLeftRevealedComponent}
        </div>
      </div>

      {/* Swipe Surface. It lets the row's track shrink below its content
          (`min-h-0`) only from the start of a fold until the row has slid open
          again: WebKit keeps a grid item with a zero minimum at its old height
          when the row narrows (a rotation, a pane resize), and the content,
          centered in it, loses its top and bottom. */}
      <div
        data-swipe-surface
        class={cn(
          'relative size-full z-annotation-layer select-none [touch-action:pan-y]',
          { 'min-h-0': isFolding() }
        )}
      >
        {/* Swipe Content */}
        <div
          data-swipe-content
          class={cn(
            'size-full min-h-0 overflow-hidden flex items-center p-0',
            props.rowBgClass ?? 'bg-panel'
          )}
        >
          {props.children}
        </div>
      </div>
    </div>
  );
}
