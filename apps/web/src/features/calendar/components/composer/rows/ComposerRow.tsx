import { cn } from '@ui';
import type { JSX, ParentProps } from 'solid-js';

/**
 * A composer row: the icon column, then the value. The icon sits centred on
 * the value's first line.
 */
export function ComposerRow(
  props: ParentProps<{
    icon?: JSX.Element;
    class?: string;
    /** The title's row: a 32px first line, and a mark people can reach. */
    heading?: boolean;
    /**
     * Starts plain content (the title, the kind choices) at the text edge of
     * the row values beside it, which are `select` buttons inset by `px-3`.
     */
    inset?: boolean;
  }>
) {
  return (
    <div class={cn('flex min-w-0 items-start gap-2 py-0.5', props.class)}>
      <span
        aria-hidden={props.heading ? undefined : 'true'}
        // An empty column keeps the width but adds no height to the row.
        class={cn(
          'grid w-5 shrink-0 place-items-center text-ink-muted',
          props.icon && (props.heading ? 'h-8' : 'h-9')
        )}
      >
        {props.icon}
      </span>
      <div class={cn('min-w-0 flex-1', props.inset && 'px-3')}>
        {props.children}
      </div>
    </div>
  );
}
