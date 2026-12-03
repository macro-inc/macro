import ArrowDown from '@icon/system/regular/arrow-down.svg?component-solid';
import ArrowUp from '@icon/system/regular/arrow-up.svg?component-solid';
import { cn, Layer } from '@ui';
import { Show } from 'solid-js';

/** The pill's gap from the list's end plus its height. */
const BELOW_PILL_OFFSET_PX = 16;
/**
 * The room a pill pointing down takes at the end of the list, with a gap
 * above it: the list reserves it while the pill shows, so the pill never
 * covers the last lines.
 */
export const BELOW_PILL_RESERVE_PX = BELOW_PILL_OFFSET_PX + 30 + 8;

export function UnreadNotificationsOverlay(props: {
  direction: 'above' | 'below';
  count: number;
  onClick: () => void;
  bottomInset?: number;
}) {
  return (
    <Show when={props.count > 0}>
      <Layer depth={3}>
        <button
          type="button"
          aria-label={`${props.count} unread notification ${props.count === 1 ? 'stack' : 'stacks'} ${props.direction}`}
          class={cn(
            'absolute left-1/2 -translate-x-1/2 z-10 flex items-center gap-2 whitespace-nowrap rounded-full px-3 py-1.5 text-xs bg-surface border border-edge-muted shadow-lg not-touch:hover:overlay-hover not-touch:active:overlay-active',
            props.direction === 'above'
              ? 'top-4 touch:top-[calc(var(--mobile-content-inset-top,0)+1rem)]'
              : 'bottom-4'
          )}
          style={
            props.direction === 'below'
              ? {
                  bottom: `${(props.bottomInset ?? 0) + BELOW_PILL_OFFSET_PX}px`,
                }
              : undefined
          }
          onClick={props.onClick}
        >
          <Show
            when={props.direction === 'above'}
            fallback={<ArrowDown class="size-3.5" aria-hidden="true" />}
          >
            <ArrowUp class="size-3.5" aria-hidden="true" />
          </Show>
          Unread notification
          <span class="rounded-full bg-ink/10 px-1.5 tabular-nums">
            {props.count}
          </span>
        </button>
      </Layer>
    </Show>
  );
}
