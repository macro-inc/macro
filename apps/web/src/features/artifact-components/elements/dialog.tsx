import { ActionDialogShell } from '@ui/components/ActionDialogShell';
import { Dialog } from '@ui/components/Dialog';
import { Show } from 'solid-js';
import { DIALOG_SPEC } from '../core/specs/dialog';
import { defineElement } from '../primitives/define-element';

export function defineDialog() {
  defineElement(DIALOG_SPEC, ({ props, set, slot, place, emit, method }) => {
    const footer = slot('footer');
    const changeOpen = (open: boolean) => {
      if (open === props.open) return;
      set('open', open);
      if (!open) emit('close');
    };
    // Focus goes back where it was when the dialog opened, as it does to a
    // trigger in the app; a dialog the page opens has no trigger.
    let returnFocus: HTMLElement | null = null;
    method('show', () => changeOpen(true));
    method('close', () => changeOpen(false));
    return (
      <Dialog
        open={props.open}
        onOpenChange={changeOpen}
        position={props.position ?? 'center'}
        aria-label={props.heading ? undefined : 'Dialog'}
        class="w-120"
        onOpenAutoFocus={() => {
          returnFocus =
            document.activeElement instanceof HTMLElement
              ? document.activeElement
              : null;
        }}
        onCloseAutoFocus={(event) => {
          if (!returnFocus?.isConnected) return;
          event.preventDefault();
          returnFocus.focus();
          returnFocus = null;
        }}
      >
        <ActionDialogShell>
          <ActionDialogShell.Body>
            <ActionDialogShell.Header>
              <Show when={props.heading}>
                <ActionDialogShell.Title>
                  {props.heading}
                </ActionDialogShell.Title>
              </Show>
              <div>{place()}</div>
            </ActionDialogShell.Header>
          </ActionDialogShell.Body>
          <Show when={footer().length > 0}>
            <ActionDialogShell.Footer>
              {place('footer')}
            </ActionDialogShell.Footer>
          </Show>
        </ActionDialogShell>
      </Dialog>
    );
  });
}
