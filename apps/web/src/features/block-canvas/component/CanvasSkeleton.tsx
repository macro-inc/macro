import { Skeleton } from '@ui';

/** A canvas before it opens: the empty surface and its floating toolbars. */
export function CanvasSkeleton() {
  return (
    <Skeleton.Root label="Loading canvas" class="relative size-full">
      <span class="absolute bottom-4 left-4">
        <Skeleton.Box radius="lg" class="h-10 w-28" />
      </span>
      <span class="absolute bottom-4 left-1/2 -translate-x-1/2">
        <Skeleton.Box radius="lg" class="h-10 w-80 max-w-[calc(100vw-2rem)]" />
      </span>
    </Skeleton.Root>
  );
}
