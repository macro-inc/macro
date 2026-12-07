import {
  type Accessor,
  createContext,
  createEffect,
  createMemo,
  onCleanup,
  untrack,
  useContext,
} from 'solid-js';

/**
 * Whether a pane is on screen. With desktop tabs, a background tab's panes
 * stay mounted in a CSS-hidden layer of the same document, so the browser's
 * background-tab throttling never applies to them: their JS runs at full
 * rate. Render leaves read this to stop work nobody can see.
 */
export type PaneActivity = {
  /**
   * The pane's layer is the live tab. Correctness checks (read marks, view
   * records, presence) read this; it ignores the suspend flag.
   */
  shown: Accessor<boolean>;
  /**
   * Render work may run. False only while parked and `desktop-tabs-suspend`
   * is on; performance holds read this.
   */
  live: Accessor<boolean>;
  /** Keeps the pane's tab mounted (no idle discard) while `busy` is true. */
  keepMounted: (busy: Accessor<boolean>) => void;
};

const ALWAYS = () => true;

/** Outside desktop tabs (web, mobile, popovers) every pane is live. */
export const PaneActivityContext = createContext<PaneActivity>({
  shown: ALWAYS,
  live: ALWAYS,
  keepMounted: () => {},
});

/**
 * Whether render work in this pane may run. Hold at render leaves only, never
 * at stores, queries, or session state: data keeps syncing while parked, and
 * a held leaf catches up in one batch when its tab shows again.
 */
export const usePaneLive = (): Accessor<boolean> =>
  useContext(PaneActivityContext).live;

/** Whether this pane is on screen, regardless of the suspend flag. */
export const usePaneShown = (): Accessor<boolean> =>
  useContext(PaneActivityContext).shown;

/** Keeps this pane's tab from idle discard while `busy` (a running turn, a call). */
export function keepPaneMounted(busy: Accessor<boolean>): void {
  useContext(PaneActivityContext).keepMounted(busy);
}

const UNSET: unique symbol = Symbol('unset');

/**
 * `source`'s value, held at its last value while the pane is parked. A held
 * accessor doesn't track `source` then, so nothing downstream re-runs; it
 * catches up once, with the latest value, when the pane shows again.
 */
export function holdWhileParked<T>(
  source: Accessor<T>,
  live: Accessor<boolean> = usePaneLive()
): Accessor<T> {
  const held = createMemo<T | typeof UNSET>(
    (previous) => (live() || previous === UNSET ? source() : previous),
    UNSET
  );

  return () => held() as T;
}

/** `setInterval` that stops while the pane is parked and runs `fn` once on show. */
export function createLiveInterval(
  fn: () => void,
  ms: number,
  live: Accessor<boolean> = usePaneLive()
): void {
  // Mounted parked, it ticks once on its first show too.
  let missed = !untrack(live);
  createEffect(() => {
    if (!live()) return;
    if (missed) {
      missed = false;
      untrack(fn);
    }
    const timer = setInterval(fn, ms);
    onCleanup(() => {
      clearInterval(timer);
      missed = true;
    });
  });
}

/**
 * Runs `setup` (effects, listeners, rAF loops) only while the pane is live,
 * disposing what it created when the pane parks and running it again on show.
 */
export function whileLive(
  setup: () => void,
  live: Accessor<boolean> = usePaneLive()
): void {
  createEffect(() => {
    if (live()) untrack(setup);
  });
}
