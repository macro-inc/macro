import {
  type Accessor,
  createEffect,
  createSignal,
  onCleanup,
  untrack,
} from 'solid-js';

/** A steadied view of a transient state, for status text that must not flash.
 * It turns on only after `source` has stayed on for `delay`, and once on it
 * stays on for at least `hold`, however briefly `source` goes off. A blocked
 * thread does not count as `source` staying on. `opening` is for a status
 * that fades in: when `source` turns off while `opening()` says the status is
 * still fading in, the flag turns off at once, for the caller to fade it back
 * out, instead of holding under an answer that has already landed. */
export function createSteadyFlag(
  source: Accessor<boolean>,
  delay = 300,
  hold = 500,
  opening?: () => boolean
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
    schedule(
      () => setSteady(false),
      opening && untrack(opening) ? 0 : hold - (Date.now() - shownAt)
    );
  });
  onCleanup(() => clearTimeout(timer));
  return steady;
}
