import { Button } from '@ui';
import { Show } from 'solid-js';
import type { CrmRecordRef } from '../core/record';

/**
 * Shown when a company or contact detail fails to load or render, both inside
 * the desktop CRM workspace and on standalone phone record pages.
 */
export function RecordDetailError(props: {
  record: CrmRecordRef['type'];
  onRetry: () => void;
  onBack?: () => void;
  backLabel?: string;
}) {
  return (
    <div
      role="alert"
      class="flex size-full flex-col items-center justify-center gap-3 px-6 text-center text-sm text-ink-muted touch:pt-(--mobile-content-inset-top) touch:pb-(--mobile-content-inset-bottom)"
    >
      <p>This {props.record} couldn’t be loaded.</p>
      <div class="flex gap-2">
        <Button variant="secondary" size="sm" onClick={props.onRetry}>
          Try again
        </Button>
        <Show when={props.onBack}>
          {(onBack) => (
            <Button variant="ghost" size="sm" onClick={() => onBack()()}>
              {props.backLabel ?? 'Back to view'}
            </Button>
          )}
        </Show>
      </div>
    </div>
  );
}
