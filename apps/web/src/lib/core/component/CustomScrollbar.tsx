import { debounce } from '@solid-primitives/scheduled';
import { cn } from '@ui';
import { createEffect, createSignal, onCleanup, Show } from 'solid-js';

interface CustomScrollbarProps {
  scrollContainer: () => HTMLElement | undefined;
  class?: string;
  getLabel?: (offset: number) => string | undefined;
  /** How long a label is visible for. Set to `Infinity` to keep the label visible at all times * */
  labelVisibilityDebounceMs?: number;
  labelClass?: string;
  enabled?: boolean;
  reverse?: boolean;
  horizontal?: boolean;
  /** Called before a pointer-driven scroll, with the signed offset change. */
  onScrollIntent?: (delta: number) => void;
  /**
   * Reveal the bar when the pointer moves within this many px of the
   * scrollbar edge, instead of only when hovering the gutter itself.
   */
  revealZone?: number;
  /**
   * Re-measure when content mounts/unmounts or direct content wrappers resize.
   * Includes virtual sizer growth without a viewport resize or scroll event.
   */
  watchContent?: boolean;
  /**
   * Thickness (px) of the interactive gutter for clicking/dragging the bar.
   * Defaults to 8. The thumb stays anchored to the scrollbar edge, and wheel
   * events over an enlarged gutter are forwarded to the container.
   */
  gutterSize?: number;
  /**
   * Space kept clear at each end of the track, for chrome drawn over the
   * container (a floating header, a composer and the dock). The track and its
   * thumb run only between them.
   */
  insets?: { start: number; end: number };
  /**
   * Hide the thumb until the container scrolls or the pointer nears it.
   * Defaults to true. False keeps it shown whenever the content overflows, so
   * the bar itself tells the reader there is more to see.
   */
  autoHide?: boolean;
  /**
   * What reveals an auto-hiding thumb. `scroll` (the default) shows it while
   * the container scrolls or the pointer is on the bar. `hover` shows it only
   * while the pointer is over the container or the bar, or while `revealed`,
   * and never on scrolling or mounting.
   */
  reveal?: 'scroll' | 'hover';
  /**
   * Shows the thumb as hovering would, for a surface beyond the container
   * that should reveal it, such as a Kanban lane's header. Combined with the
   * bar's own hover.
   */
  revealed?: boolean;
  /** Milliseconds the thumb stays shown once its reveal ends. Defaults to 500. */
  hideDelay?: number;
}

const MIN_THUMB_SIZE = 24;
const GUTTER_SIZE = 8;
const THUMB_INSET = 3;
const THUMB_THICKNESS = 4;
// Centers the thumb in the gutter: (GUTTER_SIZE - THUMB_THICKNESS) / 2.
const EDGE_INSET = 2;
const HIDE_DELAY_MS = 500;

export function CustomScrollbar(props: CustomScrollbarProps) {
  return (
    <Show when={props.enabled ?? true} fallback={null}>
      <InnerCustomScrollbar {...props} />
    </Show>
  );
}

