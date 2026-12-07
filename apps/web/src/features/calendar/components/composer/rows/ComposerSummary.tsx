import { beginInteraction } from '@app/observability/flow';
import { Button, cn } from '@ui';
import { type JSX, Show } from 'solid-js';
import { composerSelectTriggerClasses } from '../parts/ComposerFieldRow';
import { ComposerRowIconSlot, useComposerRowIcon } from './ComposerRow';

export type ComposerSummaryName = 'date' | 'guests' | 'calendar' | 'location';

/** Opens a group as a traced interaction. */
export function opened(name: ComposerSummaryName, open: () => void) {
  const interaction = beginInteraction(`calendar.composer.${name}.open`);
  try {
    open();
  } finally {
    interaction.end();
  }
}

/** A group's resting value: one or two lines that open the group in place. */
export function ComposerSummary(props: {
  name: ComposerSummaryName;
  title: JSX.Element;
  detail?: string;
  empty?: boolean;
  disabled?: boolean;
  ref?: (element: HTMLButtonElement) => void;
  onOpen: () => void;
}) {
  const icon = useComposerRowIcon();
  return (
    <Button
      ref={props.ref}
      variant="row"
      size="md"
      // A one- or two-line summary; the row's fill marks keyboard focus.
      class={composerSelectTriggerClasses(
        cn(
          'h-auto min-h-9 flex-col items-start justify-center gap-0 whitespace-normal py-1 text-left focus-visible:outline-none',
          icon && '-ml-3 w-[calc(100%+--spacing(3))]'
        )
      )}
      fullWidth
      disabled={props.disabled}
      onClick={() => opened(props.name, props.onOpen)}
    >
      <span class="flex w-full min-w-0 items-start gap-2">
        <Show when={icon}>
          {(icon) => <ComposerRowIconSlot icon={icon()()} />}
        </Show>
        <span class="flex min-w-0 flex-col items-start">
          <span
            class="min-w-0 max-w-full"
            classList={{ 'text-ink-extra-muted': props.empty }}
          >
            {props.title}
          </span>
          <Show when={props.detail}>
            {(detail) => <span class="text-xs text-ink-muted">{detail()}</span>}
          </Show>
        </span>
      </span>
    </Button>
  );
}

/** An empty field's one-line placeholder, or a short value, on the row. */
export function ComposerPlaceholder(props: {
  name: ComposerSummaryName;
  label: string;
  value?: string;
  disabled?: boolean;
  ref?: (element: HTMLButtonElement) => void;
  onOpen: () => void;
}) {
  const icon = useComposerRowIcon();
  return (
    <Button
      ref={props.ref}
      variant="row"
      size="md"
      class={composerSelectTriggerClasses(
        cn(
          'h-9 justify-start gap-2 focus-visible:outline-none',
          icon && '-ml-3 w-[calc(100%+--spacing(3))]'
        )
      )}
      fullWidth
      aria-label={props.value ? undefined : props.label}
      disabled={props.disabled}
      onClick={() => opened(props.name, props.onOpen)}
    >
      <Show when={icon}>
        {(icon) => <ComposerRowIconSlot icon={icon()()} />}
      </Show>
      <span
        class="min-w-0 truncate"
        classList={{ 'text-ink-extra-muted': !props.value }}
      >
        {props.value || props.label}
      </span>
    </Button>
  );
}
