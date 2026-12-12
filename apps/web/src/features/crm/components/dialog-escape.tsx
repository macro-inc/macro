import { isMobile } from '@core/mobile/isMobile';
import { createComputed, type JSX, on } from 'solid-js';
import { returnFocusTo } from './return-focus';

/**
 * Closes the dialog it wraps on an Escape pressed in it that nothing inside it
 * handled, marks that key handled, and gives focus back to what had it when
 * the dialog opened. Solid's delegated key listener, added to the document at
 * startup, follows the dialog's portal back to this wrapper, so it runs before
 * the listeners Kobalte and Corvu add as layers open: on a touch tablet the
 * dialog is a Kobalte layer over the Show details sheet, a Corvu drawer whose
 * own Escape listener would close the sheet on the same key, and a Kobalte
 * dialog opened without its own trigger returns focus to nothing. An Escape in
 * a layer stacked on the dialog is left to that layer. On a phone the dialog
 * is a drawer in the sheet's own stack, which already closes only the top one.
 * `restoreFocus` gives focus back the same way after any close, for a dialog
 * none of whose exits takes the person elsewhere; on a phone the drawer
 * restores it. `handOffFocus`, called before a close that sends the person
 * elsewhere, leaves focus to what they go to: neither this wrapper nor the
 * drawer gives it back.
 */
export function DialogEscape(props: {
  open: boolean;
  onEscape(): void;
  children(dialog: {
    contentRef(element: HTMLDivElement): void;
    returnFocus(event: Event): void;
    restoreFocus(event: Event): void;
    handOffFocus(): void;
  }): JSX.Element;
}) {
  let content: HTMLDivElement | undefined;
  let opener: HTMLElement | undefined;
  let escaped = false;
  let handedOff = false;
  createComputed(
    on(
      () => props.open,
      (open) => {
        if (!open) return;
        const active = document.activeElement;
        opener = active instanceof HTMLElement ? active : undefined;
        escaped = false;
        handedOff = false;
      }
    )
  );
  const focusOpener = returnFocusTo(() => opener);
  const keepHandedOff = (event: Event) => {
    if (!handedOff) return false;
    handedOff = false;
    escaped = false;
    event.preventDefault();
    return true;
  };
  return (
    <span
      class="contents"
      onKeyDown={(event) => {
        if (event.key !== 'Escape' || event.defaultPrevented || isMobile())
          return;
        const layer =
          event.target instanceof Element &&
          event.target.closest('[role=dialog],[role=alertdialog]');
        if (!content || layer !== content) return;
        event.preventDefault();
        escaped = true;
        props.onEscape();
        if (props.open) escaped = false;
      }}
    >
      {props.children({
        contentRef: (element) => {
          content = element;
        },
        returnFocus: (event) => {
          if (keepHandedOff(event) || !escaped) return;
          escaped = false;
          focusOpener(event);
        },
        restoreFocus: (event) => {
          if (keepHandedOff(event)) return;
          escaped = false;
          if (isMobile()) return;
          focusOpener(event);
        },
        handOffFocus: () => {
          handedOff = true;
        },
      })}
    </span>
  );
}
