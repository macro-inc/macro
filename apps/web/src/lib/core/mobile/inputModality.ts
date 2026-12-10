type InputModality = 'mouse' | 'keyboard' | 'touch';

/**
 * Returns true if the user's most recent input modality matches the provided value.
 *
 * The modality reflects the most recent input type the user has used.
 */
export function isModality(modality: InputModality): boolean {
  if (typeof document === 'undefined') return false;
  return document.documentElement.dataset.modality === modality;
}

/**
 * Tracks input modality on the document element for hotkeys and the
 * `keyboard` and `keyboard-focus` CSS variants: `data-modality` is the latest
 * input, `data-focus-modality` the input that moved focus to the focused
 * element, so a key pressed after a click doesn't mark the clicked control.
 * Capture phase catches events that handlers stop.
 */
export function trackInputModality() {
  const root = document.documentElement;
  const listen = (event: string, modality: InputModality) =>
    document.addEventListener(
      event,
      () => {
        root.dataset.modality = modality;
      },
      { capture: true, passive: true }
    );

  listen('keydown', 'keyboard');
  listen('mousedown', 'mouse');
  listen('touchstart', 'touch');

  // Returning to the window refocuses the element that had focus; that is not
  // a new arrival, so it keeps the modality it came with.
  let focusedWhenWindowBlurred: EventTarget | null = null;
  window.addEventListener('blur', (event) => {
    if (event.target !== window) return;
    focusedWhenWindowBlurred = document.activeElement;
  });

  document.addEventListener(
    'focusin',
    (event) => {
      const returning = event.target === focusedWhenWindowBlurred;
      focusedWhenWindowBlurred = null;
      if (returning) return;

      root.dataset.focusModality = root.dataset.modality ?? 'keyboard';
    },
    { capture: true }
  );
}
