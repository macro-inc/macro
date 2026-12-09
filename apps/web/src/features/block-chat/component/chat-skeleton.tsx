import { Skeleton } from '@ui/components/Skeleton';

/** An AI chat while it loads: messages above the composer. */
export function ChatSkeleton() {
  return (
    <Skeleton.Root
      label="Loading chat"
      class="mx-auto flex size-full max-w-3xl flex-col justify-end overflow-hidden pb-3"
    >
      <Skeleton.List variant="message" count={4} />
      <div class="px-3 pt-2">
        <Skeleton.Box radius="xl" class="h-24 w-full" />
      </div>
    </Skeleton.Root>
  );
}
