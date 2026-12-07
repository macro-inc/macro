import { DeleteDialog } from '@ui/components/DeleteDialog';
import { createMemo, Show } from 'solid-js';
import { DELETE_DIALOG_SPEC } from '../core/specs/delete-dialog';
import { createFocusReturn } from '../primitives/actions-focus-return';
import { defineElement } from '../primitives/define-element';

export function defineDeleteDialog() {
  defineElement(DELETE_DIALOG_SPEC, ({ props, set, place, emit, method }) => {
    const focusReturn = createFocusReturn(() => props.open);
    // Each opening gets a fresh dialog, so a phrase typed before is gone.
    let wasOpen = false;
    const opening = createMemo((count: number) => {
      const open = props.open;
      const next = open && !wasOpen ? count + 1 : count;
      wasOpen = open;
      return next;
    }, 0);
    const close = () => {
      if (!props.open) return false;
      set('open', false);
      return true;
    };
    method('show', () => set('open', true));
    method('close', close);
    return (
      <Show when={opening()} keyed>
        <DeleteDialog
          open={props.open}
          onOpenChange={(open) => {
            if (!open && close()) emit('cancel');
          }}
          onDelete={(confirmation) => {
            if (close()) emit('delete', { confirmation });
          }}
          title={props.heading ?? ''}
          confirmationPhrase={props.confirmationPhrase}
          deleteLabel={props.deleteLabel}
          cancelLabel={props.cancelLabel}
          position={props.position}
          onCloseAutoFocus={focusReturn}
        >
          {place()}
        </DeleteDialog>
      </Show>
    );
  });
}
