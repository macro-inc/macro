import { globalSplitManager } from '@app/signal/splitLayout';

/**
 * Where focus goes when the suggestions dialog closes. The dialog opens from
 * state, with no trigger for Kobalte to give focus back to, and focus dropped
 * on the page leaves the view's shortcuts off until the next click in it.
 * Dismissed, focus goes back to the card that opened it, whose split the
 * person was in; after leaving for a routine, to the split that shows it.
 */
export function createDialogFocusReturn() {
  let opener: HTMLElement | undefined;
  let left = false;

  return {
    /** The dialog opened from `trigger`. */
    opened(trigger: HTMLElement) {
      opener = trigger;
      left = false;
    },
    /** The dialog is closing because the person went to a routine. */
    leave() {
      left = true;
    },
    /** The dialog's `onCloseAutoFocus`. */
    onCloseAutoFocus(event: Event) {
      event.preventDefault();
      if (!left && opener?.isConnected) {
        opener.focus({ preventScroll: true });
      } else {
        globalSplitManager()?.returnFocus();
      }
      opener = undefined;
    },
  };
}
