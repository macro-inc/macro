import { t } from '@app/lib/i18n';
import { useInfiniteScrollSentinel } from '@app/lib/primitives/infinite-scroll-sentinel';
import { Button } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { createSignal, Show } from 'solid-js';

/**
 * The end of a group with more tasks on the server. It requests the next page
 * whenever it is near the visible area and idle; a failed page waits for Retry.
 */
export function TaskListContinuationRow(props: {
  id: string;
  columnCount: number;
  isLoading: boolean;
  failed: boolean;
  onLoad: () => void;
}) {
  const [row, setRow] = createSignal<HTMLDivElement>();
  useInfiniteScrollSentinel({
    sentinel: row,
    hasNextPage: () => !props.failed,
    isFetchingNextPage: () => props.isLoading,
    fetchNextPage: () => props.onLoad(),
  });

  return (
    <div ref={setRow} id={props.id} role="row">
      <div
        role="gridcell"
        aria-colspan={props.columnCount}
        aria-busy={!props.failed}
        class="task-list-pane-cell my-1 flex min-h-9 items-center justify-center gap-2 text-sm text-ink-muted"
      >
        <Show
          when={props.failed}
          fallback={
            <Skeleton.Row
              label={t('tasksView.loadingMoreTasks')}
              variant="entity"
              class="w-full"
            />
          }
        >
          <span>{t('tasksView.loadMoreFailed')}</span>
          <Button
            variant="secondary"
            size="xs"
            data-owns-enter
            onClick={props.onLoad}
          >
            {t('common.retry')}
          </Button>
        </Show>
      </div>
    </div>
  );
}
