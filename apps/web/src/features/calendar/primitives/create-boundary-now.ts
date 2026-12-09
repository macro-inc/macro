import {
  type Accessor,
  createEffect,
  createSignal,
  onCleanup,
  onMount,
} from 'solid-js';

/**
 * The current time, read again only when it passes one of `boundaries` (ms)
 * and when the tab comes back, so what depends on it changes at those
 * moments and never in between.
 */
export function createBoundaryNow(
  boundaries: Accessor<readonly number[]>
): Accessor<Date> {
  const [now, setNow] = createSignal(new Date());
  createEffect(() => {
    const current = now().getTime();
    const next = boundaries().reduce<number | undefined>(
      (soonest, at) =>
        at > current && (soonest === undefined || at < soonest) ? at : soonest,
      undefined
    );
    if (next === undefined) return;
    // Measured from the clock, not `current`: boundaries can change long
    // after the last read. Timers clamp at about 24.8 days; a later boundary
    // is read on the way.
    const timer = setTimeout(
      () => setNow(new Date()),
      Math.min(Math.max(next - Date.now(), 0), 2 ** 31 - 1)
    );
    onCleanup(() => clearTimeout(timer));
  });
  onMount(() => {
    const refresh = () => {
      if (document.visibilityState === 'visible') setNow(new Date());
    };
    document.addEventListener('visibilitychange', refresh);
    onCleanup(() => document.removeEventListener('visibilitychange', refresh));
  });
  return now;
}