function InnerCustomScrollbar(props: CustomScrollbarProps) {
  const horiz = () => props.horizontal ?? false;

  const [scrollPos, setScrollPos] = createSignal(0);
  const [scrollSize, setScrollSize] = createSignal(0);
  const [clientSize, setClientSize] = createSignal(0);
  const [isDragging, setIsDragging] = createSignal(false);
  const [isScrolling, setIsScrolling] = createSignal(false);
  const [isHovered, setIsHovered] = createSignal(false);
  const [isContainerHovered, setIsContainerHovered] = createSignal(false);
  const hideDelay = () => Math.max(0, props.hideDelay ?? HIDE_DELAY_MS);

  const [scrollLabelVisible, setScrollLabelVisible] = createSignal(
    props.labelVisibilityDebounceMs === Infinity
  );

  const debouncedHideScrollLabel = debounce(
    () => setScrollLabelVisible(false),
    props.labelVisibilityDebounceMs ?? 300
  );

  const debouncedHideScrollbar = debounce(
    () => setIsScrolling(false),
    hideDelay()
  );

  // Hover reveal: shown while the container, the bar or `revealed` is
  // hovered, and for `hideDelay` after.
  const hoverReveals = () =>
    isContainerHovered() || isHovered() || props.revealed === true;
  const [isHoverShown, setIsHoverShown] = createSignal(false);
  createEffect(() => {
    if (props.reveal !== 'hover') return;
    if (hoverReveals()) {
      setIsHoverShown(true);
      return;
    }
    const timer = setTimeout(() => setIsHoverShown(false), hideDelay());
    onCleanup(() => clearTimeout(timer));
  });

  const updateScrollMetrics = () => {
    const container = props.scrollContainer();
    if (!container) return;
    if (horiz()) {
      setScrollPos(container.scrollLeft);
      setScrollSize(container.scrollWidth);
      setClientSize(container.clientWidth);
    } else {
      setScrollPos(container.scrollTop);
      setScrollSize(container.scrollHeight);
      setClientSize(container.clientHeight);
    }
  };

  // Read the metrics once per frame, from its animation-frame callbacks. A
  // scroll or resize can arrive just after content changed, and reading there
  // forces a layout of everything that changed; the frame's own layout runs
  // once all of those callbacks have had their turn.
  let metricsFrame: number | undefined;
  const scheduleScrollMetrics = () => {
    if (metricsFrame !== undefined) return;
    metricsFrame = requestAnimationFrame(() => {
      metricsFrame = undefined;
      updateScrollMetrics();
    });
  };
  onCleanup(() => {
    if (metricsFrame !== undefined) cancelAnimationFrame(metricsFrame);
  });

  const maxScroll = () => Math.max(0, scrollSize() - clientSize());

  const insetStart = () => props.insets?.start ?? 0;
  const insetEnd = () => props.insets?.end ?? 0;
  const trackSize = () =>
    Math.max(0, clientSize() - insetStart() - insetEnd() - THUMB_INSET * 2);

  const thumbSize = () => {
    const ts = trackSize();
    const ss = scrollSize();
    const ratio = ss > 0 ? clientSize() / ss : 1;
    return Math.max(MIN_THUMB_SIZE, Math.min(ts, ts * ratio));
  };

  const maxTop = () => Math.max(0, trackSize() - thumbSize());

  const scrollOffset = () => {
    const max = maxScroll();
    if (max <= 0) return 0;
    if (!props.reverse || horiz()) {
      return Math.max(0, Math.min(max, scrollPos()));
    }
    return Math.max(0, Math.min(max, max + scrollPos()));
  };

  const thumbOffset = () => {
    const max = maxScroll();
    if (max <= 0) return 0;
    return THUMB_INSET + (scrollOffset() / max) * maxTop();
  };

  const thumbShown = () =>
    props.autoHide === false ||
    isDragging() ||
    (props.reveal === 'hover' ? isHoverShown() : isScrolling() || isHovered());

  // A track squeezed shorter than the smallest thumb (insets taking most of a
  // short container) has no room to scroll in.
  const isVisible = () =>
    scrollSize() > clientSize() && trackSize() >= MIN_THUMB_SIZE;

  createEffect(() => {
    const container = props.scrollContainer();
    if (!container) return;

    const handleScroll = () => {
      if (!isDragging()) scheduleScrollMetrics();
      setIsScrolling(true);
      debouncedHideScrollbar();
      if (props.labelVisibilityDebounceMs !== Infinity) {
        setScrollLabelVisible(true);
        debouncedHideScrollLabel();
      }
    };

    container.addEventListener('scroll', handleScroll, { passive: true });

    // Proximity reveal: pointer movement near the scrollbar edge shows the
    // bar without the gutter needing a click-stealing enlarged hit area.
    const handleProximity = (e: PointerEvent) => {
      const zone = props.revealZone;
      if (zone === undefined) return;
      const rect = container.getBoundingClientRect();
      const dist = horiz() ? rect.bottom - e.clientY : rect.right - e.clientX;
      setIsHovered(dist >= 0 && dist <= zone);
    };
    const handleProximityLeave = () => {
      if (props.revealZone !== undefined) setIsHovered(false);
    };
    container.addEventListener('pointermove', handleProximity, {
      passive: true,
    });
    container.addEventListener('pointerleave', handleProximityLeave);
    const handleEnter = () => setIsContainerHovered(true);
    const handleLeave = () => setIsContainerHovered(false);
    container.addEventListener('pointerenter', handleEnter);
    container.addEventListener('pointerleave', handleLeave);

    // Observing reports every target once after the next layout. Earlier
    // observers in that delivery can still change content, so the read waits
    // for the next frame rather than forcing a layout here.
    const resizeObserver = new ResizeObserver(scheduleScrollMetrics);
    resizeObserver.observe(container);

    let mutationObserver: MutationObserver | undefined;
    if (props.watchContent) {
      const observeContent = () => {
        resizeObserver.disconnect();
        resizeObserver.observe(container);
        for (const child of container.children) resizeObserver.observe(child);
      };
      observeContent();
      // Only direct children change the scroll extent; their own resizes are
      // observed above. Descendant mutations (every rendered message) are not.
      mutationObserver = new MutationObserver(observeContent);
      mutationObserver.observe(container, { childList: true });
    }

    onCleanup(() => {
      container.removeEventListener('scroll', handleScroll);
      container.removeEventListener('pointermove', handleProximity);
      container.removeEventListener('pointerleave', handleProximityLeave);
      container.removeEventListener('pointerenter', handleEnter);
      container.removeEventListener('pointerleave', handleLeave);
      resizeObserver.disconnect();
      mutationObserver?.disconnect();
    });
  });

  // Where the pointer grabbed the thumb, relative to the thumb's start.
  // Keeps the grab point under the pointer while dragging instead of
  // snapping the thumb's center to it.
  let dragOffset = 0;

  const scrollToPointer = (clientPos: number, gutterRect: DOMRect) => {
    const container = props.scrollContainer();
    if (!container) return;
    const max = maxScroll();
    if (max <= 0) return;
    const mt = maxTop();
    if (mt <= 0) return;
    const start = horiz() ? gutterRect.left : gutterRect.top;
    const localPos = clientPos - start - dragOffset;
    const clamped = Math.max(0, Math.min(mt, localPos - THUMB_INSET));
    let newPos = (clamped / mt) * max;
    if (props.reverse && !horiz()) newPos = newPos - max;
    const delta =
      newPos - (horiz() ? container.scrollLeft : container.scrollTop);
    if (delta !== 0) props.onScrollIntent?.(delta);
    if (horiz()) {
      container.scrollLeft = newPos;
    } else {
      container.scrollTop = newPos;
    }
    setScrollPos(newPos);
  };

  const handlePointerDown = (e: PointerEvent) => {
    if (e.button !== 0) return;
    e.preventDefault();
    const gutter = e.currentTarget as HTMLElement;
    gutter.setPointerCapture(e.pointerId);
    setIsDragging(true);
    setIsScrolling(true);
    const rect = gutter.getBoundingClientRect();
    const clientPos = horiz() ? e.clientX : e.clientY;
    const local = clientPos - (horiz() ? rect.left : rect.top);
    const onThumb =
      local >= thumbOffset() && local <= thumbOffset() + thumbSize();
    // Grabbing the thumb holds it in place until dragged; clicking the
    // track jumps there (centering the thumb on the pointer).
    dragOffset = onThumb ? local - thumbOffset() : thumbSize() / 2;
    if (!onThumb) scrollToPointer(clientPos, rect);
  };

  const handlePointerMove = (e: PointerEvent) => {
    const gutter = e.currentTarget as HTMLElement;
    if (!gutter.hasPointerCapture(e.pointerId)) return;
    setIsScrolling(true);
    debouncedHideScrollbar();
    const rect = gutter.getBoundingClientRect();
    scrollToPointer(horiz() ? e.clientX : e.clientY, rect);
  };

  const handlePointerUp = (e: PointerEvent) => {
    const gutter = e.currentTarget as HTMLElement;
    if (gutter.hasPointerCapture(e.pointerId)) {
      gutter.releasePointerCapture(e.pointerId);
    }
    setIsDragging(false);
  };

  return (
    <Show when={isVisible()}>
      <div
        class={cn(
          'absolute pointer-events-auto',
          horiz() ? 'bottom-0 inset-x-0' : 'right-0 inset-y-0',
          props.class
        )}
        style={
          horiz()
            ? {
                ...(props.insets && {
                  left: `${insetStart()}px`,
                  right: `${insetEnd()}px`,
                }),
                height: `${props.gutterSize ?? GUTTER_SIZE}px`,
                'touch-action': 'none',
              }
            : {
                ...(props.insets && {
                  top: `${insetStart()}px`,
                  bottom: `${insetEnd()}px`,
                }),
                width: `${props.gutterSize ?? GUTTER_SIZE}px`,
                'touch-action': 'none',
              }
        }
        onWheel={
          props.gutterSize === undefined
            ? undefined
            : (e) => {
                const container = props.scrollContainer();
                if (!container) return;
                // Consume the event so ancestors don't also scroll, and
                // drive only the axis this bar owns.
                e.preventDefault();
                if (horiz()) {
                  container.scrollLeft +=
                    e.deltaX || (e.shiftKey ? e.deltaY : 0);
                } else {
                  container.scrollTop += e.deltaY;
                }
              }
        }
        // Native listeners, not Solid's delegated ones: a host that stops a
        // pointerdown from bubbling (an editor menu) would otherwise swallow
        // the drag. mousedown is cancelled too, so a click on the bar never
        // blurs the editor a typeahead menu belongs to.
        on:pointerdown={handlePointerDown}
        on:pointermove={handlePointerMove}
        on:pointerup={handlePointerUp}
        on:pointercancel={handlePointerUp}
        on:mousedown={(e) => e.preventDefault()}
        onPointerEnter={() => setIsHovered(true)}
        onPointerLeave={() => setIsHovered(false)}
        data-custom-scrollbar=""
        aria-hidden="true"
      >
        {/* Thumb */}
        <div
          class="absolute"
          data-revealed={thumbShown() ? '' : undefined}
          style={
            horiz()
              ? {
                  transform: `translateX(${thumbOffset()}px)`,
                  width: `${thumbSize()}px`,
                  height: `${THUMB_THICKNESS}px`,
                  bottom: `${EDGE_INSET}px`,
                  left: '0',
                  'background-color': 'var(--color-content-4)',
                  'border-radius': '2px',
                  'pointer-events': 'none',
                  opacity: thumbShown() ? 1 : 0,
                  transition: 'opacity 150ms ease-in-out',
                }
              : {
                  transform: `translateY(${thumbOffset()}px)`,
                  height: `${thumbSize()}px`,
                  width: `${THUMB_THICKNESS}px`,
                  right: `${EDGE_INSET}px`,
                  top: '0',
                  'background-color': 'var(--color-content-4)',
                  'border-radius': '2px',
                  'pointer-events': 'none',
                  opacity: thumbShown() ? 1 : 0,
                  transition: 'opacity 150ms ease-in-out',
                }
          }
        />
        <Show when={props.getLabel}>
          <div
            class={cn(
              'absolute right-[calc(100%+8px)] -translate-y-1/2 whitespace-nowrap font-mono text-sm text-accent pointer-events-none select-none drop-shadow transition-opacity duration-200 ease-out',
              props.labelClass
            )}
            style={{
              top: `${thumbOffset() + thumbSize() * 0.5}px`,
              opacity: scrollLabelVisible() ? 1 : 0,
            }}
          >
            {props.getLabel?.(scrollOffset())}
          </div>
        </Show>
      </div>
    </Show>
  );
}
