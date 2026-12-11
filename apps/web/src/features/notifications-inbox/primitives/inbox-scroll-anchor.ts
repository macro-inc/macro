import {
  type Accessor,
  createComputed,
  createEffect,
  on,
  onCleanup,
} from 'solid-js';

/** Frames a visible row is held in place after a live change above it. */
const ANCHOR_HOLD_FRAMES = 12;
const CARDS = '[data-notification-row],[data-stack-item]';

export type FrameScheduler = {
  request: (callback: () => void) => number;
  cancel: (handle: number) => void;
};

const ANIMATION_FRAMES: FrameScheduler = {
  request: (callback) => requestAnimationFrame(callback),
  cancel: (handle) => cancelAnimationFrame(handle),
};

/**
 * The card `id` in this list. Another split's Notifications lists the same
 * cards under the same ids, and scrolling this list never moves those.
 */
function cardIn(container: HTMLElement, id: string) {
  for (const card of container.querySelectorAll(CARDS)) {
    if (card.id === id) return card;
  }
  return undefined;
}

/**
 * A live change above what's being read shouldn't move it: note where the
 * first visible row is before `items` change, and put it back after. At the
 * top of the list new cards simply appear.
 */
export function createInboxScrollAnchor(
  items: Accessor<unknown>,
  viewport: Accessor<HTMLElement | undefined>,
  frames: FrameScheduler = ANIMATION_FRAMES
) {
  let anchor: { id: string; top: number } | undefined;
  createComputed(
    on(
      items,
      () => {
        anchor = undefined;
        const container = viewport();
        if (!container || container.scrollTop <= 0) return;
        const edge = container.getBoundingClientRect().top;
        for (const card of container.querySelectorAll(CARDS)) {
          const { top, bottom } = card.getBoundingClientRect();
          if (bottom > edge) {
            anchor = { id: card.id, top };
            return;
          }
        }
      },
      { defer: true }
    )
  );
  createEffect(
    on(
      items,
      () => {
        const noted = anchor;
        const container = viewport();
        if (!noted || !container) return;
        // A new card is measured a moment after it mounts, so hold the row
        // in place for a few frames rather than correcting once.
        let left = ANCHOR_HOLD_FRAMES;
        let frame = frames.request(function hold() {
          const card = cardIn(container, noted.id);
          if (!card) return;
          container.scrollTop += card.getBoundingClientRect().top - noted.top;
          left -= 1;
          if (left > 0) frame = frames.request(hold);
        });
        onCleanup(() => frames.cancel(frame));
      },
      { defer: true }
    )
  );
}
