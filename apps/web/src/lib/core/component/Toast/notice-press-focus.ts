const CONTROL =
  'a[href], button, input, select, textarea, [contenteditable], [tabindex], [role="button"], [role="link"]';

/**
 * A notice is focusable so the keyboard can reach it (the region's hotkey,
 * then Tab), so a press on its text would put the keyboard on the notice: the
 * view's keys stop, and the region holds every notice's timer while a notice
 * has the keyboard. Cancel the press, whichever button and wherever it is
 * released, unless it is on one of the notice's controls or on content that
 * opts into text selection, which the press has to start.
 */
export function keepKeyboardOnNoticePress(event: MouseEvent) {
  const notice = event.currentTarget;
  const target = event.target;
  if (event.defaultPrevented) return;
  if (!(notice instanceof Element) || !(target instanceof Element)) return;
  const control = target.closest(CONTROL);
  if (control && control !== notice && notice.contains(control)) return;
  if (selectsText(target, notice)) return;
  event.preventDefault();
}

/**
 * Whether a press on `from` starts a text selection: the nearest element up
 * to the notice that sets `user-select` decides. The notice itself is
 * unselectable (Kobalte sets it inline), as is the app's text by default.
 */
function selectsText(from: Element, notice: Element) {
  for (
    let element: Element | null = from;
    element && element !== notice;
    element = element.parentElement
  ) {
    const style = getComputedStyle(element);
    const value = style.userSelect || style.webkitUserSelect;
    if (value && value !== 'auto') return value !== 'none';
  }
  return false;
}
