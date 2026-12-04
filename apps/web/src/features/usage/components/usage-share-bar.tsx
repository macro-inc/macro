import { cn, Tooltip } from '@ui';

/**
 * One part of a period's usage: its name, how much of the usage and of the
 * limit it was, and a bar as long as its share of the usage.
 */
export function UsageShareBar(props: {
  label: string;
  description: string;
  percentOfUsage: number;
  class?: string;
}) {
  return (
    <div class={cn('flex min-w-0 flex-col gap-1.5', props.class)}>
      <div class="flex min-w-0 items-baseline justify-between gap-3">
        <ShareLabel label={props.label} />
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

/** The name, in full on hover when it's cut short. */
function ShareLabel(props: { label: string }) {
  let label!: HTMLSpanElement;
  return (
    <Tooltip.Root measureTarget={() => label}>
      <Tooltip.Trigger
        as="span"
        ref={label}
        class="min-w-0 truncate text-sm text-ink"
      >
        {props.label}
      </Tooltip.Trigger>
      <Tooltip.Portal>
        <Tooltip.Content>
          <span class="min-w-0 wrap-anywhere">{props.label}</span>
        </Tooltip.Content>
      </Tooltip.Portal>
    </Tooltip.Root>
  );
}
