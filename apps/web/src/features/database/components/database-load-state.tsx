import ArrowClockwiseIcon from '@icon/system/regular/arrow-clockwise.svg';
import WarningIcon from '@icon/system/regular/warning-circle.svg';
import { Button } from '@ui/components/Button';
import { Skeleton } from '@ui/components/Skeleton';
import { Show } from 'solid-js';
import type { DatabaseViewState } from '../core/view-state';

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

/** A table view's records before they arrive: the header row and a grid. */
export function TableSkeleton(props: { toolbar?: boolean }) {
  return (
    <Skeleton.Table
      label="Loading records"
      toolbar={props.toolbar ?? false}
      class="flex-1"
    />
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
}) {
  return (
    <Show
      when={props.layout === 'board'}
      fallback={<TableSkeleton toolbar={props.toolbar} />}
    >
      <BoardSkeleton />
    </Show>
  );
}
