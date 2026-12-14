import { t } from '@app/lib/i18n';
import { Skeleton } from '@ui/components/Skeleton';
import { For } from 'solid-js';

function EventRows() {
  return (
    <For each={[0, 1]}>
      {() => (
        <div class="flex w-full max-w-2xl min-w-0 items-start gap-3 px-5 py-1">
          <div class="w-16 shrink-0 pt-2">
            <Skeleton.Line size="xs" width={40} />
          </div>
          <div class="relative min-w-0 flex-1 rounded-lg border border-transparent px-4 py-2">
            <Skeleton.Box radius="sm" class="absolute inset-y-2 left-1 w-1" />
            <Skeleton.Line width="1/2" />
            <Skeleton.Line size="xs" width={96} />
          </div>
        </div>
      )}
    </For>
  );
}

/** Reuses the loaded day's heading while its occurrence source is pending. */
export function AgendaSkeletonRows() {
  return (
    <Skeleton.Root label={t('common.loading')}>
      <EventRows />
    </Skeleton.Root>
  );
}

/** Keeps route loading at the same heading, time-column and event-row geometry. */
export function AgendaSkeleton(props: { immediate?: boolean }) {
  return (
    <Skeleton.Root
      label={t('common.loading')}
      delay={props.immediate ? 0 : undefined}
      class={
        props.immediate
          ? 'w-full overflow-hidden animate-none!'
          : 'w-full overflow-hidden'
      }
    >
      <div class="flex flex-col gap-6">
        <For each={[0, 1, 2]}>
          {() => (
            <div>
              <div class="border-b border-edge px-5 py-3">
                <Skeleton.Line width={96} />
                <Skeleton.Line width={64} />
              </div>
              <EventRows />
            </div>
          )}
        </For>
      </div>
    </Skeleton.Root>
  );
}
