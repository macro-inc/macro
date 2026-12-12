import { t } from '@app/lib/i18n';
import { Skeleton, type SkeletonWidth } from '@ui/components/Skeleton';
import { For, Show } from 'solid-js';

const TITLE_WIDTHS: readonly SkeletonWidth[] = [
  '3/5',
  '4/5',
  '1/2',
  '2/3',
  '3/4',
  '1/2',
];

export function AgentSessionListSkeleton(props: { loadingMore?: boolean }) {
  return (
    <Skeleton.Root
      label={
        props.loadingMore
          ? t('agentsView.loadingMoreConversations')
          : t('agentsView.loadingConversations')
      }
      class="flex shrink-0 flex-col gap-(--sidebar-row-gap)"
    >
      <For each={props.loadingMore ? TITLE_WIDTHS.slice(0, 3) : TITLE_WIDTHS}>
        {(width, index) => (
          <div
            class="flex min-w-0 items-center gap-(--sidebar-label-gap) px-(--sidebar-item-inset)"
            classList={{
              'h-12': index() % 3 === 1,
              'h-(--sidebar-row-height) touch:h-11': index() % 3 !== 1,
            }}
          >
            <div class="flex size-(--sidebar-icon-slot) shrink-0 items-center justify-center">
              <Skeleton.Circle size={4} class="size-1.5" />
            </div>
            <div class="flex min-w-0 flex-1 flex-col">
              <div class="flex items-center gap-3">
                <Skeleton.Line size="sm" width={width} class="flex-1" />
                <Skeleton.Line size="xs" width={20} />
              </div>
              <Show when={index() % 3 === 1}>
                <Skeleton.Line size="xs" width="2/3" />
              </Show>
            </div>
          </div>
        )}
      </For>
    </Skeleton.Root>
  );
}
