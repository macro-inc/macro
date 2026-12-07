import { onCleanup, onMount } from 'solid-js';
import { SLOT_ATTRIBUTE } from '../core/markers';

const CONTROLS = 'input, select, textarea, button';

/**
 * Keeps the native controls a component renders inside the host out of the
 * page's `<form>`, which the element joins itself: Kobalte names its radio and
 * slider inputs, which would add stray entries to the form's data, and some
 * components' buttons have no `type`, so they would submit it. An empty `form`
 * attribute leaves a control with no form; the page's own markup in a slot
 * keeps its form.
 *
 * Returns whether the host's form is resetting: Kobalte resets its controls
 * from the form's `reset` event, which must not read as the person changing
 * them. It reads true while that event is dispatched.
 */
export function keepControlsOutOfForm(host: HTMLElement): () => boolean {
  const detach = () => {
    for (const control of host.querySelectorAll(CONTROLS))
      if (
        !control.hasAttribute('form') &&
        !control.closest(`[${SLOT_ATTRIBUTE}]`)
      )
        control.setAttribute('form', '');
  };
  // Before the components' own effects read their controls' form.
  onMount(() => {
    detach();
    const observer = new MutationObserver(detach);
    observer.observe(host, { childList: true, subtree: true });
    onCleanup(() => observer.disconnect());
  });

  let reset: Event | undefined;
  const listener = (event: Event) => {
    if (event.target instanceof Node && event.target.contains(host))
      reset = event;
  };
  document.addEventListener('reset', listener, true);
  onCleanup(() => document.removeEventListener('reset', listener, true));
  return () => reset !== undefined && reset.eventPhase !== Event.NONE;
}
