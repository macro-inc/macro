import { cn } from '@ui';
import type { JSX, ParentProps } from 'solid-js';

/** Shared icon/value alignment for desktop and phone composer fields. */
export function ComposerFieldRow(
  props: ParentProps<{
    icon?: JSX.Element;
    class?: string;
    size?: 'sm' | 'md';
    section?: boolean;
  }>
) {
  return (
    <div
      class={cn(
        'grid min-w-0 items-start gap-x-2',
        props.section
          ? 'calendar-composer-section relative isolate grid-cols-[--spacing(5)_minmax(0,1fr)] px-6 py-2 hover:bg-hover'
          : props.size === 'md'
            ? 'grid-cols-[--spacing(5)_minmax(0,1fr)] py-0.5'
            : 'grid-cols-[--spacing(4.5)_minmax(0,1fr)] py-0.75',
        props.class
      )}
    >
      <span
        aria-hidden="true"
        class={cn(
          'flex items-center justify-center text-ink-muted',
          props.size === 'md' || props.section ? 'h-8' : 'h-7'
        )}
      >
        {props.icon}
      </span>
      <div class="min-w-0">{props.children}</div>
    </div>
  );
}
