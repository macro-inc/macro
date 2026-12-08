import { t } from '@app/lib/i18n';
import { Skeleton } from '@ui/components/Skeleton';
import { For } from 'solid-js';

export function ConversationSkeleton(props: { rows?: number }) {
  return (
    <Skeleton.Root label={t('agentWork.loadingConversations')} class="shrink-0">
      <For each={Array.from({ length: props.rows ?? 6 })}>
        {() => (
          <div class="flex h-(--sidebar-row-height) min-w-0 items-center gap-(--sidebar-label-gap) px-(--sidebar-item-inset) touch:h-11">
            <span class="flex size-(--sidebar-icon-slot) items-center justify-center">
              <Skeleton.Circle size={4} class="size-2" />
            </span>
            <Skeleton.Line size="sm" width="2/3" />
          </div>
        )}
      </For>
    </Skeleton.Root>
  );
}
