import { createSteadyFlag } from '@core/util/steady-flag';
import { type Accessor, createEffect, createSignal, untrack } from 'solid-js';

/** How long the "Searching…" line under listed rows takes to fade in. */
export const SEARCHING_LINE_FADE_MS = 150;

const fades = () =>
  typeof Element !== 'undefined' &&
  typeof Element.prototype.animate === 'function' &&
  !(
    typeof window.matchMedia === 'function' &&
    window.matchMedia('(prefers-reduced-motion: reduce)').matches
  );

/** Plays a fade the other way from where it is. A running one takes a new
 * rate, which never rewinds it: `reverse()` on a fade that has not advanced
 * yet jumps to its far end. A finished one does not resume on a new rate, so
 * `reverse()` plays it back from the end it reached. */
const turn = (animation: Animation, rate: 1 | -1) => {
  if (animation.playState === 'finished') animation.reverse();
  else animation.updatePlaybackRate(rate);
};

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
  // With the fade, a search answered within it drops the flag at once, so the
  // next search waits out the delay again instead of bringing the line back.
  const steady = createSteadyFlag(
    searching,
    undefined,
    undefined,
    motion ? SEARCHING_LINE_FADE_MS : 0
  );
  const [present, setPresent] = createSignal(false);
  // The direction is kept here: `playbackRate` reads the old rate until the
  // frame after it changes.
  let fade: { animation: Animation; out: boolean } | undefined;
  const remove = () => {
    fade?.animation.cancel();
    fade = undefined;
    setPresent(false);
  };
  createEffect(() => {
    const rows = listed();
    const running = searching();
    const on = steady();
    // A line whose rows went away goes with them.
    if (!rows) return remove();
    if (on && running) {
      if (fade?.out) {
        turn(fade.animation, 1);
        fade.out = false;
      }
      setPresent(true);
      return;
    }
    // A line starts only while the search runs, never under rows the answer
    // brought.
    if (!untrack(present) || fade?.out) return;
    // Answered while the line was still fading in, by its fade's own progress
    // (its rows can be listed after the flag turned on, and a busy thread can
    // hold off the fade's first frame): it fades back out now, whatever the
    // flag does. Not yet started, it was never painted.
    if (motion && (!fade || fade.animation.playState !== 'finished')) {
      if (!fade) return remove();
      turn(fade.animation, -1);
      fade.out = true;
      return;
    }
    // A line that has faded in keeps the flag's hold, then goes at once.
    if (!on) remove();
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
