import { createRenderQueue } from '@app/lib/utils/create-render-queue';
import { batch, onCleanup, onMount } from 'solid-js';
import { createStore } from 'solid-js/store';

/** How close a card comes to the viewport before its body is queued. */
const REVEAL_MARGIN = '400px 0px';
/** How far a body scrolls from the viewport before it is released. */
const RELEASE_MARGIN = '200% 0px';

/**
 * Mounts each file body as its card approaches the stack viewport, and, in a
 * large stack, releases it again once it has scrolled far away. A released
 * body leaves its measured height behind, so the page keeps its length and
 * later cards keep their positions.
 */
export function createDiffReveal(
  scroller: () => HTMLElement,
  options: {
    /** Bodies the host is holding in place, such as the file being jumped to. */
    keep: (path: string) => boolean;
    /** Whether far bodies are released; a small stack keeps every body. */
    release: () => boolean;
  }
) {
  const queue = createRenderQueue();
  const [state, setState] = createStore<{
    mounted: Record<string, boolean>;
    heights: Record<string, number>;
    /** Cards within the reveal margin, whose placeholder may be seen. */
    near: Record<string, boolean>;
  }>({ mounted: {}, heights: {}, near: {} });
  const cards = new Map<string, HTMLElement>();
  const bodies = new Map<string, HTMLElement>();
  // Bodies the person has interacted with: a selection, a focused control or
  // a reply being written stays mounted.
  const pinned = new Set<string>();
  const requested = new Set<string>();
  let nearObserver: IntersectionObserver | undefined;
  let farObserver: IntersectionObserver | undefined;

  // A body that mounts while its card is already far away, or that was held
  // when its card crossed the margin, gets no crossing of its own; observing
  // its card again reports where it is now.
  const recheck = (path: string) => {
    const card = cards.get(path);
    if (!card || !farObserver) return;
    farObserver.unobserve(card);
    farObserver.observe(card);
  };
  const mount = (path: string) => {
    queue.enqueue(path, () => {
      requested.delete(path);
      setState('mounted', path, true);
      recheck(path);
    });
  };
  // Measure every leaving body before unmounting any, so one layout serves
  // the whole batch instead of one per body.
  const release = (paths: string[]) => {
    const leaving = paths.flatMap((path) => {
      if (!options.release() || !state.mounted[path]) return [];
      if (pinned.has(path) || options.keep(path)) return [];
      return [
        { path, height: bodies.get(path)?.getBoundingClientRect().height },
      ];
    });
    if (leaving.length === 0) return;
    batch(() => {
      for (const { path, height } of leaving) {
        if (height !== undefined) setState('heights', path, height);
        setState('mounted', path, false);
      }
    });
  };

  // Only vertical distance releases a body. A hidden tab (no box) and a phone
  // pager's side page (clipped beside the viewport) keep theirs, as they did
  // before release existed, so switching tabs never re-renders the diffs.
  const farAway = (entry: IntersectionObserverEntry) => {
    const box = entry.boundingClientRect;
    const range = entry.rootBounds;
    if (entry.isIntersecting || !range) return false;
    if (box.width === 0 && box.height === 0) return false;
    return box.bottom < range.top || box.top > range.bottom;
  };

  onMount(() => {
    // Older webviews mount every body through the queue and keep them all.
    if (typeof IntersectionObserver === 'undefined') {
      for (const path of cards.keys()) mount(path);
      return;
    }
    const pathOf = (entry: IntersectionObserverEntry) =>
      entry.target instanceof HTMLElement ? entry.target.dataset.path : '';
    nearObserver = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          const path = pathOf(entry);
          if (!path) continue;
          setState('near', path, entry.isIntersecting);
          // A fast scroll carries cards past before their turn in the queue.
          if (!entry.isIntersecting) {
            if (!requested.has(path)) queue.cancel(path);
            continue;
          }
          if (!state.mounted[path]) mount(path);
        }
      },
      { root: scroller(), rootMargin: REVEAL_MARGIN }
    );
    farObserver = new IntersectionObserver(
      (entries) =>
        release(
          entries.flatMap((entry) => {
            const path = pathOf(entry);
            return path && farAway(entry) ? [path] : [];
          })
        ),
      { root: scroller(), rootMargin: RELEASE_MARGIN }
    );
    for (const card of cards.values()) {
      nearObserver.observe(card);
      farObserver.observe(card);
    }
  });
  onCleanup(() => {
    nearObserver?.disconnect();
    farObserver?.disconnect();
  });

  return {
    visible: (path: string) => state.mounted[path] === true,
    /** The body's last measured height, while it is released. */
    height: (path: string): number | undefined => state.heights[path],
    /** Whether the card is within the reveal margin, about to mount. */
    near: (path: string) => state.near[path] === true,
    recheck,
    /** Queues a body regardless of where its card is, such as a selected file. */
    reveal(path: string) {
      requested.add(path);
      mount(path);
    },
    /** Keeps a body mounted after the person interacts with it. */
    pin: (path: string) => pinned.add(path),
    card: (path: string) => cards.get(path),
    cards: () => [...cards.values()],
    register(path: string, element: HTMLElement) {
      cards.set(path, element);
      nearObserver?.observe(element);
      farObserver?.observe(element);
      if (typeof IntersectionObserver === 'undefined') mount(path);
      onCleanup(() => {
        cards.delete(path);
        pinned.delete(path);
        nearObserver?.unobserve(element);
        farObserver?.unobserve(element);
      });
    },
    registerBody(path: string, element: HTMLElement) {
      bodies.set(path, element);
      onCleanup(() => {
        if (bodies.get(path) === element) bodies.delete(path);
      });
    },
  };
}
