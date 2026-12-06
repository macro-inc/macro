import { Skeleton } from '@ui/components/Skeleton';
import { For } from 'solid-js';

/** A company or contact page while it loads: header, detail pills, sections. */
export function CrmRecordSkeleton(props: { label: string }) {
  return (
    <Skeleton.Root
      label={props.label}
      class="mx-auto flex size-full max-w-3xl flex-col gap-4 overflow-hidden px-6 pt-8 touch:pt-[calc(var(--mobile-content-inset-top)+1rem)]"
    >
      <span class="flex items-center gap-3">
        <Skeleton.Box radius="md" class="size-8" />
        <Skeleton.Line size="title" width={192} />
      </span>
      <span class="flex gap-2">
        <Skeleton.Box radius="full" class="h-7 w-32" />
        <Skeleton.Box radius="full" class="h-7 w-24" />
        <Skeleton.Box radius="full" class="h-7 w-28" />
      </span>
      <span class="mt-4 flex flex-col">
        <For each={[0, 1, 2, 3]}>
          {() => (
            <span class="flex items-start gap-3 py-2">
              <Skeleton.Circle size={8} />
              <span class="flex min-w-0 flex-1 flex-col">
                <Skeleton.Line size="sm" width={120} />
                <Skeleton.Text lines={2} size="sm" />
              </span>
            </span>
          )}
        </For>
      </span>
    </Skeleton.Root>
  );
}
