import ArrowClockwiseIcon from '@icon/system/regular/arrow-clockwise.svg';
import WarningIcon from '@icon/system/regular/warning-circle.svg';
import { Button } from '@ui/components/Button';
import { Skeleton } from '@ui/components/Skeleton';
import { cn } from '@ui/utils/classname';
import { For, Show } from 'solid-js';
import type { DatabaseViewState } from '../core/view-state';
import {
  DATABASE_ROW_HEIGHT,
  databaseTableTracks,
} from './database-table-layout';

/** Records that could not be shown, with a way to ask again. */
export function DatabaseLoadFailure(props: {
  title: string;
  message: string;
  onRetry: () => void;
}) {
  return (
    <div
      role="alert"
      class="flex flex-1 flex-col items-center justify-center gap-3 p-8 text-center"
    >
      <WarningIcon class="size-7 text-ink-muted" />
      <p class="text-sm font-medium">{props.title}</p>
      <p class="max-w-96 text-xs text-ink-muted">{props.message}</p>
      <Button variant="ghost" size="sm" class="gap-2" onClick={props.onRetry}>
        <ArrowClockwiseIcon class="size-3.5" />
        Try again
      </Button>
    </div>
  );
}

const COLUMN_WIDTHS = [undefined, undefined, undefined, undefined];
const ROW_WIDTHS = [96, 128, 80, 112, 88];

/** A table view's records before they arrive: the header row and a grid. */
export function TableSkeleton(props: {
  toolbar?: boolean;
  contentClass?: string;
  label?: string;
}) {
  return (
    <Skeleton.Root
      label={props.label ?? 'Loading records'}
      class="flex min-h-0 flex-1 flex-col"
    >
      <Show when={props.toolbar}>
        <div class="flex shrink-0 items-center gap-2 px-4 py-1.5">
          <Skeleton.Box radius="full" class="h-8 w-24" />
          <Skeleton.Box radius="full" class="h-8 w-16" />
        </div>
      </Show>
      <div
        class={cn(
          '@container/database-grid min-h-0 min-w-0 flex-1 overflow-hidden bg-panel',
          props.contentClass
        )}
      >
        <div
          class="grid w-max min-w-full"
          style={{
            'grid-template-columns': databaseTableTracks(COLUMN_WIDTHS),
          }}
        >
          <div class="col-span-full grid min-h-10 grid-cols-subgrid border-b border-edge-muted">
            <div class="border-r border-edge-muted/50" />
            <For each={COLUMN_WIDTHS}>
              {() => (
                <div class="flex items-center border-r border-edge-muted/50 px-2">
                  <Skeleton.Line size="xs" width={56} />
                </div>
              )}
            </For>
          </div>
          <For each={ROW_WIDTHS}>
            {(width, index) => (
              <div
                class="col-span-full grid grid-cols-subgrid border-b border-edge-muted/60"
                style={{ height: `${DATABASE_ROW_HEIGHT}px` }}
              >
                <div class="border-r border-edge-muted/40" />
                <For each={COLUMN_WIDTHS}>
                  {(_, column) => (
                    <div class="flex items-center border-r border-edge-muted/40 px-2">
                      <Show when={column() < 2}>
                        <Skeleton.Line
                          size="sm"
                          width={
                            column() === 0 ? width : 40 + (index() % 3) * 8
                          }
                        />
                      </Show>
                    </div>
                  )}
                </For>
              </div>
            )}
          </For>
        </div>
      </div>
    </Skeleton.Root>
  );
}

/** A board view's lanes before its cards arrive. */
export function BoardSkeleton() {
  return <Skeleton.Board label="Loading board" class="flex-1" />;
}

/** The records area in the shape of the view that will draw it. */
export function RecordsSkeleton(props: {
  layout: DatabaseViewState['layout']['kind'];
  toolbar?: boolean;
  contentClass?: string;
}) {
  return (
    <Show
      when={props.layout === 'board'}
      fallback={
        <TableSkeleton
          toolbar={props.toolbar}
          contentClass={props.contentClass}
        />
      }
    >
      <BoardSkeleton />
    </Show>
  );
}
