import { Skeleton } from '@ui';

/**
 * A conversation while its target resolves or its messages load: messages
 * anchored to the bottom, as a channel scrolls, above the composer.
 */
export function ChannelLoading() {
  return (
    <Skeleton.Root
      label="Loading conversation"
      class="flex min-h-0 flex-1 flex-col justify-end overflow-hidden pb-3 touch:pt-(--mobile-content-inset-top) touch:pb-(--mobile-content-inset-bottom)"
    >
      <Skeleton.List variant="message" count={4} />
      <div class="px-3 pt-2">
        <Skeleton.Box radius="xl" class="h-24 w-full" />
      </div>
    </Skeleton.Root>
  );
}
