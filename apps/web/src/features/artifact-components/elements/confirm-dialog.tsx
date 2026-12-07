import { ConfirmDialog } from '@ui/components/ConfirmDialog';
import { CONFIRM_DIALOG_SPEC } from '../core/specs/confirm-dialog';
import { createFocusReturn } from '../primitives/actions-focus-return';
import { defineElement } from '../primitives/define-element';

export function defineConfirmDialog() {
  defineElement(CONFIRM_DIALOG_SPEC, ({ props, set, place, emit, method }) => {
    const focusReturn = createFocusReturn(() => props.open);
    const answer = (event: 'confirm' | 'cancel') => {
      if (!props.open) return;
      set('open', false);
      emit(event);
    };
    method('show', () => set('open', true));
    method('close', () => set('open', false));
    return (
      <ConfirmDialog
        open={props.open}
        onOpenChange={(open) => {
          if (!open) answer('cancel');
        }}
        onConfirm={() => answer('confirm')}
        title={props.heading ?? ''}
        tone={props.tone}
        confirmLabel={props.confirmLabel}
        cancelLabel={props.cancelLabel}
        position={props.position}
        onCloseAutoFocus={focusReturn}
      >
        {place()}
      </ConfirmDialog>
    );
  });
}
