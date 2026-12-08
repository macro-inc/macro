import { cn, Skeleton, type SkeletonWidth } from '@ui';
import { For } from 'solid-js';

const PHRASE_WIDTHS: readonly SkeletonWidth[] = [160, 220, 120, 260, 180, 140];

/**
 * Timeline rows at the feed's row geometry: glyph rail, actor, phrase.
 * `compact` is the side panel's density.
 */
export function ActivityFeedSkeleton(props: {
  label: string;
  count: number;
  compact?: boolean;
}) {
  const rows = () => Array.from({ length: props.count }, (_, index) => index);
  return (
    <Skeleton.Root label={props.label} class="w-full">
      <For each={rows()}>
        {(index) => (
          <div
            class={cn(
              'flex items-center',
              props.compact
                ? 'gap-1.5'
                : 'mx-1 w-[calc(100%-0.5rem)] gap-2 px-2'
            )}
          >
            <div
              class={cn(
                'flex shrink-0 justify-center',
                props.compact ? 'w-3.5' : 'w-4'
              )}
            >
              <Skeleton.Box
                radius="sm"
                class={props.compact ? 'size-3.5' : 'size-4'}
              />
            </div>
            <div
              class={cn(
                'flex min-w-0 flex-1 items-center',
                props.compact
                  ? 'min-h-8 gap-1 px-1'
                  : 'min-h-10 gap-1.5 px-2 touch:min-h-11'
              )}
            >
              <Skeleton.Line size={props.compact ? 'xs' : 'sm'} width={64} />
              <Skeleton.Line
                size={props.compact ? 'xs' : 'sm'}
                width={PHRASE_WIDTHS[index % PHRASE_WIDTHS.length]}
              />
            </div>
          </div>
        )}
      </For>
    </Skeleton.Root>
  );
}
