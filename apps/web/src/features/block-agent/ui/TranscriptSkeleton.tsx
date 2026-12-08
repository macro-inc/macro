import { Skeleton } from '@ui/components/Skeleton';

/**
 * Transcript turns while a session loads: a right-aligned prompt bubble, then
 * the agent's reply lines, twice. Atoms only; the caller opens the Root.
 */
export function TranscriptSkeletonTurns() {
  return (
    <span class="macro-message-width mx-auto flex min-w-0 flex-col gap-4 px-4 pt-4 touch:pt-[calc(var(--mobile-content-inset-top,0px)+1rem)]">
      <Skeleton.Box radius="xl" class="h-9 w-2/5 self-end" />
      <Skeleton.Text widths={['3/4', '2/3', '1/3']} />
      <Skeleton.Box radius="xl" class="h-9 w-1/3 self-end" />
      <Skeleton.Text widths={['3/5', '2/5']} />
    </span>
  );
}

/** An agent session block while it loads: header, transcript, and composer. */
export function AgentSessionBlockSkeleton() {
  return (
    <Skeleton.Root
      label="Loading conversation"
      class="flex size-full min-h-0 flex-col overflow-hidden touch:pb-(--mobile-content-inset-bottom)"
    >
      <span class="flex h-10 shrink-0 items-center gap-2 px-3">
        <Skeleton.Box radius="sm" class="size-4" />
        <Skeleton.Line size="sm" width={160} />
      </span>
      <span class="min-h-0 flex-1 overflow-hidden">
        <TranscriptSkeletonTurns />
      </span>
      <span class="flex w-full shrink-0 justify-center px-4 pb-2.5 touch:px-(--mobile-chrome-gutter) touch:pb-0">
        <span class="macro-message-width mx-auto min-w-0">
          <Skeleton.Box
            radius="xl"
            class="h-22 w-full rounded-[28px] touch:h-20 touch:rounded-3xl"
          />
        </span>
      </span>
    </Skeleton.Root>
  );
}
