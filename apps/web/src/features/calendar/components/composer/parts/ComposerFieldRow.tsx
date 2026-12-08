import { cn } from '@ui';
import type { JSX, ParentProps } from 'solid-js';

/** Field actions override the generic Button frame, including its minimum and padding. */
export function composerFieldButtonClasses(className?: string) {
  return cn('h-9 min-h-0 px-3 py-0 text-base font-normal', className);
}

/** Compact value triggers share the composer's desktop select frame. */
export function composerSelectTriggerClasses(className?: string) {
  return cn(
    'h-8 min-h-0 min-w-0 justify-between rounded-lg px-3 py-0 text-sm font-normal',
    className
  );
}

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
