import { Skeleton } from '@ui/components/Skeleton';
import { Show } from 'solid-js';

/** The records area of an embedded database, at the height it loads into. */
export function DatabaseGridSkeleton() {
  return (
    <Skeleton.Table
      label="Loading records"
      class="rounded-lg border border-edge-frame"
      rows={3}
      columns={2}
      toolbar={false}
    />
  );
}

/**
 * An embedded database before its code loads, drawn like `DocumentDatabase`'s
 * card so the document does not move when it arrives.
 */
export function DatabaseCardSkeleton(props: {
  name: string;
  collapsed?: boolean;
}) {
  return (
    <div
      role="region"
      aria-label={`Database: ${props.name}`}
      class="my-2 overflow-hidden"
    >
      <Skeleton.Root label="Loading database">
        <div class="flex min-h-10 min-w-0 items-center gap-2 py-1">
          <Skeleton.Box radius="sm" class="size-4" />
          <span class="min-w-0 flex-1 truncate text-sm font-semibold">
            {props.name}
          </span>
        </div>
        <Show when={!props.collapsed}>
          <DatabaseGridSkeleton />
        </Show>
      </Skeleton.Root>
    </div>
  );
}
