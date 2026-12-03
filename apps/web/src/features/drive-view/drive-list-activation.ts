/**
 * Drive's list keys beside the pane's other controls. Enter (Open) opens the
 * highlighted file unless a button or link outside the file grid has focus:
 * that control answers Enter itself, as a click would (a tab, a folder,
 * Filter, New, a tutorial). Inside the grid, a row's selection checkbox that
 * a click left focused still leaves Enter to the list.
 */
export function driveListKeyboard(grid: () => HTMLElement | undefined) {
  return {
    shouldHandleKeyEvent(event: KeyboardEvent | undefined) {
      const target = event?.target;
      if (!(target instanceof Element)) return true;
      return (
        !target.closest('button, a[href]') || Boolean(grid()?.contains(target))
      );
    },
    followHighlight(event: { result?: unknown }) {
      // The keyboard follows the highlight, so Enter opens the file it lands
      // on, not the button that had focus.
      if (event.result) grid()?.focus({ preventScroll: true });
    },
  };
}
