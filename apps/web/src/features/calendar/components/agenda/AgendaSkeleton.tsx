import { ListSkeleton } from '@app/components/view-shell/ListSkeleton';
import { t } from '@app/lib/i18n';
import { For } from 'solid-js';

function EventRows() {
  return (
    <For each={[0, 1]}>
      {() => (
        <ListSkeleton.Row class="h-auto w-full max-w-2xl items-start gap-3 px-5 py-1 touch:h-auto">
          <div class="w-16 shrink-0 pt-2 text-xs">
            <div class="flex h-lh items-center">
              <ListSkeleton.Bar class="w-10" />
            </div>
          </div>
          <div class="relative min-w-0 flex-1 rounded-lg border border-transparent px-4 py-2">
            <ListSkeleton.Bar class="absolute inset-y-2 left-1 h-auto w-1 rounded-sm" />
            <div class="flex h-lh items-center text-sm">
              <ListSkeleton.Bar class="w-1/2" />
            </div>
            <div class="flex h-lh items-center text-xs">
              <ListSkeleton.Bar class="w-24" />
            </div>
          </div>
        </ListSkeleton.Row>
      )}
    </For>
  );
}

/** Reuses the loaded day's heading while its occurrence source is pending. */
export function AgendaSkeletonRows() {
  return (
    <ListSkeleton.Root label={t('common.loading')}>
      <EventRows />
    </ListSkeleton.Root>
  );
}

/** Keeps route loading at the same heading, time-column and event-row geometry. */
export function AgendaSkeleton() {
  return (
    <ListSkeleton.Root
      label={t('common.loading')}
      class="w-full overflow-hidden"
    >
      <div class="flex flex-col gap-6">
        <For each={[0, 1, 2]}>
          {() => (
            <div>
              <div class="border-b border-edge px-5 py-3 text-sm">
                <div class="flex h-lh items-center">
                  <ListSkeleton.Bar class="w-24" />
                </div>
                <div class="flex h-lh items-center">
                  <ListSkeleton.Bar class="w-16" />
                </div>
              </div>
              <EventRows />
            </div>
          )}
        </For>
      </div>
    </ListSkeleton.Root>
  );
}
