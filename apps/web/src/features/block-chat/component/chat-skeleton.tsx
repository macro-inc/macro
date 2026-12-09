import { Skeleton } from '@ui/components/Skeleton';

/** A legacy chat while its messages and continuation panel load. */
export function ChatSkeleton() {
  return (
    <Skeleton.Root
      label="Loading chat"
      class="flex size-full min-h-0 flex-col overflow-hidden touch:pt-[calc(var(--mobile-content-inset-top,0)+0.5rem)] touch:pb-(--mobile-content-inset-bottom)"
    >
      <span class="min-h-0 flex-1 overflow-hidden px-2">
        <span class="mx-auto flex w-full max-w-3xl flex-col gap-4 px-2 pt-2">
          <Skeleton.Box radius="xl" class="h-9 w-2/5 self-end" />
          <Skeleton.Text widths={['2/3', '2/5']} />
        </span>
      </span>
      <span class="mx-auto w-full max-w-3xl shrink-0 px-4 pb-3 touch:px-(--mobile-chrome-gutter) touch:pb-0">
        <span class="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-edge-muted px-4 py-3">
          <Skeleton.Text
            widths={['1/2', '4/5']}
            class="min-w-0 flex-1 basis-60"
          />
          <Skeleton.Box radius="full" class="h-8 w-32" />
        </span>
      </span>
    </Skeleton.Root>
  );
}
