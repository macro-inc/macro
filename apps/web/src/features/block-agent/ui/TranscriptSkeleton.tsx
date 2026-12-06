import { Skeleton } from '@ui/components/Skeleton';

/**
 * Transcript turns while a session loads: a right-aligned prompt bubble, then
 * the agent's reply lines, twice. Atoms only; the caller opens the Root.
 */
export function TranscriptSkeletonTurns() {
  return (
    <span class="macro-message-width mx-auto flex w-full flex-col gap-3 px-4 pt-4">
      <Skeleton.Box radius="xl" class="h-9 w-2/5 self-end" />
      <Skeleton.Text lines={3} size="sm" />
      <Skeleton.Box radius="xl" class="mt-3 h-9 w-1/3 self-end" />
      <Skeleton.Text lines={2} size="sm" />
    </span>
  );
}

/** An agent session block while it loads: header, transcript, and composer. */
export function AgentSessionBlockSkeleton() {
  return (
    <Skeleton.Root
      label="Loading conversation"
      class="flex size-full min-h-0 flex-col overflow-hidden"
    >
      <span class="flex h-10 shrink-0 items-center gap-2 px-3">
        <Skeleton.Box radius="sm" class="size-4" />
        <Skeleton.Line size="sm" width={160} />
      </span>
      <span class="min-h-0 flex-1 overflow-hidden">
        <TranscriptSkeletonTurns />
      </span>
      <span class="macro-message-width mx-auto w-full shrink-0 px-4 pb-4">
        <Skeleton.Box radius="xl" class="h-24 w-full" />
      </span>
    </Skeleton.Root>
  );
}
