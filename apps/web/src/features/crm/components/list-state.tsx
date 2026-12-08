import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import EmptyStateCompaniesGraphic from '@design/empty-state-companies.svg';
import EmptyStateNoAccessGraphic from '@design/empty-state-no-access.svg';
import EmptyStateNoFilterMatchGraphic from '@design/empty-state-no-filter-match.svg';
import EmptyStateNoSearchMatchGraphic from '@design/empty-state-no-search-match.svg';
import { Button, cn, EmptyStatePanel } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { type Component, For, type JSX, Show } from 'solid-js';

/** Presentational states for CRM lists; the caller owns the query and actions. */
export function CrmListEmpty(props: {
  title: string;
  description?: JSX.Element;
  graphic?: Component<{ class?: string }>;
  action?: { label: string; onClick: () => void };
  filtered?: boolean;
}) {
  return (
    <EmptyStatePanel
      centered
      topSpacerClass="grow-[0.5] basis-0 mobile:basis-0"
      graphic={
        props.filtered
          ? EmptyStateNoFilterMatchGraphic
          : (props.graphic ?? EmptyStateCompaniesGraphic)
      }
      title={props.title}
      description={props.description}
      primaryAction={props.action}
    />
  );
}

export function CrmListSearchEmpty(props: {
  title: string;
  description?: string;
  onClearSearch?: () => void;
}) {
  return (
    <EmptyStatePanel
      centered
      topSpacerClass="grow-[0.5] basis-0 mobile:basis-0"
      graphic={EmptyStateNoSearchMatchGraphic}
      title={props.title}
      description={props.description ?? 'Try a different search.'}
      primaryAction={
        props.onClearSearch
          ? { label: 'Clear search', onClick: props.onClearSearch }
          : undefined
      }
    />
  );
}

export function CrmListError(props: {
  title?: string;
  onRetry: () => Promise<unknown>;
}) {
  return (
    <EmptyStatePanel
      centered
      topSpacerClass="grow-[0.5] basis-0 mobile:basis-0"
      graphic={EmptyStateNoAccessGraphic}
      description={t('crm.listReloadHelp')}
      title={props.title ?? t('crm.listLoadFailed')}
      primaryAction={{
        label: t('crm.tryAgain'),
        onClick: () => fireAndForget(props.onRetry(), 'crm'),
      }}
    />
  );
}

const ROW_WIDTHS = [160, 128, 192, 144, 176, 112] as const;

/** `panel` draws the information panel's 32px item rows at its text edge. */
export function CrmListSkeleton(props: {
  label?: string;
  count?: number;
  panel?: boolean;
}) {
  return (
    <Skeleton.Root
      label={props.label ?? 'Loading CRM list'}
      class="@container/crm-skeleton w-full shrink-0 overflow-hidden py-1"
    >
      <For each={Array.from({ length: props.count ?? 6 })}>
        {(_, index) => (
          <Show
            when={!props.panel}
            fallback={
              <div class="flex h-8 min-w-0 items-center gap-1.5 px-(--sidebar-item-inset)">
                <Skeleton.Box radius="sm" class="size-4" />
                <Skeleton.Line
                  size="sm"
                  width={ROW_WIDTHS[index() % ROW_WIDTHS.length]}
                  class="max-w-full"
                />
              </div>
            }
          >
            <div class="flex h-10 min-w-0 items-center gap-2 px-3 touch:h-11">
              <div class="size-4 shrink-0" />
              <Skeleton.Box radius="sm" class="size-4" />
              <div class="min-w-0 flex-1">
                <Skeleton.Line
                  size="sm"
                  width={ROW_WIDTHS[index() % ROW_WIDTHS.length]}
                  class="max-w-full"
                />
              </div>
              <Skeleton.Line
                size="xs"
                width={80}
                class="hidden @lg/crm-skeleton:flex"
              />
              <Skeleton.Line
                size="xs"
                width={64}
                class="hidden @3xl/crm-skeleton:flex"
              />
              <div class="flex w-12 shrink-0 justify-end @lg/crm-skeleton:w-20">
                <Skeleton.Line size="xs" width={40} />
              </div>
            </div>
          </Show>
        )}
      </For>
    </Skeleton.Root>
  );
}

/**
 * A failed request, kept distinct from an empty list, with a retry. `inline`
 * sets it at a side panel section's text edge, like the panel's other alerts.
 */
export function CrmListRetry(props: {
  message: string;
  onRetry: () => Promise<unknown>;
  inline?: boolean;
}) {
  return (
    <div
      role={props.inline ? 'alert' : undefined}
      class={cn(
        'flex items-center gap-2 text-xs text-ink-muted',
        props.inline ? 'justify-between' : 'justify-center p-3 text-center'
      )}
    >
      <span>{props.message}</span>
      <Button
        variant="ghost"
        size={props.inline ? 'xs' : 'sm'}
        onClick={() => fireAndForget(props.onRetry(), 'crm')}
      >
        Retry
      </Button>
    </div>
  );
}
