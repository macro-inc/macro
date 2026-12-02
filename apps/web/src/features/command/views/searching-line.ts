import { createSteadyFlag } from '@core/util/steady-flag';
import {
  type Accessor,
  createEffect,
  createSignal,
  on,
  untrack,
} from 'solid-js';

/** How long the "Searching…" line under listed rows takes to fade in. */
export const SEARCHING_LINE_FADE_MS = 150;
const DELAY_MS = 300;
const HOLD_MS = 500;
// The flag drops a line at once when its search answers within the fade of
// it turning on. This side reads that off the same clock, with slack so such
// a drop is never taken for the end of the hold.
const ANSWERED_EARLY_MS = SEARCHING_LINE_FADE_MS + 50;

const fades = () =>
  typeof Element !== 'undefined' &&
  typeof Element.prototype.animate === 'function' &&
  !(
    typeof window.matchMedia === 'function' &&
    window.matchMedia('(prefers-reduced-motion: reduce)').matches
  );

/**
 * The "Searching…" line under rows already listed while a slower source is
 * still searching. It appears only for a search that takes a while and, once
 * it has faded in, stays long enough to read. A search that answers while the
 * line is still fading in fades it back out from where it got to, so it
 * neither lingers under a finished list nor flashes. Without the fade
 * (reduced motion, no Web Animations), it keeps the full hold instead.
 * @returns `present` while the line is on screen, its fade out included, and
 * `fadeIn` for the line element's ref.
 */
export function createSearchingLine(
  searching: Accessor<boolean>,
  listed: Accessor<boolean>
) {
  const motion = fades();
  const steady = createSteadyFlag(
    searching,
    DELAY_MS,
    HOLD_MS,
    motion ? SEARCHING_LINE_FADE_MS : 0
  );
  const [present, setPresent] = createSignal(false);
  // The direction is kept here: `playbackRate` reads the old rate until the
  // frame after it changes.
  let fade: { animation: Animation; out: boolean } | undefined;
  let steadyAt = 0;
  let answeredEarly = false;
  createEffect(
    on(steady, (shown) => {
      if (!shown) return;
      steadyAt = Date.now();
      answeredEarly = false;
    })
  );
  // Decided when the answer lands, not when the drop runs, which a busy
  // thread can hold back past the end of the fade.
  createEffect(
    on(searching, (running, wasRunning) => {
      if (wasRunning && !running)
        answeredEarly = steady() && Date.now() - steadyAt < ANSWERED_EARLY_MS;
    })
  );
  const remove = () => {
    fade?.animation.cancel();
    fade = undefined;
    setPresent(false);
  };
  createEffect(() => {
    const rows = listed();
    // A line starts only while the search runs; one already up keeps the
    // flag's hold.
    if (steady() && rows && (searching() || untrack(present))) {
      if (fade?.out) {
        fade.animation.updatePlaybackRate(1);
        fade.out = false;
      }
      setPresent(true);
      return;
    }
    // A line whose rows went away goes with them, and one that waited out
    // its hold goes at once.
    if (!rows || !fade || !answeredEarly) return remove();
    if (fade.out) return;
    // A fade still running turns around where it is: unlike `reverse()`, a
    // new rate never rewinds one that has not advanced yet to its end. A
    // finished one does not resume on a new rate, so it is played back from
    // its end.
    if (fade.animation.playState === 'finished') fade.animation.reverse();
    else fade.animation.updatePlaybackRate(-1);
    fade.out = true;
  });
  const fadeIn = (element: HTMLElement) => {
    if (!motion) return;
    // The ref runs before the line is inserted, while it still belongs to the
    // template it was cloned from, whose timeline never runs: an animation
    // started then never plays. Start it once the line is in the page, which
    // is still before it is painted.
    queueMicrotask(() => {
      if (!element.isConnected) return;
      const animation = element.animate([{ opacity: 0 }, { opacity: 1 }], {
        duration: SEARCHING_LINE_FADE_MS,
        easing: 'ease-in',
        fill: 'both',
      });
      const current = { animation, out: false };
      fade = current;
      animation.onfinish = () => {
        if (fade !== current || !current.out) return;
        fade = undefined;
        setPresent(false);
      };
    });
  };
  return { present, fadeIn };
}
