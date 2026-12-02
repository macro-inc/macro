import { createSteadyFlag } from '@core/util/steady-flag';
import { type Accessor, createEffect, createSignal } from 'solid-js';

/** How long the "Searching…" line under listed rows takes to fade in. */
export const SEARCHING_LINE_FADE_MS = 150;
const DELAY_MS = 300;
const HOLD_MS = 500;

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
  // The direction is kept here: `playbackRate` reads the old one until the
  // frame after `reverse()`.
  let fade: { animation: Animation; out: boolean; at: number } | undefined;
  const remove = () => {
    fade?.animation.cancel();
    fade = undefined;
    setPresent(false);
  };
  createEffect(() => {
    const rows = listed();
    if (steady() && rows) {
      if (fade?.out) {
        fade.animation.reverse();
        fade.out = false;
      }
      setPresent(true);
      return;
    }
    // A line whose rows went away goes with them.
    if (!rows) return remove();
    if (fade?.out) return;
    // A fade that has not advanced yet has not shown the line; reversed from
    // its start, it would rewind to the end and play back from fully shown.
    if (!fade || Number(fade.animation.currentTime ?? 0) <= 0) return remove();
    // Before the hold could have run out, the flag dropped the line for an
    // answer inside its fade; a busy thread can run that drop after the fade
    // has finished. Either way it fades back out. Past that, the hold ran out
    // and the line goes at once.
    if (performance.now() - fade.at >= HOLD_MS - SEARCHING_LINE_FADE_MS)
      return remove();
    fade.animation.reverse();
    fade.out = true;
  });
  const fadeIn = (element: HTMLElement) => {
    if (!motion) return;
    // The ref runs before the line is inserted, while it still belongs to the
    // template it was cloned from, whose timeline never runs: an animation
    // started then never plays, and reversing it throws. Start it once the
    // line is in the page, which is still before it is painted.
    queueMicrotask(() => {
      if (!element.isConnected) return;
      const animation = element.animate([{ opacity: 0 }, { opacity: 1 }], {
        duration: SEARCHING_LINE_FADE_MS,
        easing: 'ease-in',
        fill: 'both',
      });
      const current = { animation, out: false, at: performance.now() };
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
