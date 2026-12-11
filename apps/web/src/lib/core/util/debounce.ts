import {
  leadingAndTrailing,
  debounce as solidDebounce,
  throttle as solidThrottle,
} from '@solid-primitives/scheduled';
import {
  createComputed,
  createEffect,
  createSignal,
  on,
  onCleanup,
  untrack,
} from 'solid-js';

export function debounce<T extends (...args: any[]) => any>(
  func: T,
  delay: number
) {
  return solidDebounce(func, delay);
}

/** Calls `func` once, `delay` after the first call of a burst, with the
 * last call's arguments. Unlike a debounce, later calls never postpone it. */
export function throttle<T extends (...args: any[]) => any>(
  func: T,
  delay: number
) {
  return solidThrottle(func, delay);
}

/**
 * Create a debounced view of a signal.
 */
export function debouncedDependent<T>(source: () => T, delay = 300): () => T {
  const [debounced, setDebounced] = createSignal(source());
  const schedule = solidDebounce((v: T) => setDebounced(() => v), delay);
  createEffect(() => schedule(source()));
  onCleanup(() => schedule.clear());
  return debounced;
}

/**
 * A debounced view of a signal that can be brought up to date at once. A key
 * that acts on what the view lists (Enter) calls `flush` first, so it acts on
 * the text on screen without waiting.
 */
export function flushableDebouncedDependent<T>(
  source: () => T,
  delay = 300
): [debounced: () => T, flush: () => void] {
  const [debounced, setDebounced] = createSignal(source());
  const schedule = solidDebounce((v: T) => setDebounced(() => v), delay);
  createEffect(() => schedule(source()));
  onCleanup(() => schedule.clear());
  const flush = () => {
    schedule.clear();
    setDebounced(() => untrack(source));
  };
  return [debounced, flush];
}

/**
 * A view of a signal that holds back changes while they keep coming: a new
 * value shows once the source has kept it for `delay` ms, so a value that
 * changes many times a second shows only where it comes to rest. A source
 * that goes back to the value on show cancels the wait. Unlike
 * {@link debouncedDependent}, the first value after none shows at once, and
 * so does none.
 *
 * `equals` says when two values are the same, so a source that makes a new
 * but equal value does not restart the wait.
 */
export function settledDependent<T>(
  source: () => T | undefined,
  delay: number,
  equals: (a: T, b: T) => boolean = Object.is
): () => T | undefined {
  const [settled, setSettled] = createSignal<T | undefined>();
  /** The value that shows once its wait ends. */
  let waiting: T | undefined;
  const schedule = solidDebounce(() => {
    const value = waiting;
    waiting = undefined;
    setSettled(() => value);
  }, delay);
  const stopWaiting = () => {
    waiting = undefined;
    schedule.clear();
  };
  createComputed(
    on(source, (value) => {
      const shown = untrack(settled);
      if (value === undefined || shown === undefined) {
        stopWaiting();
        setSettled(() => value);
      } else if (equals(value, shown)) {
        stopWaiting();
      } else if (waiting === undefined || !equals(value, waiting)) {
        waiting = value;
        schedule();
      }
    })
  );
  onCleanup(stopWaiting);
  return settled;
}

/**
 * Create a throttled view of a signal. Updates immediately on the first change,
 * then skips intermediate values during the cooldown period, catching the last
 * value at the trailing edge.
 */
export function throttledDependent<T>(source: () => T, delay = 150): () => T {
  const [throttled, setThrottled] = createSignal(source());
  const schedule = leadingAndTrailing(
    solidThrottle,
    (v: T) => setThrottled(() => v),
    delay
  );
  createEffect(() => schedule(source()));
  onCleanup(() => schedule.clear());
  return throttled;
}

/**
 * Create a lagged-on-true signal. A debounced view that is only debounced on
 * the leading edge. In the examples below (_) is the false state and (#) is the
 * true state. Signal B is a laggedGate on Signal A.
 *
 * Signal A ______##############__________
 * Signal B _____________#######__________
 *
 * @param source a boolean signal
 * @param delay the delay time in ms
 * @returns a derived signal
 */
function _laggedGate(source: () => boolean, delay = 300): () => boolean {
  const [follow, setFollow] = createSignal(source());
  const up = solidDebounce(() => setFollow(true), delay);
  createEffect(() => {
    const s = source();
    if (s) {
      up();
    } else {
      up.clear();
      setFollow(false);
    }
  });
  return follow;
}

/**
 * Create a cold-start lagged gate. Like {@link laggedGate} but always starts
 * `false`, even when the source is already `true` at creation time. The gate
 * opens only after the source has been continuously `true` for `delay` ms.
 * If the owning scope is disposed (e.g. component unmounts) before the delay
 * elapses the pending timer is cancelled and the gate never opens.
 *
 * Signal A ##############__________######
 * Signal B _______#######________________
 *
 * @param source a boolean signal
 * @param delay the delay time in ms
 * @returns a derived signal
 */
export function deferredGate(
  source: () => boolean,
  delay = 300
): () => boolean {
  const [follow, setFollow] = createSignal(false);
  const up = solidDebounce(() => setFollow(true), delay);
  createEffect(() => {
    if (source()) {
      up();
    } else {
      up.clear();
      setFollow(false);
    }
  });
  onCleanup(() => up.clear());
  return follow;
}

/**
 * Create a sticky-on-true signal. A debounced view that is only debounced on
 * the falling edge. In the examples below (_) is the false state and (#) is the
 * true state. Signal B is a stickyGate on Signal A.
 *
 * Signal A ______##############__________
 * Signal B ______###################_____
 *
 * @param source a boolean signal
 * @param delay the delay time in ms
 * @returns a derived signal
 */
export function stickyGate(source: () => boolean, delay = 300): () => boolean {
  const [follow, setFollow] = createSignal(source());
  const down = solidDebounce(() => setFollow(false), delay);
  createEffect(() => {
    const s = source();
    if (s) {
      down.clear();
      setFollow(true);
    } else {
      down();
    }
  });
  onCleanup(() => down.clear());
  return follow;
}
