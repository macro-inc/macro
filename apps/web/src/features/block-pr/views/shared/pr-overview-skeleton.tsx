import { t } from '@app/lib/i18n';
import { Card, cn, Skeleton, Tabs } from '@ui';
import { For, Show } from 'solid-js';

/** Keep the loaded title and wrapping metadata geometry inside the real band. */
export function PrHeaderSkeleton(props: { metadataClass?: string }) {
  return (
    <Skeleton.Root label={t('prPage.loading')}>
      <div class="flex min-w-0 flex-col gap-4">
        <div class="flex min-w-0 items-start gap-2.5 touch:gap-2">
          <div class="pt-1">
            <Skeleton.Box radius="full" class="size-6 touch:size-5" />
          </div>
          <div class="flex min-w-0 flex-1 items-center gap-2 text-2xl leading-snug touch:text-xl">
            <div class="flex h-lh min-w-0 flex-1 items-center touch:min-h-9">
              <Skeleton.Box radius="full" class="h-5 w-4/5 touch:h-4" />
            </div>
            <Skeleton.Box radius="full" class="size-7 shrink-0 touch:size-9" />
          </div>
        </div>
        <div
          class={cn(
            'flex min-w-0 flex-wrap items-center gap-2',
            props.metadataClass
          )}
        >
          <Skeleton.Box radius="full" class="h-7 w-32 max-w-full touch:h-9" />
          <Skeleton.Box radius="full" class="h-7 w-40 max-w-full touch:h-9" />
          <div class="contents touch:flex touch:w-full">
            <Skeleton.Box radius="full" class="h-7 w-44 max-w-full touch:h-9" />
          </div>
        </div>
      </div>
    </Skeleton.Root>
  );
}

/**
 * The tab bar while the page loads: the real tabs' footprint, inert and
 * covered by one shimmer, so nothing moves when the live tabs replace it.
 */
export function PrTabsSkeleton(props: {
  size?: 'xs' | 'sm' | 'md' | 'lg';
  fullWidth?: boolean;
}) {
  return (
    <Skeleton.Root
      label={t('prPage.loading')}
      class={cn('relative', props.fullWidth && 'w-full')}
    >
      <div class="invisible" inert aria-hidden="true">
        <Tabs
          aria-label={t('prPage.sections')}
          value="overview"
          onChange={() => {}}
          size={props.size ?? 'md'}
          touch="pill"
          fullWidth={props.fullWidth}
          options={[
            { value: 'overview', label: t('prPage.overview') },
            { value: 'changes', label: t('prPage.changes') },
          ]}
        />
      </div>
      <Skeleton.Box radius="full" class="absolute inset-0" />
    </Skeleton.Root>
  );
}

function PrMergeBoxSkeleton(props: { phone?: boolean }) {
  return (
    <Card
      variant="raised"
      offset={2}
      class={cn(
        'overflow-hidden bg-surface not-touch:shadow-(--elevation-ambient-shadow)! after:hidden touch:border-0',
        props.phone &&
          'rounded-none pb-[var(--mobile-content-inset-bottom,var(--safe-bottom,0px))]'
      )}
    >
      <Card.Header
        class="flex-row items-center gap-3 text-sm leading-5"
        classList={{ 'py-5': props.phone }}
      >
        <div class="flex h-lh w-6 shrink-0 self-start items-center justify-center">
          <Skeleton.Box radius="full" class="size-5" />
        </div>
        <div class="flex min-w-0 flex-1 flex-col gap-1">
          <div class="flex h-5 items-center">
            <Skeleton.Box radius="full" class="h-3 w-1/2" />
          </div>
          <div class="flex h-5 items-center">
            <Skeleton.Box radius="full" class="h-2.5 w-2/3" />
          </div>
        </div>
      </Card.Header>
      <div class="px-4">
        <div class="flex h-8 min-w-0 items-center gap-2 px-0 touch:h-11">
          <Skeleton.Box radius="full" class="size-4 shrink-0" />
          <Skeleton.Box radius="full" class="h-3 w-1/2" />
        </div>
      </div>
      <div class="p-1.5">
        <div class="rounded-md bg-inset">
          <Card.Body>
            <For each={['w-3/5', 'w-4/5', 'w-1/2']}>
              {(width) => (
                <div class="flex h-8 min-w-0 items-center gap-2 px-0 touch:h-11">
                  <Skeleton.Box radius="full" class="size-4 shrink-0" />
                  <Skeleton.Box radius="full" class={cn('h-3', width)} />
                </div>
              )}
            </For>
            <div class="flex h-8 min-w-0 items-center gap-2 px-0 touch:h-11">
              <Skeleton.Box radius="full" class="size-4 shrink-0" />
              <Skeleton.Box radius="full" class="h-3 w-28" />
            </div>
          </Card.Body>
        </div>
      </div>
      <Card.Footer
        class="justify-end border-0"
        classList={{ 'py-5': props.phone }}
      >
        <Skeleton.Box radius="full" class="h-7 w-24 touch:h-9" />
      </Card.Footer>
    </Card>
  );
}

