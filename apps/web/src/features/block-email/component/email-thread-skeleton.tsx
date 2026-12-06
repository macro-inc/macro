import { Skeleton } from '@ui/components/Skeleton';
import { For } from 'solid-js';

const MESSAGES = [0, 1];

/**
 * An email thread while it loads, the same for every host and phase: the
 * subject and its tag pill, then message cards with sender and body lines.
 */
export function EmailThreadSkeleton() {
  return (
    <Skeleton.Root
      label="Loading email"
      class="mx-auto flex size-full max-w-3xl flex-col gap-4 overflow-hidden px-4 pt-6 touch:pt-(--mobile-content-inset-top)"
    >
      <div class="flex flex-col gap-2">
        <Skeleton.Line size="lg" width="1/2" />
        <Skeleton.Box radius="full" class="h-6 w-24" />
      </div>
      <For each={MESSAGES}>
        {() => (
          <div class="flex flex-col gap-3 rounded-xl border border-edge-muted p-4">
            <div class="flex items-center gap-2">
              <Skeleton.Circle size={8} />
              <div class="flex min-w-0 flex-1 flex-col">
                <Skeleton.Line width={160} />
                <Skeleton.Line size="xs" width={112} />
              </div>
            </div>
            <Skeleton.Text lines={4} />
          </div>
        )}
      </For>
    </Skeleton.Root>
  );
}
