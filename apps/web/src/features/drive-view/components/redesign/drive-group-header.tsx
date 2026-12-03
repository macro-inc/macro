import CaretRightIcon from '@icon/system/regular/caret-right.svg';
import { cn, Layer } from '@ui';
import { type JSX, Show } from 'solid-js';

/**
 * Canonical Macro group header modeled on Tasks' `TaskGroupHeader` /
 * `SoupSectionHeader`: raised `<Layer depth={2}>` surface pill with a
 * collapsible disclosure chevron, optional icon, label, count badge, and hint.
 */
export function DriveGroupHeader(props: {
  title: string;
  count: number;
  hint?: string;
  icon?: JSX.Element;
  expanded: boolean;
  onToggle: () => void;
  /** Flush with parent padding (e.g. inside padded Grid sections) vs List gutter. */
  flush?: boolean;
  sticky?: boolean;
  class?: string;
}) {
  return (
    <div
      class={cn(
        props.sticky && 'sticky top-0 z-1 bg-panel/90 py-1 backdrop-blur-xs',
        props.class
      )}
    >
      <Layer depth={2}>
        <button
          type="button"
          aria-expanded={props.expanded}
          onClick={() => props.onToggle()}
          class={cn(
            'group/header relative flex items-center gap-1.5 rounded-lg touch:min-h-11 border border-edge-muted bg-surface py-1.5 text-left text-xs font-semibold tracking-tight text-ink-muted transition-colors hover:bg-active focus-visible:outline-2 focus-visible:outline-accent',
            props.flush
              ? 'w-full px-2'
              : 'mx-1.5 w-[calc(100%-0.75rem)] px-[5px]'
          )}
        >
          <Layer depth={3}>
            <div class="flex size-4 shrink-0 items-center justify-center rounded-xs group-hover/header:bg-ink/5">
              <CaretRightIcon
                class={cn(
                  'size-3 transition-transform duration-150',
                  props.expanded && 'rotate-90'
                )}
                aria-hidden="true"
              />
            </div>
          </Layer>
          <div class="flex min-w-0 flex-1 items-center gap-2.5">
            <Show when={props.icon}>
              <span class="flex size-5 shrink-0 items-center justify-center text-ink-muted">
                {props.icon}
              </span>
            </Show>
            <div class="flex min-w-0 items-center gap-2">
              <span class="truncate text-ink">{props.title}</span>
              <span class="shrink-0 rounded-full bg-ink/10 px-1.5 py-px text-xs font-medium tabular-nums text-ink-extra-muted">
                {props.count}
              </span>
              <Show when={props.hint}>
                {(hint) => (
                  <span class="hidden truncate font-normal text-ink-subtle sm:inline">
                    · {hint()}
                  </span>
                )}
              </Show>
            </div>
          </div>
        </button>
      </Layer>
    </div>
  );
}
