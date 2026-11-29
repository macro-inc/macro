/**
 * Whether the Mail list's Enter (Open item) hotkey should open the focused
 * thread. A focused button or link, such as the header's Filter or a row's
 * Archive, answers Enter itself. A row's selection checkbox, which keeps focus
 * after a click, toggles on Space, so Enter still opens the thread.
 */
export function emailListHandlesKeyEvent(event: KeyboardEvent | undefined) {
  return !(
    event?.target instanceof Element &&
    event.target.closest('button:not([role="checkbox"]), a[href]')
  );
}
