import { cn } from '@ui';
import type { JSX } from 'solid-js';

/**
 * One part of a period's usage: its name, how much of the usage and of the
 * limit it was, and a bar as long as its share of the usage.
 */
export function UsageShareBar(props: {
  label: JSX.Element;
  description: string;
  percentOfUsage: number;
  class?: string;
}) {
  return (
    <div class={cn('flex min-w-0 flex-col gap-1.5', props.class)}>
      <div class="flex min-w-0 items-baseline justify-between gap-3">
        <span class="min-w-0 truncate text-sm text-ink">{props.label}</span>
        <span class="shrink-0 text-xs text-ink-muted tabular-nums">
          {props.description}
        </span>
      </div>
      <div
        aria-hidden="true"
        class="h-1.5 w-full overflow-hidden rounded-full bg-active"
      >
        <div
          class="h-full rounded-full bg-accent"
          style={{ width: `${Math.min(100, props.percentOfUsage)}%` }}
        />
      </div>
    </div>
  );
}
