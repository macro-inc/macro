import CaretRightIcon from '@icon/system/regular/caret-right.svg';
import { cn } from '@ui';
import { type ComponentProps, splitProps } from 'solid-js';

/**
 * One default of a new agent as a row: its name, the current choice, and a
 * chevron. The row is the button that changes it.
 */
export function NewAgentSettingRow(
  props: Omit<ComponentProps<'button'>, 'children'> & {
    label: string;
    value: string;
    // A menu trigger passes its Button styling; the row has its own.
    variant?: string;
    size?: string;
  }
) {
  const [local, rest] = splitProps(props, [
    'label',
    'value',
    'class',
    'variant',
    'size',
  ]);

  return (
    <button
      type="button"
      {...rest}
      aria-label={local.label}
      aria-description={local.value}
      data-new-agent-setting={local.label}
      class={cn(
        'flex h-11 w-full min-w-0 items-center gap-3 px-4 text-left text-sm text-ink outline-none hover:bg-hover focus-visible:bg-hover disabled:opacity-50',
        local.class
      )}
    >
      <span class="shrink-0">{local.label}</span>
      <span class="min-w-0 flex-1 truncate text-right text-ink-muted">
        {local.value}
      </span>
      <CaretRightIcon class="size-3 shrink-0 text-ink-extra-muted" />
    </button>
  );
}
