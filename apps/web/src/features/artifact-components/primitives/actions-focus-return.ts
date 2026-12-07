import { type Accessor, createComputed, on } from 'solid-js';

/**
 * Focus goes back where it was when a dialog the page opened (it has no
 * trigger) closes, as it does to a trigger in the app. Returns the dialog's
 * `onCloseAutoFocus` handler.
 */
export function createFocusReturn(open: Accessor<boolean>) {
  let returnFocus: HTMLElement | null = null;
  // Runs as `open` turns true, before the dialog mounts and takes focus.
  createComputed(
    on(open, (isOpen) => {
      if (!isOpen) return;
      returnFocus =
        document.activeElement instanceof HTMLElement
          ? document.activeElement
          : null;
    })
  );
  return (event: Event) => {
    if (!returnFocus?.isConnected) return;
    event.preventDefault();
    returnFocus.focus();
    returnFocus = null;
  };
}
