/**
 * Reordering slides by touch, as PowerPoint and Google Slides do on phones
 * and tablets: a finger held still on a thumbnail picks the slide up, and
 * moving it shows where it will drop, scrolling the list near its ends;
 * lifting it moves the slide there. A finger that moves first scrolls the
 * list instead. The list's HTML drag and drop is for the mouse: browsers
 * that start it from a long press (iPadOS) are told not to for touch.
 */

import { hapticImpact } from '@core/mobile/haptics';
import { onCleanup, onMount } from 'solid-js';

/** A still finger held this long (ms) picks the slide up. */
const HOLD_MS = 400;
/** A finger that moves this far (CSS px) before then is scrolling. */
const SLOP = 10;
/** A carried slide this close (CSS px) to the list's end scrolls it. */
const EDGE = 40;
const EDGE_STEP = 12;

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
  /** The last press on the list was a finger (its HTML drag is refused). */
  let touchPress = false;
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
    if (own.has(e)) return;
    touchPress = e.pointerType === 'touch';
    if (!touchPress || !options.enabled()) return;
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
        hapticImpact('medium');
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
    // Near either end, the list scrolls so far slides can be reached, along
    // the way it overflows: a filmstrip across, the sorter's grid down.
    const list = options.list();
    const box = list.getBoundingClientRect();
    if (list.scrollWidth > list.clientWidth) {
      if (e.clientX < box.left + EDGE) list.scrollBy(-EDGE_STEP, 0);
      else if (e.clientX > box.right - EDGE) list.scrollBy(EDGE_STEP, 0);
    } else if (e.clientY < box.top + EDGE) list.scrollBy(0, -EDGE_STEP);
    else if (e.clientY > box.bottom - EDGE) list.scrollBy(0, EDGE_STEP);
    // Between thumbnails the last place shown stands.
    const at = dropAt(e.clientX, e.clientY);
    if (at !== null) options.over(at);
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
    // The browser took the touch: nothing more comes from this finger.
    release();
  };

  // While a slide is carried the finger must not scroll the list.
  const onTouchMove = (e: TouchEvent) => {
    if (carrying) e.preventDefault();
  };
  // Android raises the native menu on a long press: not while held here.
  const onContextMenu = (e: Event) => {
    if (!held && !carrying) return;
    e.preventDefault();
    e.stopPropagation();
  };
  // A press by a finger reorders here, not by the list's HTML drag.
  const onDragStart = (e: DragEvent) => {
    if (touchPress) e.preventDefault();
  };

  onMount(() => {
    const list = options.list();
    list.addEventListener('pointerdown', onPointerDown);
    list.addEventListener('pointermove', onPointerMove);
    list.addEventListener('pointerup', onPointerUp);
    list.addEventListener('pointercancel', onPointerCancel);
    list.addEventListener('touchmove', onTouchMove, { passive: false });
    list.addEventListener('contextmenu', onContextMenu, { capture: true });
    list.addEventListener('dragstart', onDragStart, { capture: true });
    onCleanup(() => {
      release();
      list.removeEventListener('pointerdown', onPointerDown);
      list.removeEventListener('pointermove', onPointerMove);
      list.removeEventListener('pointerup', onPointerUp);
      list.removeEventListener('pointercancel', onPointerCancel);
      list.removeEventListener('touchmove', onTouchMove);
      list.removeEventListener('contextmenu', onContextMenu, { capture: true });
      list.removeEventListener('dragstart', onDragStart, { capture: true });
    });
  });
}
