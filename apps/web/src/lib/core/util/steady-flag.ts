import { type Accessor, createEffect, createSignal, onCleanup } from 'solid-js';

/** A steadied view of a transient state, for status text that must not flash.
 * It turns on only after `source` has stayed on for `delay`, and once on it
 * stays on for at least `hold`, however briefly `source` goes off. A blocked
 * thread does not count as `source` staying on. `opening` is for a status
 * that fades in over that long: one that `source` turns off while it is still
 * opening turns off at once, for the caller to fade back out, instead of
 * holding under an answer that has already landed. */
export function createSteadyFlag(
  source: Accessor<boolean>,
  delay = 300,
  hold = 500,
  opening = 0
): Accessor<boolean> {
  const [steady, setSteady] = createSignal(false);
  let shownAt = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const schedule = (action: () => void, wait: number) => {
    clearTimeout(timer);
    timer = setTimeout(action, Math.max(0, wait));
  };
  const turnOn = () => {
    shownAt = Date.now();
    setSteady(true);
  };
  createEffect(() => {
    if (source()) {
      if (steady()) {
        clearTimeout(timer);
        return;
      }

      // If the thread was blocked while the delay ran out, whatever turns
      // `source` off is queued behind this timer. Turning on from a second
      // timer lets it run first; the effect cancels that timer if it does.
      schedule(() => schedule(turnOn, 0), delay);
      return;
    }
    if (!steady()) {
      clearTimeout(timer);
      return;
    }
    const shownFor = Date.now() - shownAt;
    schedule(() => setSteady(false), shownFor < opening ? 0 : hold - shownFor);
  });
  onCleanup(() => clearTimeout(timer));
  return steady;
}
