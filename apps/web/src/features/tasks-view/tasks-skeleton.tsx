import { Skeleton } from '@ui/components/Skeleton';
import { For, Match, Switch } from 'solid-js';
import type { TasksViewState } from './types';

const BAR_OFFSETS = ['8%', '22%', '4%', '34%', '16%', '28%'];
const BAR_WIDTHS = ['30%', '18%', '42%', '24%', '36%', '20%'];

/** A timeline before its rows arrive: a label column and a bar per row. */
export function GanttSkeleton(props: { label: string; rows?: number }) {
  const rows = () => Array.from({ length: props.rows ?? 6 }, (_, i) => i);
  return (
    <Skeleton.Root
      label={props.label}
      class="flex min-h-0 flex-1 flex-col overflow-hidden"
    >
      <span class="h-10 shrink-0 border-b border-edge-muted" />
      <For each={rows()}>
        {(row) => (
          <span class="flex h-9 shrink-0 items-center border-b border-edge-muted">
            <span class="flex w-60 shrink-0 items-center gap-2 px-3 touch:hidden">
              <Skeleton.Box radius="sm" class="size-4" />
              <Skeleton.Line size="sm" width="3/5" />
            </span>
            <span class="relative h-full min-w-0 flex-1">
              <span
                class="absolute top-2 h-5"
                style={{
                  left: BAR_OFFSETS[row % BAR_OFFSETS.length],
                  width: BAR_WIDTHS[row % BAR_WIDTHS.length],
                }}
              >
                <Skeleton.Box radius="md" class="size-full" />
              </span>
            </span>
          </span>
        )}
      </For>
    </Skeleton.Root>
  );
}

/** Task rows before the first page: checkbox, title and meta at the row height. */
export function TaskRowsSkeleton(props: { label?: string; count?: number }) {
  return (
    <Skeleton.List
      label={props.label ?? 'Loading tasks'}
      count={props.count ?? 8}
      variant="entity"
      class="min-h-0 flex-1 overflow-hidden px-2"
    />
  );
}

/** Tasks in the shape of the layout that will draw them. */
export function TasksSkeleton(props: { layout: TasksViewState['layout'] }) {
  return (
    <Switch fallback={<TaskRowsSkeleton />}>
      <Match when={props.layout === 'board'}>
        <Skeleton.Board label="Loading tasks" class="min-h-0 flex-1" />
      </Match>
      <Match when={props.layout === 'gantt'}>
        <GanttSkeleton label="Loading timeline" />
      </Match>
    </Switch>
  );
}
