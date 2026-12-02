import { createSteadyFlag } from '@core/util/steady-flag';
import { type Accessor, createEffect, createSignal } from 'solid-js';

/** How long the "Searching…" line under listed rows takes to fade in. */
export const SEARCHING_LINE_FADE_MS = 150;

const prefersReducedMotion = () =>
  typeof window.matchMedia === 'function' &&
  window.matchMedia('(prefers-reduced-motion: reduce)').matches;

/**
 * The "Searching…" line under rows already listed while a slower source is
 * still searching. It appears only for a search that takes a while and, once
 * it has faded in, stays long enough to read. A search that answers while the
 * line is still fading in fades it back out from where it got to, so it
 * neither lingers under a finished list nor flashes.
 * @returns `present` while the line is on screen, its fade out included, and
 * `fadeIn` for the line element's ref.
 */
export function createSearchingLine(
  searching: Accessor<boolean>,
  listed: Accessor<boolean>
) {
  const motion = !prefersReducedMotion();
  const steady = createSteadyFlag(
    searching,
    undefined,
    undefined,
    motion ? SEARCHING_LINE_FADE_MS : 0
  );
  const [present, setPresent] = createSignal(false);
  let fade: Animation | undefined;
  createEffect(() => {
    const shown = steady() && listed();
    const running = fade?.playState === 'running' ? fade : undefined;
    if (shown) {
      if (running && running.playbackRate < 0) running.reverse();
      setPresent(true);
      return;
    }
    // A fade still waiting for its first frame has not shown the line yet;
    // reversed, it would play back from fully shown.
    if (running?.pending) running.cancel();
    if (running?.playState !== 'running') setPresent(false);
    else if (running.playbackRate > 0) running.reverse();
  });
  const fadeIn = (element: HTMLElement) => {
    if (!motion || typeof element.animate !== 'function') return;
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
      fade = animation;
      animation.onfinish = () => {
        if (animation.playbackRate < 0) setPresent(false);
      };
    });
  };
  return { present, fadeIn };
}
