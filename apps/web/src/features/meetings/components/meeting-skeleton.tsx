import { cn } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';

/** A call page while it loads: title, the stage, and the join control. */
export function MeetingSkeleton(props: { class?: string }) {
  return (
    <Skeleton.Root
      label="Loading call"
      class={cn(
        'flex flex-col items-center justify-center gap-4 p-6',
        props.class
      )}
    >
      <Skeleton.Line size="title" width={240} />
      <Skeleton.Box radius="xl" aspect="16/9" class="w-full max-w-2xl" />
      <Skeleton.Box radius="full" class="h-10 w-40" />
    </Skeleton.Root>
  );
}
