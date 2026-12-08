/**
 * Whether the keyboard has lost its place: on the page itself, on `holder`, or
 * on a control that sending a booking disabled, which Chrome leaves focused
 * until a later task. False once the visitor has moved on, including out of
 * the frame a booking page is embedded in, so a late answer never takes the
 * keyboard back.
 */
export function keyboardAdrift(holder?: Element) {
  if (window.parent !== window && !document.hasFocus()) return false;
  const active = document.activeElement;
  return (
    !active ||
    active === document.body ||
    active === holder ||
    active.matches(':disabled')
  );
}

/**
 * After a send the visitor started from `sentFrom` (a field or button that
 * sending disabled), give the keyboard back to it, or to `fallback` when it is
 * gone or was never focused (a click in Safari focuses nothing).
 */
export function returnKeyboard(
  sentFrom: Element | null,
  fallback?: HTMLElement,
  holder?: Element
) {
  if (!keyboardAdrift(holder)) return;
  if (
    sentFrom instanceof HTMLElement &&
    sentFrom !== document.body &&
    sentFrom.isConnected
  )
    sentFrom.focus();
  else fallback?.focus();
}
