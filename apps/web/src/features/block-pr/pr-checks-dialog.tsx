import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { mergeProps, Show } from 'solid-js';
import type { PrPageReadModel } from './context/pr-page-read-model';
import { createPrChecksView } from './primitives/create-pr-checks-view';
import { PrChecksSheet } from './views/mobile/pr-checks-sheet';
import { PrChecksDialogView } from './views/pr-checks-dialog-view';
import type { PrChecksOverlayProps } from './views/shared/pr-checks-content';

type PrChecksDialogProps = {
  page: PrPageReadModel;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  returnFocus?: HTMLButtonElement;
};

export function PrChecksDialog(props: PrChecksDialogProps) {
  return (
    <Show when={props.open}>
      <PrChecksSession {...props} />
    </Show>
  );
}

function PrChecksSession(props: PrChecksDialogProps) {
  const checks = createPrChecksView(() => props.page.pullRequest.checks);
  const view: PrChecksOverlayProps = mergeProps(checks, {
    onOpenChange: (open: boolean) => props.onOpenChange(open),
    onCloseAutoFocus(event: Event) {
      if (!props.returnFocus?.isConnected) return;
      event.preventDefault();
      props.returnFocus.focus({ preventScroll: true });
    },
  });
  return (
    <Show when={isTouchDevice()} fallback={<PrChecksDialogView {...view} />}>
      <PrChecksSheet {...view} />
    </Show>
  );
}
