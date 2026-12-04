import { createSteadyFlag } from '@core/util/steady-flag';
import { type Accessor, createEffect, createSignal, untrack } from 'solid-js';

/** How long the "Searching…" line under listed rows takes to fade in. */
export const SEARCHING_LINE_FADE_MS = 150;

const fades = () =>
  typeof Element !== 'undefined' &&
  typeof Element.prototype.animate === 'function' &&
  typeof ResizeObserver === 'function' &&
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
  const [present, setPresent] = createSignal(false);
  // The direction is kept here: `playbackRate` reads the old rate until the
  // frame after it changes. `outAt` is when it was turned to fade back out.
  // `since` is when the frame the fade started on had laid the line out,
  // `frame` what reports it.
  let fade:
    | {
        animation: Animation;
        frame: ResizeObserver;
        since?: number;
        outAt?: number;
      }
    | undefined;
  // Whether the line is still fading in, timed from the frame its fade started
  // on. The fade plays on the compositor from that frame, while a busy main
  // thread can report it not started yet, so neither the time `animate()` was
  // called nor the animation's own state tells. A line not yet painted counts.
  const fadingIn = () =>
    fade?.since === undefined ||
    Date.now() - fade.since < SEARCHING_LINE_FADE_MS;
  // A search answered while the line fades in, or in a hidden tab, drops the
  // flag at once, as the line goes then too, so the next search waits out the
  // delay again instead of bringing the line back.
  const steady = createSteadyFlag(
    searching,
    undefined,
    undefined,
    () => document.hidden || (motion && fadingIn())
  );
  const remove = () => {
    fade?.animation.cancel();
    fade?.frame.disconnect();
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
      if (fade?.outAt !== undefined) {
        turn(fade.animation, 1);
        // It fades in again from where its fade back had reached, so it is
        // timed as if it had started that long ago.
        const now = Date.now();
        const reached = Math.min(
          SEARCHING_LINE_FADE_MS,
          fade.outAt - (fade.since ?? fade.outAt)
        );
        fade.since = now - Math.max(0, reached - (now - fade.outAt));
        fade.outAt = undefined;
      }
      setPresent(true);
      return;
    }
    // A line starts only while the search runs, never under rows the answer
    // brought.
    if (!untrack(present)) return;
    // A hidden tab paints nothing and may run no frames for a fade to end on.
    if (document.hidden) return remove();
    if (fade?.outAt !== undefined) return;
    // Answered while the line was still fading in (its rows can be listed
    // after the flag turned on): it fades back out now, whatever the flag
    // does. Not yet painted, it simply goes.
    if (motion && fadingIn()) {
      if (fade?.since === undefined) return remove();
      turn(fade.animation, -1);
      fade.outAt = Date.now();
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
      // The fade starts on the next frame, which reports the line's size once
      // style and layout are done, just before it paints.
      const frame = new ResizeObserver(() => {
        frame.disconnect();
        current.since = Date.now();
      });
      const current: NonNullable<typeof fade> = { animation, frame };
      fade = current;
      frame.observe(element);
      animation.onfinish = () => {
        if (fade !== current || current.outAt === undefined) return;
        frame.disconnect();
        fade = undefined;
        setPresent(false);
      };
    });
  };
  return { present, fadeIn };
}
