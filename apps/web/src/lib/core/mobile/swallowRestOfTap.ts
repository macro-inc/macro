/**
 * Keeps the rest of a tap from pressing what is under the finger once the
 * layer it landed on has gone. A browser sends a tap's mouse events and click
 * after its pointerup, by which time a menu or sheet that acted on that
 * pointerup may have closed, or moved what sat under it. Swallow them until
 * the tap's click, the next pointerdown or a key press.
 */
export function swallowRestOfTap() {
  const listening = new AbortController();
  const swallow = (event: Event) => {
    if (!event.isTrusted) return;
    event.preventDefault();
    event.stopPropagation();
    if (event.type === 'click') listening.abort();
  };
  for (const type of ['pointerup', 'mousedown', 'mouseup', 'click'])
    window.addEventListener(type, swallow, {
      capture: true,
      signal: listening.signal,
    });
  for (const type of ['pointerdown', 'keydown'])
    window.addEventListener(type, () => listening.abort(), {
      capture: true,
      signal: listening.signal,
    });
}
