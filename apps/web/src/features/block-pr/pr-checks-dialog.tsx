import { beginInteraction } from '@app/observability/flow';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createMemo, Show } from 'solid-js';
import { createStore } from 'solid-js/store';
import type { PrPageReadModel } from './context/pr-page-read-model';
import { type CheckOutcome, groupChecks } from './data/checks';
import { PrChecksSheet } from './views/mobile/pr-checks-sheet';
import { PrChecksDialogView } from './views/pr-checks-dialog-view';
import type {
  PrCheckFilter,
  PrChecksOverlayProps,
} from './views/shared/pr-checks-content';

type PrChecksDialogProps = {
  page: PrPageReadModel;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  returnFocus?: HTMLButtonElement;
};

export function PrChecksDialog(props: PrChecksDialogProps) {
  return (
    <Show when={props.open && props.page.pullRequest.checks?.length}>
      <PrChecksSession {...props} />
    </Show>
  );
}

function PrChecksSession(props: PrChecksDialogProps) {
  const groups = createMemo(() =>
    groupChecks(props.page.pullRequest.checks ?? [])
  );
  const [state, setState] = createStore<{
    filter: PrCheckFilter;
    expanded: Partial<Record<CheckOutcome, boolean>>;
  }>({ filter: 'all', expanded: {} });
  const view: PrChecksOverlayProps = {
    get groups() {
      return groups();
    },
    get filter() {
      return state.filter;
    },
    onFilterChange(filter) {
      const interaction = beginInteraction('pr.checks.filter');
      try {
        setState('filter', filter);
        // A state filter reveals its runs even when All had that group folded.
        if (filter !== 'all') setState('expanded', filter, true);
      } finally {
        interaction.end();
      }
    },
    groupOpen(outcome) {
      return (
        state.expanded[outcome] ??
        (outcome !== 'passed' ||
          (groups().failed.length === 0 && groups().pending.length === 0))
      );
    },
    toggleGroup(outcome) {
      setState('expanded', outcome, !view.groupOpen(outcome));
    },
    onOpenChange: (open) => props.onOpenChange(open),
    onCloseAutoFocus(event) {
      if (!props.returnFocus?.isConnected) return;
      event.preventDefault();
      props.returnFocus.focus({ preventScroll: true });
    },
  };
  return (
    <Show when={isTouchDevice()} fallback={<PrChecksDialogView {...view} />}>
      <PrChecksSheet {...view} />
    </Show>
  );
}
