import { SearchOperatorText } from '@app/components/view-shell/search-operator-text';
import type { SearchOperatorCompletion } from '@app/features/next-soup/core/search-operator-completions';
import { t } from '@app/lib/i18n';
import { cn } from '@ui';
import { createEffect, For, on, Show } from 'solid-js';
import { match } from 'ts-pattern';

/**
 * What a row adds to the operator it writes, when that says something new: a
 * channel only when it shares its name with another.
 */
function rowDetail(row: SearchOperatorCompletion): string | undefined {
  return match(row)
    .with({ kind: 'person' }, ({ person }) =>
      person === 'me' ? t('searchOperators.you') : person.name
    )
    .with({ kind: 'channel' }, ({ channel }) => channel.detail)
    .otherwise(() => undefined);
}

/**
 * The operators and values the Search field offers for what is typed at its
 * end, each drawn as the field draws the operator it writes.
 */
export function SearchOperatorSuggestions(props: {
  rows: readonly SearchOperatorCompletion[];
  active: number;
  listId: string;
  onPick: (index: number) => void;
  /** In the page's flow, as the phone lists them, not as a menu. */
  inline?: boolean;
  /** The most the menu may take, in pixels; it scrolls past that. */
  maxHeight?: number;
}) {
  let list: HTMLDivElement | undefined;
  // A menu that scrolls keeps its highlighted row in view as arrows move it
  // and as its room changes. The new max-height is already on the list when
  // this runs: Solid applies bindings before effects.
  createEffect(
    on(
      [() => props.active, () => props.maxHeight],
      ([active]) => {
        if (!list || list.scrollHeight <= list.clientHeight) return;
        list.ownerDocument
          .getElementById(`${props.listId}-${active}`)
          ?.scrollIntoView({ block: 'nearest' });
      },
      { defer: true }
    )
  );
  return (
    <div
      ref={list}
      id={props.listId}
      role="listbox"
      aria-label={t('searchOperators.suggestions')}
      class={cn(
        'flex flex-col',
        props.inline
          ? 'w-full'
          : 'menu-surface w-full min-w-64 max-w-md rounded-xl p-1',
        props.maxHeight !== undefined && 'overflow-y-auto overscroll-contain'
      )}
      style={
        props.maxHeight === undefined
          ? undefined
          : { 'max-height': `${props.maxHeight}px` }
      }
    >
      <For each={props.rows}>
        {(row, index) => (
          <div
            id={`${props.listId}-${index()}`}
            role="option"
            aria-selected={props.active === index()}
            class={cn(
              'flex h-8 min-w-0 shrink-0 items-center gap-2 rounded-lg px-2 text-sm text-ink not-touch:hover:bg-hover touch:h-11',
              props.active === index() && 'bg-hover'
            )}
            // The field keeps focus, so a press picks rather than blurs.
            onPointerDown={(event) => event.preventDefault()}
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => props.onPick(index())}
          >
            <span class="min-w-0 flex-1 truncate whitespace-pre">
              <SearchOperatorText
                parts={[{ text: row.insert, operator: true }]}
              />
            </span>
            <Show when={rowDetail(row)}>
              {(detail) => (
                <span class="min-w-0 shrink truncate text-xs text-ink-extra-muted">
                  {detail()}
                </span>
              )}
            </Show>
          </div>
        )}
      </For>
    </div>
  );
}
