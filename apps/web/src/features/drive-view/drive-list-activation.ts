/**
 * Whether the Drive list's Enter (Open) hotkey should open the focused file.
 * A focused control marked `data-owns-enter`, such as a tutorial entry or its
 * Dismiss, answers Enter itself. Other buttons in the pane leave Enter to the
 * list, as a row's selection checkbox must after a click left it focused.
 */
export function driveListHandlesKeyEvent(event: KeyboardEvent | undefined) {
  return !(
    event?.target instanceof Element &&
    event.target.closest('button[data-owns-enter]')
  );
}
