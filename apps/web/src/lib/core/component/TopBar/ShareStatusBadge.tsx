import { cn, Tooltip } from '@ui';

/** The same visibility status in sharing dialogs and record headers. */
export function ShareStatusBadge(props: {
  label: string;
  tooltip: string;
  private?: boolean;
}) {
  return (
    <Tooltip label={props.tooltip}>
      <span
        class={cn(
          'inline-flex items-center justify-center rounded-xl border px-2 py-0.5',
          props.private
            ? 'border-edge-muted bg-edge-muted text-ink-extra-muted'
            : 'border-accent/30 bg-accent/10 text-accent'
        )}
      >
        <span class="text-xs font-medium whitespace-nowrap">{props.label}</span>
      </span>
    </Tooltip>
  );
}
