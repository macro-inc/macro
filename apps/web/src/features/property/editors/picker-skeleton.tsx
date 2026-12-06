import { Skeleton } from '@ui/components/Skeleton';
import { For, Show } from 'solid-js';

const ROW_WIDTHS = [120, 88, 140, 104, 76] as const;

/** A picker's entity rows while they load: icon or avatar and a name. */
export function PickerRowsSkeleton(props: {
  label: string;
  count?: number;
  leading?: 'icon' | 'avatar';
  /** The search field above the rows, for a picker that hasn't mounted yet. */
  search?: boolean;
}) {
  return (
    <Skeleton.Root label={props.label} class="flex flex-col p-1">
      <Show when={props.search}>
        <span class="flex h-9 items-center px-2">
          <Skeleton.Line size="sm" width={140} />
        </span>
      </Show>
      <For each={ROW_WIDTHS.slice(0, props.count ?? 5)}>
        {(width) => (
          <span class="flex h-8 items-center gap-2 px-2">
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
