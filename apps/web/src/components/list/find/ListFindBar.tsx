import { t } from '@app/lib/i18n';
import { FindBar, useFindBarField } from '@core/component/FindBar';
import MagnifyingGlass from '@icon/system/regular/magnifying-glass.svg';
import { Hotkey, Tooltip } from '@ui';
import { Button } from '@ui/components/Button';
import { cn } from '@ui/utils/classname';
import { type JSX, onCleanup, onMount, Show } from 'solid-js';
import type { ListFindController } from './create-list-find-controller';

/**
 * The find bar a list shows over its rows: the field, the count ("3 of 41",
 * growing as the background read lands), the steps, and "Search in <list>",
 * which hands the typed text to the list's own search.
 */
export function ListFindBar(props: {
  controller: ListFindController;
  /** The list's name, for the field and the search hand-off. */
  listName: string;
  class?: string;
}) {
  return (
    <FindBar
      controller={props.controller}
      class={cn(
        'absolute top-2 right-3 z-10 w-[30rem] max-w-[calc(100%-1.5rem)]',
        props.class
      )}
    >
      <ListFindField controller={props.controller} listName={props.listName} />
      <ListFindCount controller={props.controller} />
      <FindBar.PreviousButton />
      <FindBar.NextButton />
      <Show when={props.controller.canSearchInList()}>
        <Button
          size="sm"
          variant="ghost"
          class="shrink-0 gap-1 px-1.5"
          aria-label={t('listFind.searchIn', { list: props.listName })}
          tooltip={t('listFind.searchIn', { list: props.listName })}
          onClick={() => props.controller.searchInList()}
        >
          <MagnifyingGlass class="size-3.5 shrink-0 pointer-events-none" />
          <Hotkey shortcut="shift+cmd+f" theme="subtle" />
        </Button>
      </Show>
      <FindBar.CloseButton />
    </FindBar>
  );
}

/**
 * The field: Enter steps to the next match and Shift+Enter to the previous
 * one, Cmd+G and Cmd+Shift+G too while it has focus (Cmd+G is "group" in a
 * canvas, so it steps only here), and Escape closes the bar.
 */
function ListFindField(props: {
  controller: ListFindController;
  listName: string;
}) {
  const { controller, keys } = useFindBarField();
  let input: HTMLInputElement | undefined;

  onMount(() => {
    if (!input) return;
    controller.setInputEl(input);
    input.focus();
  });
  onCleanup(() => controller.setInputEl(undefined));

  const onKeyDown: JSX.EventHandler<HTMLInputElement, KeyboardEvent> = (
    event
  ) => {
    const step =
      event.key === 'Enter' ||
      ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'g');
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      keys.escape();
      return;
    }
    if (step) {
      event.preventDefault();
      event.stopPropagation();
      const step = { repeat: event.repeat };
      if (event.shiftKey) props.controller.previous(step);
      else props.controller.next(step);
    }
  };

  return (
    <input
      ref={input}
      type="text"
      aria-label={t('listFind.label', { list: props.listName })}
      class="min-w-24 flex-1 bg-transparent border-0 px-2 text-sm text-ink placeholder:text-ink-placeholder focus:outline-none focus:ring-0"
      placeholder={t('listFind.placeholder')}
      value={controller.query()}
      onInput={(event) => controller.setQuery(event.currentTarget.value)}
      onKeyDown={onKeyDown}
    />
  );
}

function ListFindCount(props: { controller: ListFindController }) {
  const label = () => {
    const controller = props.controller;
    if (!controller.submittedQuery()) return '';
    const progress = controller.progress();
    if (progress?.rows !== undefined) {
      return t('listFind.loadingRows', { count: progress.rows });
    }
    if (progress) return t('listFind.loadingPages');
    const total = controller.totalMatches();
    const known = controller.matchCount();
    const more = total === undefined && controller.hasMoreMatches();
    const count = total ?? known;
    if (count === 0) {
      if (controller.isReading()) return t('listFind.reading');
      return more ? t('listFind.noMatchesYet') : t('listFind.noMatches');
    }
    const index = controller.activeIndex();
    if (index === 0) {
      return more
        ? t('listFind.matchesMore', { count })
        : t('listFind.matches', { count });
    }
    return more
      ? t('listFind.positionMore', { index, count })
      : t('listFind.position', { index, count });
  };

  return (
    <span
      role="status"
      class="flex shrink-0 items-center gap-1 px-1 text-xs text-ink-muted tabular-nums whitespace-nowrap"
    >
      <span
        data-testid="list-find-count"
        classList={{ 'opacity-60': props.controller.isReading() }}
      >
        {label()}
      </span>
      <Show when={props.controller.inLoadedRowsOnly()}>
        <Tooltip
          label={t('listFind.inLoadedRowsHint')}
          as="span"
          tabIndex={0}
          class="text-ink-extra-muted"
        >
          {t('listFind.inLoadedRows')}
        </Tooltip>
      </Show>
    </span>
  );
}
