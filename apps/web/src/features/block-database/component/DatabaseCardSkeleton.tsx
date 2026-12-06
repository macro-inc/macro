import { Card } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { Show } from 'solid-js';
import { TableSkeleton } from '../../database/components/database-load-state';

/** The records area of an embedded database, at the height it loads into. */
export function DatabaseGridSkeleton() {
  return (
    <div class="flex h-96 min-h-0 flex-col border-t border-edge-divider">
      <TableSkeleton toolbar />
    </div>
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
    <Card
      variant="raised"
      role="region"
      aria-label={`Database: ${props.name}`}
      class="my-2 overflow-hidden"
    >
      <Skeleton.Root label="Loading database">
        <div class="flex min-w-0 items-center gap-2 px-3 py-2">
          <Skeleton.Box radius="sm" class="size-4" />
          <span class="min-w-0 flex-1 truncate text-sm font-semibold">
            {props.name}
          </span>
          <Skeleton.Box class="h-7 w-16" />
          <Skeleton.Box class="h-7 w-20" />
        </div>
        <Show when={!props.collapsed}>
          <DatabaseGridSkeleton />
        </Show>
      </Skeleton.Root>
    </Card>
  );
}
