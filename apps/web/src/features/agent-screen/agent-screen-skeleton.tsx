import { Skeleton } from '@ui/components/Skeleton';

/** An agent computer's screen while its code loads: the header and the screen. */
export function AgentScreenSkeleton() {
  return (
    <Skeleton.Root
      label="Loading screen"
      delay={0}
      class="flex size-full min-h-0 flex-col bg-panel touch:pt-(--mobile-content-inset-top)"
    >
      <span class="flex h-12 shrink-0 items-center gap-3 px-3">
        <Skeleton.Circle size={6} />
        <Skeleton.Line size="sm" width={140} />
        <Skeleton.Box radius="full" class="ml-auto h-7 w-20" />
        <Skeleton.Box radius="full" class="size-7" />
      </span>
      <span class="flex min-h-0 flex-1 items-center justify-center p-3">
        <Skeleton.Box aspect="16/9" radius="lg" class="max-h-full w-full" />
      </span>
    </Skeleton.Root>
  );
}
