import Warning from '@icon/system/regular/warning.svg';
import XIcon from '@icon/system/regular/x.svg?component-solid';
import { Button } from '@ui';

/**
 * Under a prompt that never reached the agent: what happened, and what to do
 * about it. Like a queued prompt's "Not sent", it stays until the prompt is
 * sent again or dismissed.
 */
export function UndeliveredPromptStatus(props: {
  onRetry: () => void;
  onDismiss: () => void;
}) {
  return (
    <div
      class="flex min-w-0 items-center gap-1.5 text-xs text-failure-ink"
      data-undelivered-prompt
    >
      <Warning aria-hidden="true" class="size-4 shrink-0" />
      <span role="status">Not delivered</span>
      <Button
        variant="ghost"
        size="xs"
        tooltip="Send this message again"
        onClick={() => props.onRetry()}
      >
        Retry
      </Button>
      <Button
        aria-label="Dismiss"
        tooltip="Dismiss"
        variant="ghost"
        size="icon-sm"
        onClick={() => props.onDismiss()}
      >
        <XIcon class="size-3.5" />
      </Button>
    </div>
  );
}
