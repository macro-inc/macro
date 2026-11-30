import CaretIcon from '@icon/system/regular/caret-down.svg';
import { Button } from '@ui';
import { createUniqueId, type JSX, Show } from 'solid-js';

export function PhoneInlineTrigger(props: {
  title: string;
  value: JSX.Element;
  icon?: JSX.Element;
  disabled?: boolean;
  placeholder?: boolean;
  opened: boolean;
  showLabel?: boolean;
  controls?: string;
  preserveFocus?: boolean;
  onClick: (button: HTMLButtonElement) => void;
}) {
  const valueId = createUniqueId();
  return (
    <Button
      variant="row"
      size="sheet-row"
      fullWidth
      class="grid gap-x-3 px-3 text-left font-normal"
      classList={{
        'grid-cols-[minmax(0,1fr)_auto_16px]': props.showLabel,
        'grid-cols-[18px_minmax(0,1fr)_16px]': !props.showLabel,
        'text-ink-subtle': props.placeholder,
      }}
      aria-label={props.title}
      aria-expanded={props.opened}
      aria-controls={props.controls}
      aria-describedby={valueId}
      disabled={props.disabled}
      onPointerDown={(event) => {
        if (props.preserveFocus) event.preventDefault();
      }}
      onMouseDown={(event) => {
        if (props.preserveFocus) event.preventDefault();
      }}
      onClick={(event) => props.onClick(event.currentTarget)}
    >
      <Show
        when={props.showLabel}
        fallback={
          <span class="flex justify-center text-ink-muted">{props.icon}</span>
        }
      >
        <span class="min-w-0 truncate">{props.title}</span>
      </Show>
      <span id={valueId} class="min-w-0 truncate">
        {props.value}
      </span>
      <CaretIcon class="size-4 text-ink-subtle" />
    </Button>
  );
}
