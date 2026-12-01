import { ListSkeleton } from '@app/components/view-shell/ListSkeleton';
import { t } from '@app/lib/i18n';
import { For } from 'solid-js';

/** Loading rows at the size of the agent rows they stand in for. */
export function PersonifiedAgentSkeleton(props: { rows?: number }) {
  return (
    <ListSkeleton.Root label={t('agentWork.loadingAgents')} class="shrink-0">
      <For each={Array.from({ length: props.rows ?? 3 })}>
        {() => (
          <ListSkeleton.Row class="h-auto gap-3 py-2">
            <ListSkeleton.Bar class="size-[42px] shrink-0" />
            <span class="flex min-w-0 flex-1 flex-col gap-2.5">
              <ListSkeleton.Bar class="h-3 w-2/5" />
              <ListSkeleton.Bar class="h-2.5 w-4/5" />
            </span>
          </ListSkeleton.Row>
        )}
      </For>
    </ListSkeleton.Root>
  );
}
