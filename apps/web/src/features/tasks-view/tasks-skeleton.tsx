import { t } from '@app/lib/i18n';
import { Skeleton } from '@ui/components/Skeleton';
import { cn } from '@ui/utils/classname';
import { For, Match, Switch } from 'solid-js';
import type { TasksViewState } from './types';

const BAR_OFFSETS = ['8%', '22%', '4%', '34%', '16%', '28%'];
const BAR_WIDTHS = ['30%', '18%', '42%', '24%', '36%', '20%'];
const TASK_TITLE_WIDTHS = [144, 208, 128, 176, 112, 192];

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
            <span class="flex w-60 shrink-0 items-center gap-2 px-3">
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

/** Task rows before the first page, or inside the list once its frame exists. */
export function TaskRowsSkeleton(props: { insideList?: boolean }) {
  return (
    <Skeleton.Root
      label={t('tasksView.loadingTasks')}
      class={cn(
        'min-h-0 flex-1 overflow-hidden',
        !props.insideList && '@container/u-list pt-1 touch:pt-0'
      )}
    >
      <div
        class={cn(
          !props.insideList && 'px-2 @min-[640px]/u-list:px-3 mobile:px-1'
        )}
      >
        <For each={TASK_TITLE_WIDTHS}>
          {(width) => (
            <div class="mx-1 flex min-h-10 min-w-0 items-center gap-2 px-2 mobile:mx-0 mobile:min-h-11">
              <Skeleton.Box radius="sm" class="size-4" />
              <Skeleton.Circle size={4} />
              <div class="min-w-0 flex-1">
                <Skeleton.Line size="sm" width={width} class="max-w-full" />
              </div>
              <Skeleton.Line size="xs" width={40} />
            </div>
          )}
        </For>
      </div>
    </Skeleton.Root>
  );
}

/** Tasks in the shape of the layout that will draw them. */
export function TasksSkeleton(props: { layout: TasksViewState['layout'] }) {
  return (
    <Switch fallback={<TaskRowsSkeleton />}>
      <Match when={props.layout === 'board'}>
        <Skeleton.Board
          label={t('tasksView.loadingTasks')}
          class="min-h-0 flex-1"
        />
      </Match>
      <Match when={props.layout === 'gantt'}>
        <GanttSkeleton label={t('tasksView.loadingTimeline')} />
      </Match>
    </Switch>
  );
}
