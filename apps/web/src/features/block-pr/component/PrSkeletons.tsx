import { Skeleton } from '@ui/components/Skeleton';
import { For } from 'solid-js';

function MessageSkeleton() {
  return (
    <span class="flex gap-2 py-3">
      <Skeleton.Circle size={6} />
      <span class="flex min-w-0 grow flex-col">
        <Skeleton.Line size="sm" width={128} />
        <Skeleton.Text
          lines={2}
          size="sm"
          widths={['full', '3/4']}
          class="max-w-md"
        />
      </span>
    </span>
  );
}

export function PrTitleSkeleton() {
  return <Skeleton.Line size="title" width="full" class="max-w-xl" />;
}

export function PrMetadataSkeleton() {
  return (
    <span class="mb-6 flex flex-row flex-wrap items-center gap-2">
      <Skeleton.Box radius="full" class="h-6 w-20" />
      <Skeleton.Box radius="full" class="h-6 w-28" />
      <Skeleton.Box radius="full" class="h-6 w-36" />
      <Skeleton.Box radius="full" class="h-6 w-24" />
    </span>
  );
}

export function PrDescriptionSkeleton() {
  return (
    <Skeleton.Text
      lines={3}
      size="sm"
      widths={['full', '4/5', '2/3']}
      class="max-w-lg"
    />
  );
}

/** The Discussion divider and three comment placeholders; joins an open Root. */
export function PrTimelineSkeleton() {
  return (
    <Skeleton.Root label="Loading discussion" class="mt-8">
      <span class="flex items-center gap-2 pt-2">
        <span class="w-6 border-t border-edge-muted" />
        <span class="px-2 text-xs">Discussion</span>
        <span class="flex-1 border-t border-edge-muted" />
      </span>
      <span class="block py-2">
        <For each={[0, 1, 2]}>{() => <MessageSkeleton />}</For>
      </span>
    </Skeleton.Root>
  );
}

/** The pull request body before it loads: title, pills, description, discussion. */
export function PrDetailSkeleton() {
  return (
    <Skeleton.Root label="Loading pull request">
      <PrTitleSkeleton />
      <span class="spacer block h-3" />
      <PrMetadataSkeleton />
      <PrDescriptionSkeleton />
      <PrTimelineSkeleton />
    </Skeleton.Root>
  );
}

/** The pull request page while its code loads, in the body's reading column. */
export function PrPageSkeleton() {
  return (
    <span class="block size-full overflow-hidden">
      <span class="mx-auto block min-w-0 max-w-3xl px-6 pt-12 pb-12 touch:pt-[calc(var(--mobile-content-inset-top,0px)+1.5rem)]">
        <PrDetailSkeleton />
      </span>
    </span>
  );
}