/** Match description and Discussion; the phone Card owns the bottom inset. */
export function PrOverviewSkeleton(
  props: { mergeCard?: boolean; phone?: boolean } = {}
) {
  return (
    <Skeleton.Root
      label={t('prPage.loading')}
      class={props.phone ? 'flex w-full flex-1 flex-col' : 'w-full'}
    >
      <div class={props.phone ? 'px-(--mobile-chrome-gutter)' : undefined}>
        <section class="flex min-w-0 flex-col gap-3 py-6">
          <div class="flex items-center gap-2">
            <Skeleton.Box
              radius="full"
              class="size-(--user-icon-width) shrink-0 touch:size-8"
            />
            <Skeleton.Box radius="full" class="h-3 w-24" />
            <Skeleton.Box radius="full" class="h-2.5 w-16" />
          </div>
          <div class="flex flex-col gap-2 py-1">
            <For each={['w-full', 'w-5/6', 'w-3/5']}>
              {(width) => (
                <Skeleton.Box radius="full" class={cn('h-3', width)} />
              )}
            </For>
          </div>
        </section>
        <section class="flex min-w-0 flex-col gap-2 py-5">
          <div class="flex items-center justify-between gap-3 py-1">
            <Skeleton.Box radius="full" class="h-5 w-28" />
            <Skeleton.Box radius="full" class="h-5 w-24" />
          </div>
          <div class="flex min-w-0 flex-col gap-2">
            <For each={['w-4/5', 'w-3/5', 'w-5/6']}>
              {(width) => (
                <article class="flex min-w-0 items-start gap-3 py-3">
                  <Skeleton.Box
                    radius="full"
                    class="size-(--user-icon-width) shrink-0 touch:size-8"
                  />
                  <div class="flex min-w-0 flex-1 flex-col gap-2">
                    <div class="flex h-5 items-center gap-2">
                      <Skeleton.Box radius="full" class="h-3 w-24" />
                      <Skeleton.Box radius="full" class="h-2.5 w-16" />
                    </div>
                    <div class="flex flex-col gap-2 py-1">
                      <Skeleton.Box radius="full" class={cn('h-3', width)} />
                      <Skeleton.Box radius="full" class="h-3 w-1/2" />
                    </div>
                  </div>
                </article>
              )}
            </For>
          </div>
        </section>
      </div>
      <Show when={props.mergeCard ?? true}>
        <div class={props.phone ? 'mt-auto' : undefined}>
          <PrMergeBoxSkeleton phone={props.phone} />
        </div>
      </Show>
    </Skeleton.Root>
  );
}

/** The real dock owns width and visibility; only its loading content changes. */
export function PrDetailsSkeleton() {
  return (
    <Skeleton.Root label={t('prPage.loading')}>
      <div class="flex min-w-0 flex-col gap-5 px-4 py-2">
        <For each={[4, 2, 3, 3]}>
          {(rows) => (
            <section class="flex min-w-0 flex-col">
              <div class="flex h-8 min-w-0 items-center justify-between px-0 touch:h-11">
                <Skeleton.Box radius="full" class="h-2.5 w-20" />
                <Skeleton.Box radius="full" class="h-2.5 w-8" />
              </div>
              <For each={Array.from({ length: rows })}>
                {() => (
                  <div class="flex h-7.5 min-w-0 items-center gap-2 px-0">
                    <Skeleton.Box radius="full" class="size-4 shrink-0" />
                    <Skeleton.Box radius="full" class="h-2.5 w-2/3" />
                  </div>
                )}
              </For>
            </section>
          )}
        </For>
      </div>
    </Skeleton.Root>
  );
}
