/**
 * Whether the Mail list's Enter (Open item) hotkey should open the focused
 * thread. A focused button or link, such as the header's Filter or a row's
 * Archive, answers Enter itself.
 */
export function emailListHandlesKeyEvent(event: KeyboardEvent | undefined) {
  return !(
    event?.target instanceof Element && event.target.closest('button, a[href]')
  );
}
