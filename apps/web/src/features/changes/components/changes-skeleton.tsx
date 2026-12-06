import { Skeleton } from '@ui/components/Skeleton';
import { For } from 'solid-js';

const DIFF_LINE_WIDTHS = [280, 180, 340, 240, 120, 300] as const;

/** One file's diff: its header bar over a hunk of code lines. */
export function DiffHunkSkeleton() {
  return (
    <span class="flex flex-col overflow-hidden rounded-md border border-edge-muted">
      <span class="flex h-9 items-center gap-2 border-b border-edge-muted px-3">
        <Skeleton.Box radius="sm" class="size-4" />
        <Skeleton.Line size="xs" width={200} />
        <Skeleton.Line size="xs" width={48} class="ml-auto" />
      </span>
      <span class="flex flex-col py-2 font-mono">
        <For each={DIFF_LINE_WIDTHS}>
          {(width) => (
            <span class="flex items-center gap-4 px-3">
              <Skeleton.Line size="xs" width={16} />
              <Skeleton.Line size="xs" width={width} />
            </span>
          )}
        </For>
      </span>
    </span>
  );
}

/** The diff panel while one file's patch loads. */
export function DiffPatchSkeleton() {
  return (
    <Skeleton.Root label="Loading the diff" class="flex flex-col gap-3 p-3">
      <DiffHunkSkeleton />
    </Skeleton.Root>
  );
}

/** The changes pane while it loads: the file tree beside stacked diffs. */
export function ChangesSkeleton() {
  return (
    <Skeleton.Root
      label="Loading changes"
      class="flex min-h-0 flex-1 overflow-hidden"
    >
      <span class="flex w-56 shrink-0 flex-col gap-1 p-2 max-sm:hidden">
        <Skeleton.Line size="xs" width={80} class="px-1" />
        <Skeleton.List count={6} />
      </span>
      <span class="flex min-w-0 flex-1 flex-col gap-3 p-3">
        <DiffHunkSkeleton />
        <DiffHunkSkeleton />
      </span>
    </Skeleton.Root>
  );
}
