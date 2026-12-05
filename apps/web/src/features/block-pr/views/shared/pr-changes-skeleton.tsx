import { ListSkeleton } from '@app/components/view-shell/ListSkeleton';
import { t } from '@app/lib/i18n';
import { Card, cn } from '@ui';
import { For } from 'solid-js';

/** Match PR file cards rather than substituting a generic page-sized shimmer. */
export function PrChangesSkeleton(props: { contentClass?: string }) {
  return (
    <ListSkeleton.Root label={t('prPage.loading')} class="w-full">
      <div
        class={cn(
          'flex min-w-0 flex-col gap-3 p-3 pb-24 px-0',
          props.contentClass
        )}
      >
        <For each={[0, 1, 2]}>
          {() => (
            <Card
              variant="filled"
              offset={2}
              class="shrink-0 overflow-clip border-0"
            >
              <Card.Header class="h-12 flex-row items-center gap-1 bg-surface px-1.5 py-0">
                <ListSkeleton.Bar class="size-4 shrink-0" />
                <ListSkeleton.Bar class="h-3 w-1/2 max-w-56" />
                <div class="ml-auto flex shrink-0 items-center gap-2">
                  <ListSkeleton.Bar class="h-2.5 w-8" />
                  <ListSkeleton.Bar class="h-2.5 w-8" />
                </div>
              </Card.Header>
              <Card.Body class="px-0 py-2">
                <For
                  each={['w-4/5', 'w-2/3', 'w-5/6', 'w-1/2', 'w-3/4', 'w-3/5']}
                >
                  {(width) => (
                    <ListSkeleton.Row class="h-5 gap-3 px-3 touch:h-5">
                      <ListSkeleton.Bar class="h-2 w-4 shrink-0" />
                      <ListSkeleton.Bar class="h-2 w-4 shrink-0" />
                      <div class="min-w-0 flex-1">
                        <ListSkeleton.Bar class={cn('h-2.5', width)} />
                      </div>
                    </ListSkeleton.Row>
                  )}
                </For>
              </Card.Body>
            </Card>
          )}
        </For>
      </div>
    </ListSkeleton.Root>
  );
}
