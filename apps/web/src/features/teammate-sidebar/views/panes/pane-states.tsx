import { ListSkeleton } from '@app/components/view-shell/ListSkeleton';
import { t } from '@app/lib/i18n';
import { Button } from '@ui';
import { For, type JSX, Show } from 'solid-js';

/** Rows of placeholder at the height a pane's rows load at. */
export function PaneLoading(props: { rows?: number }) {
  return (
    <ListSkeleton.Root label={t('teammateSidebar.loading')} class="px-2 py-3">
      <For each={Array.from({ length: props.rows ?? 4 })}>
        {(_, index) => (
          <ListSkeleton.Row>
            <ListSkeleton.Bar class="size-4 rounded-md" />
            <ListSkeleton.Bar class={index() % 2 ? 'w-2/3' : 'w-1/2'} />
          </ListSkeleton.Row>
        )}
      </For>
    </ListSkeleton.Root>
  );
}

/** A pane with nothing to show: what would be here, and why it isn't. */
export function PaneMessage(props: {
  title: string;
  description?: string;
  action?: JSX.Element;
}) {
  return (
    <div class="flex flex-col items-center gap-1 px-6 py-10 text-center">
      <p class="text-sm font-medium text-ink">{props.title}</p>
      <Show when={props.description}>
        <p class="text-sm text-ink-muted">{props.description}</p>
      </Show>
      <Show when={props.action}>
        <div class="mt-3">{props.action}</div>
      </Show>
    </div>
  );
}

/** A read that failed, with a way to try again. */
export function PaneError(props: { title: string; onRetry: () => void }) {
  return (
    <PaneMessage
      title={props.title}
      action={
        <Button variant="secondary" size="sm" onClick={() => props.onRetry()}>
          {t('teammateSidebar.retry')}
        </Button>
      }
    />
  );
}

/** A pane's heading row: what it is, and a short fact on the right. */
export function PaneHeading(props: { title: string; detail?: JSX.Element }) {
  return (
    <div class="flex items-baseline justify-between gap-3 px-4 pt-4 pb-2">
      <h3 class="text-base font-semibold text-ink">{props.title}</h3>
      <Show when={props.detail}>
        <span class="min-w-0 truncate text-xs text-ink-muted">
          {props.detail}
        </span>
      </Show>
    </div>
  );
}
