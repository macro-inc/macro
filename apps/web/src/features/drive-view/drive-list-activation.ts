import type { ListInteractionNavigationEvent } from '@app/components/list';

/**
 * Drive's list keys beside the pane's other controls. Enter (Open) opens the
 * highlighted file unless a button or link outside the file rows has focus:
 * that control answers Enter itself, as a click would (a tab, a folder,
 * Filter, New, the tutorial row above the files, a Try again). In a file row,
 * a selection checkbox that a click left focused still leaves Enter to the
 * list.
 */
export function driveListKeyboard(
  grid: () => HTMLElement | undefined,
  highlighted: () => boolean
) {
  return {
    shouldHandleKeyEvent(event: KeyboardEvent | undefined) {
      const target = event?.target;
      if (!(target instanceof Element)) return true;
      if (!target.closest('button, a[href]')) return true;
      const row = target.closest('[role="row"]');
      return Boolean(row && grid()?.contains(row));
    },
    followHighlight<TItem>(event: ListInteractionNavigationEvent<TItem>) {
      // The keyboard follows the highlight, so Enter opens the file it lands
      // on, not the button that had focus, even when an arrow at either end
      // of the list leaves the highlight where it was.
      if (event.result || highlighted()) grid()?.focus({ preventScroll: true });
    },
  };
}
