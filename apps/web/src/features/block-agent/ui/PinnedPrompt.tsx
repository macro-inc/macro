/**
 * The latest prompt, pinned over the top of the transcript while the reply
 * below it is read. The pin is the prompt's own bubble: once the bubble
 * scrolls up to the top it sticks there and shrinks into a one-line pill,
 * frame by frame with the scroll, and grows back into place when the reader
 * scrolls up to it or taps the pill. With reduced motion the pill only fades.
 */
import ArrowUpIcon from '@icon/system/regular/arrow-up.svg?component-solid';
import { UserMessageBubbleSurface } from '@ui';
import { createEffect, on, onCleanup } from 'solid-js';
import { pinFrame, pinProgress, type Rect } from '../state/pinned-prompt';

/**
 * Least scroll over which the bubble turns into the pill; a taller bubble
 * takes until its bottom reaches the pill.
 */
const MIN_MORPH_DISTANCE = 56;
/** The bubble's corner radius (`rounded-3xl`). */
const BUBBLE_RADIUS = 24;
/** A tapped pill growing back into the bubble it came from. */
const RETURN_MS = 320;
/** How long a tap waits for the prompt's row to mount before giving up. */
const RETURN_WAIT_MS = 600;

export function PinnedPrompt(props: {
  /** The transcript the pill floats over; holds the prompt's row. */
  container: HTMLElement | undefined;
  /** The prompt row's `data-prompt-row` key. */
  promptKey: string;
  text: string;
  /** The pill's distance from the transcript's top, below any floating header. */
  top: number;
  /** Whether the prompt is above the view, for when its row is not mounted. */
  isAboveView: () => boolean;
  /** Re-measure: the transcript scrolled or re-laid out. */
  layoutTick: () => unknown;
  onSelect: () => void;
  onPinnedChange: (pinned: boolean) => void;
}) {
  let target: HTMLDivElement | undefined;
  let ghost: HTMLButtonElement | undefined;
  let content: HTMLDivElement | undefined;
  let line: HTMLDivElement | undefined;
  let frame = 0;
  let pinned = false;
  // The bubble hidden under the morph, and the one whose content it copies.
  let hiddenBubble: HTMLElement | undefined;
  let copiedBubble: HTMLElement | undefined;
  let returning: { tapped: number; started?: number } | undefined;
  const reducedMotion = window.matchMedia?.('(prefers-reduced-motion: reduce)');

  const schedule = () => {
    if (!frame) frame = requestAnimationFrame(update);
  };

  const showBubble = () => {
    if (hiddenBubble) hiddenBubble.style.visibility = '';
    hiddenBubble = undefined;
  };

  const hideBubble = (bubble: HTMLElement) => {
    if (hiddenBubble === bubble) return;
    showBubble();
    bubble.style.visibility = 'hidden';
    hiddenBubble = bubble;
  };

  // The morph starts as an exact copy of the bubble, laid out at the
  // bubble's width so its text holds still while the shape shrinks over it.
  const copyBubble = (bubble: HTMLElement, width: number) => {
    if (!content) return;
    if (copiedBubble !== bubble) {
      const copy = [...bubble.childNodes].map((node) => node.cloneNode(true));
      for (const node of copy) {
        if (node instanceof Element) {
          node.removeAttribute('id');
          for (const child of node.querySelectorAll('[id]'))
            child.removeAttribute('id');
        }
      }
      content.className = bubble.className;
      content.replaceChildren(...copy);
      copiedBubble = bubble;
    }
    content.style.width = `${width}px`;
  };

  const setPinned = (next: boolean) => {
    if (next === pinned) return;
    pinned = next;
    props.onPinnedChange(next);
  };

  const hide = () => {
    if (ghost) ghost.style.display = 'none';
    showBubble();
    setPinned(false);
  };

  function update(now: number) {
    frame = 0;
    const container = props.container;
    if (!container || !target || !ghost || !content || !line) return;
    const box = container.getBoundingClientRect();
    const pin = relative(target.getBoundingClientRect(), box);
    const bubble = container.querySelector<HTMLElement>(
      `[data-prompt-row="${CSS.escape(props.promptKey)}"] [data-user-message-bubble]`
    );
    const from = bubble
      ? relative(bubble.getBoundingClientRect(), box)
      : undefined;
    let progress = from
      ? pinProgress(
          from.top,
          pin.top,
          Math.max(from.height - pin.height, MIN_MORPH_DISTANCE)
        )
      : Number(props.isAboveView());

    if (reducedMotion?.matches) {
      returning = undefined;
      showBubble();
      content.style.opacity = '0';
      line.style.opacity = '1';
      place(ghost, pin, pin.height / 2, 1);
      ghost.style.display = '';
      ghost.style.opacity = progress >= 1 ? '1' : '0';
      setInteractive(ghost, progress >= 1);
      setPinned(progress >= 1);
      return;
    }
    ghost.style.opacity = '';

    // A tap jumps the transcript back to the prompt; the pill then grows
    // back into the bubble instead of vanishing.
    if (returning) {
      if (!from) {
        if (now - returning.tapped < RETURN_WAIT_MS) {
          progress = 1;
          schedule();
        } else returning = undefined;
      } else {
        returning.started ??= now;
        const t = (now - returning.started) / RETURN_MS;
        if (t >= 1) returning = undefined;
        else {
          progress = Math.max(progress, 1 - (1 - (1 - t) ** 3));
          schedule();
        }
      }
    }

    if (progress <= 0) return hide();
    // Like a sticky header, the bubble stops at the pin's line and shrinks
    // there into the pill rather than rising past it and coming back down.
    const start = from ? { ...from, top: Math.max(from.top, pin.top) } : pin;
    const shape = pinFrame(start, BUBBLE_RADIUS, pin, progress);
    place(ghost, shape.rect, shape.radius, shape.shadowOpacity);
    content.style.opacity = String(shape.contentOpacity);
    line.style.opacity = String(shape.lineOpacity);
    ghost.style.display = '';
    setInteractive(ghost, progress >= 1);
    setPinned(progress >= 1);
    if (bubble && from) {
      copyBubble(bubble, from.width);
      hideBubble(bubble);
    } else showBubble();
  }

  createEffect(
    on(
      [
        () => props.container,
        () => props.promptKey,
        () => props.text,
        () => props.top,
        props.layoutTick,
      ],
      () => {
        copiedBubble = undefined;
        schedule();
      }
    )
  );

  createEffect(
    on(
      () => props.container,
      (container) => {
        if (!container) return;
        container.addEventListener('scroll', schedule, {
          capture: true,
          passive: true,
        });
        const resize = new ResizeObserver(schedule);
        resize.observe(container);
        if (target) resize.observe(target);
        reducedMotion?.addEventListener('change', schedule);
        onCleanup(() => {
          container.removeEventListener('scroll', schedule, { capture: true });
          resize.disconnect();
          reducedMotion?.removeEventListener('change', schedule);
        });
      }
    )
  );

  onCleanup(() => {
    cancelAnimationFrame(frame);
    showBubble();
    if (pinned) props.onPinnedChange(false);
  });

  const pillContent = () => (
    <>
      <ArrowUpIcon class="size-3.5 shrink-0 text-ink-muted" />
      <span class="truncate min-w-0">{props.text}</span>
    </>
  );

  return (
    <div class="pointer-events-none absolute inset-0 z-10 overflow-hidden">
      {/* Where the pill lands, laid out like the bubble: right-aligned in the
          message column, inside the list's own px-2. */}
      <div
        class="absolute inset-x-0 flex justify-center px-2"
        style={{ top: `${props.top}px` }}
        aria-hidden="true"
      >
        <div class="macro-message-width flex w-full min-w-0 justify-end px-4">
          <div
            ref={target}
            class="invisible flex h-9 min-w-0 max-w-[85%] items-center gap-2 px-3.5 text-sm touch:h-10 touch:text-base"
          >
            {pillContent()}
          </div>
        </div>
      </div>
      <UserMessageBubbleSurface>
        <button
          ref={(el) => {
            ghost = el;
            el.style.display = 'none';
          }}
          type="button"
          data-pinned-prompt
          aria-label={`Scroll to the latest prompt: ${props.text}`}
          class="absolute left-0 top-0 overflow-hidden bg-surface text-ink text-left will-change-transform [contain:layout_paint] transition-opacity duration-150 not-touch:hover:overlay-hover not-touch:active:overlay-active"
          onClick={() => {
            returning = { tapped: performance.now() };
            props.onSelect();
            schedule();
          }}
        >
          <div
            ref={content}
            aria-hidden="true"
            inert
            style={{
              position: 'absolute',
              left: '0',
              top: '0',
              margin: '0',
              'max-width': 'none',
              background: 'transparent',
            }}
          />
          <div
            ref={line}
            class="absolute inset-0 flex items-center gap-2 px-3.5 text-sm touch:text-base"
          >
            {pillContent()}
          </div>
        </button>
      </UserMessageBubbleSurface>
    </div>
  );
}

function relative(rect: DOMRect, box: DOMRect): Rect {
  return {
    left: rect.left - box.left,
    top: rect.top - box.top,
    width: rect.width,
    height: rect.height,
  };
}

function place(el: HTMLElement, rect: Rect, radius: number, lift: number) {
  el.style.transform = `translate3d(${rect.left}px, ${rect.top}px, 0)`;
  el.style.width = `${rect.width}px`;
  el.style.height = `${rect.height}px`;
  el.style.borderRadius = `${radius}px`;
  el.style.boxShadow = `0 6px 20px -4px rgb(0 0 0 / ${(0.28 * lift).toFixed(3)})`;
}

function setInteractive(el: HTMLElement, interactive: boolean) {
  el.style.pointerEvents = interactive ? 'auto' : 'none';
  el.tabIndex = interactive ? 0 : -1;
  if (interactive) el.removeAttribute('aria-hidden');
  else el.setAttribute('aria-hidden', 'true');
}
