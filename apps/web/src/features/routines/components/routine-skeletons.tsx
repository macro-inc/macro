import { Skeleton } from '@ui/components/Skeleton';
import { For, Show } from 'solid-js';

/** A routine's editor while it loads: name, prompt, runner pill, triggers. */
export function RoutineDetailSkeleton(props: { label?: string }) {
  return (
    <Skeleton.Root
      label={props.label ?? 'Loading routine'}
      class="mx-auto flex size-full max-w-3xl flex-col gap-4 overflow-hidden px-6 pt-8"
    >
      <Skeleton.Line size="title" width="1/2" />
      <Skeleton.Box radius="xl" class="h-32 w-full" />
      <Skeleton.Box radius="full" class="h-7 w-40" />
      <span class="flex flex-col gap-2">
        <For each={[0, 1, 2]}>
          {() => <Skeleton.Box radius="lg" class="h-10 w-full" />}
        </For>
      </span>
    </Skeleton.Root>
  );
}

const ROW_WIDTHS = [120, 88, 140, 104] as const;

/** A picker inside a trigger or knob while its options load. */
export function RoutinePickerSkeleton(props: {
  label: string;
  search?: boolean;
  count?: number;
}) {
  return (
    <Skeleton.Root label={props.label} class="flex flex-col p-1">
      <Show when={props.search}>
        <Skeleton.Box radius="full" class="m-1 h-8" />
      </Show>
      <For each={ROW_WIDTHS.slice(0, props.count ?? 4)}>
        {(width) => (
          <span class="flex h-8 items-center gap-2 px-2">
            <Skeleton.Box radius="sm" class="size-4" />
            <Skeleton.Line size="sm" width={width} />
          </span>
        )}
      </For>
    </Skeleton.Root>
  );
}
