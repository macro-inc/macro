import {
  EntityIcon,
  type EntityIconSelector,
} from '@core/component/EntityIcon';
import { cn } from '@ui';
import { type JSX, Show } from 'solid-js';

/**
 * A list row with its icon, title, an optional body and a line about it,
 * opening when it can.
 */
export function PlainRow(props: {
  icon: EntityIconSelector;
  title: string;
  /** Between the title and the meta line, such as a message's words. */
  body?: JSX.Element;
  meta: string;
  /** The button's name; `Open <title>` unless given. */
  label?: string;
  onOpen?: (event: MouseEvent) => void;
  muted?: boolean;
  deleted?: boolean;
}) {
  const content = (): JSX.Element => (
    <>
      <span class="mt-0.5 size-4 shrink-0">
        <EntityIcon targetType={props.icon} size="sm" />
      </span>
      <span class="min-w-0 flex-1">
        <span
          class={cn(
            'block truncate text-sm font-medium',
            props.deleted && 'line-through'
          )}
        >
          {props.title}
        </span>
        <Show when={props.body}>
          {(body) => (
            <span class="mt-0.5 block min-w-0 truncate text-sm text-ink-muted">
              {body()}
            </span>
          )}
        </Show>
        <span class="mt-1 block truncate text-xs text-ink-extra-muted">
          {props.meta}
        </span>
      </span>
    </>
  );
  return (
    <div data-card-row class="min-w-0">
      <Show
        when={props.onOpen}
        fallback={
          <div
            class={cn(
              'mx-1 flex min-w-0 items-start gap-2 rounded-xl px-2 py-2',
              props.muted && 'opacity-60'
            )}
          >
            {content()}
          </div>
        }
      >
        {(onOpen) => (
          <button
            type="button"
            class={cn(
              'mx-1 flex w-full min-w-0 items-start gap-2 rounded-xl px-2 py-2 text-left touch:min-h-[44px] not-touch:hover:bg-list-hover focus-visible:bg-list-hover'
            )}
            aria-label={props.label ?? `Open ${props.title}`}
            onClick={(event) => onOpen()(event)}
          >
            {content()}
          </button>
        )}
      </Show>
    </div>
  );
}
