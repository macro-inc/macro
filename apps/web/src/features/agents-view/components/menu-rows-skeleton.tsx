import { Skeleton } from '@ui/components/Skeleton';
import { cn } from '@ui/utils/classname';
import { For, Show } from 'solid-js';

const ROW_WIDTHS = [112, 84, 136] as const;

/** Picker or menu rows while their options load: avatar or icon and a name. */
export function MenuRowsSkeleton(props: {
  label: string;
  leading?: 'avatar' | 'icon';
  count?: number;
  /** Touch drawers use taller rows. */
  class?: string;
}) {
  return (
    <Skeleton.Root label={props.label} class={cn('flex flex-col', props.class)}>
      <For each={ROW_WIDTHS.slice(0, props.count ?? 3)}>
        {(width) => (
          <span class="flex h-8 items-center gap-2 px-2 touch:h-11">
            <Show
              when={props.leading === 'avatar'}
              fallback={<Skeleton.Box radius="sm" class="size-4" />}
            >
              <Skeleton.Circle size={5} />
            </Show>
            <Skeleton.Line size="sm" width={width} />
          </span>
        )}
      </For>
    </Skeleton.Root>
  );
}
