import { beginInteraction } from '@app/observability/flow';
import { Button } from '@ui';
import { type JSX, Show } from 'solid-js';
import type { ComposerSummaryName } from './ComposerSummary';

/**
 * A group's resting value in a phone sheet: the whole row, icon included, as
 * the sheet's other rows are. The icon sits on the first line's height.
 */
export function PhoneSummary(props: {
  name: ComposerSummaryName;
  icon: JSX.Element;
  title: JSX.Element;
  detail?: string;
  empty?: boolean;
  disabled?: boolean;
  ref?: (element: HTMLButtonElement) => void;
  onOpen: () => void;
}) {
  return (
    <Button
      ref={props.ref}
      variant="row"
      size="sheet-row"
      fullWidth
      class="grid h-auto grid-cols-[18px_minmax(0,1fr)] content-center items-start gap-x-3 whitespace-normal px-3 text-left"
      disabled={props.disabled}
      onClick={() => {
        const interaction = beginInteraction(
          `calendar.composer.${props.name}.open`
        );
        try {
          props.onOpen();
        } finally {
          interaction.end();
        }
      }}
    >
      <span
        aria-hidden="true"
        class="flex h-[22px] items-center justify-center text-ink-muted"
      >
        {props.icon}
      </span>
      <span class="flex min-w-0 flex-col">
        <span
          class="min-w-0"
          classList={{ 'text-ink-extra-muted': props.empty }}
        >
          {props.title}
        </span>
        <Show when={props.detail}>
          {(detail) => <span class="text-xs text-ink-muted">{detail()}</span>}
        </Show>
      </span>
    </Button>
  );
}
