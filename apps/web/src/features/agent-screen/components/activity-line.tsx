import { cn } from '@ui/utils/classname';
import type { ScreenActivity } from '../transports/types';

/**
 * What the agent is doing, in the server's words (text, never markup): a
 * pulsing dot while it works, a still one when idle. One line, cut with an
 * ellipsis.
 */
export function ActivityLine(props: {
  activity: ScreenActivity;
  class?: string;
}) {
  return (
    <span
      data-screen-activity={props.activity.kind}
      class={cn(
        'flex min-w-0 items-center gap-1.5 text-ink-muted',
        props.class
      )}
    >
      <span
        aria-hidden="true"
        class={cn(
          'size-1.5 shrink-0 rounded-full',
          props.activity.kind === 'working'
            ? 'bg-success motion-safe:animate-pulse'
            : 'bg-ink-extra-muted'
        )}
      />
      <span class="min-w-0 truncate">{props.activity.line}</span>
    </span>
  );
}
