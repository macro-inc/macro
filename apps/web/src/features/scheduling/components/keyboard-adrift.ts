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
