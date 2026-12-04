/**
 * Reordering slides by touch, as PowerPoint and Google Slides do on phones
 * and tablets: a finger held still on a thumbnail picks the slide up, and
 * moving it shows where it will drop; lifting it moves the slide there. A
 * finger that moves first scrolls the list instead. (HTML drag and drop,
 * which the mouse uses, never starts from touch.)
 */

import { onCleanup, onMount } from 'solid-js';

/** A still finger held this long (ms) picks the slide up. */
const HOLD_MS = 400;
/** A finger that moves this far (CSS px) before then is scrolling. */
const SLOP = 10;

export function createTouchReorder(options: {
  /** The element holding the thumbnails (`[data-slide-index]` items). */
  list: () => HTMLElement;
  /** Thumbnails run across (a filmstrip or grid) rather than down. */
  across: () => boolean;
  enabled: () => boolean;
  /** Picks up the slide at `index`. */
  start: (index: number) => void;
  /** The drop position the finger is over (before the slide now there). */
  over: (at: number | null) => void;
  /** Drops at the position last given to `over`. */
  drop: () => void;
  /** Ends a pick-up without moving anything. */
  cancel: () => void;
}) {
  let held: {
    pointer: number;
    x: number;
    y: number;
    item: HTMLElement;
    timer: ReturnType<typeof setTimeout>;
  } | null = null;
  let carrying = false;
  /** Events this primitive dispatched, which its listeners let through. */
  const own = new WeakSet<Event>();

  const release = () => {
    if (held) clearTimeout(held.timer);
    held = null;
    if (carrying) {
      carrying = false;
      options.cancel();
    }
  };

  /** The drop position under a client point. */
  const dropAt = (x: number, y: number): number | null => {
    const el = document
      .elementFromPoint(x, y)
      ?.closest<HTMLElement>('[data-slide-index]');
    if (!el || !options.list().contains(el)) return null;
    const index = Number(el.dataset.slideIndex);
    const rect = el.getBoundingClientRect();
    const before = options.across()
      ? x < rect.left + rect.width / 2
      : y < rect.top + rect.height / 2;
    return before ? index : index + 1;
  };

  const onPointerDown = (e: PointerEvent) => {
    if (own.has(e) || e.pointerType !== 'touch' || !options.enabled()) return;
    const item = (e.target as HTMLElement).closest<HTMLElement>(
      '[data-slide-index]'
    );
    if (!item) return;
    release();
    const pointer = e.pointerId;
    held = {
      pointer,
      x: e.clientX,
      y: e.clientY,
      item,
      timer: setTimeout(() => {
        if (!held) return;
        carrying = true;
        options.start(Number(item.dataset.slideIndex));
        options.over(dropAt(held.x, held.y));
        // The list's long-press menu is for a finger that stays put without
        // picking anything up: tell it this press ended.
        const cancel = new PointerEvent('pointercancel', {
          bubbles: true,
          pointerId: pointer,
          pointerType: 'touch',
        });
        own.add(cancel);
        item.dispatchEvent(cancel);
      }, HOLD_MS),
    };
  };

  const onPointerMove = (e: PointerEvent) => {
    if (own.has(e) || !held || e.pointerId !== held.pointer) return;
    if (!carrying) {
      if (Math.hypot(e.clientX - held.x, e.clientY - held.y) >= SLOP) release();
      return;
    }
    held.x = e.clientX;
    held.y = e.clientY;
    options.over(dropAt(e.clientX, e.clientY));
  };

  const onPointerUp = (e: PointerEvent) => {
    if (own.has(e) || !held || e.pointerId !== held.pointer) return;
    if (carrying) {
      carrying = false;
      clearTimeout(held.timer);
      held = null;
      options.drop();
      return;
    }
    release();
  };

  const onPointerCancel = (e: PointerEvent) => {
    if (own.has(e)) return;
    // A cancel while carrying is the browser giving up the touch; the
    // touchmove guard below keeps it from scrolling, so only drop the hold.
    if (!carrying) release();
  };

  // While a slide is carried the finger must not scroll the list.
  const onTouchMove = (e: TouchEvent) => {
    if (carrying) e.preventDefault();
  };

  onMount(() => {
    const list = options.list();
    list.addEventListener('pointerdown', onPointerDown);
    list.addEventListener('pointermove', onPointerMove);
    list.addEventListener('pointerup', onPointerUp);
    list.addEventListener('pointercancel', onPointerCancel);
    list.addEventListener('touchmove', onTouchMove, { passive: false });
    onCleanup(() => {
      release();
      list.removeEventListener('pointerdown', onPointerDown);
      list.removeEventListener('pointermove', onPointerMove);
      list.removeEventListener('pointerup', onPointerUp);
      list.removeEventListener('pointercancel', onPointerCancel);
      list.removeEventListener('touchmove', onTouchMove);
    });
  });
}
