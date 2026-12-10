import {
  type ListSearchSuggestions,
  moveSuggestionHighlight,
} from '@app/components/view-shell/list-search-keys';
import { SearchOperatorText } from '@app/components/view-shell/search-operator-text';
import { readsAsEmailSearchOperator } from '@app/features/email-view/search/email-search-operators';
import {
  searchOperatorBeingTyped,
  searchOperatorCompletions,
  searchTokenAtEnd,
} from '@app/features/next-soup/core/search-operator-completions';
import type { SearchOperatorBinding } from '@app/features/next-soup/core/search-operators';
import { SearchOperatorSuggestions } from '@app/features/next-soup/soup-view/filters-bar/search-operator-suggestions';
import { createSearchOperatorValues } from '@app/features/next-soup/soup-view/filters-bar/search-operator-values';
import { t } from '@app/lib/i18n';
import { PillTabs } from '@components/app/mobile/PillTabs';
import { arrayEquals, deepEqual } from '@core/util/compareUtils';
import { cn } from '@ui';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  createUniqueId,
  For,
  on,
  onCleanup,
  onMount,
  Show,
} from 'solid-js';
import {
  SEARCH_DATE_SPANS,
  SEARCH_STARTERS,
  type SearchStarter,
  searchStarterApplies,
  searchStarterLabel,
  searchStarterValues,
  startSearchOperator,
} from './search-starters';

/** The phone Search's field, kept in app chrome by the dock. */
const searchInput = () =>
  document.getElementById('mobile-search-input') as HTMLTextAreaElement | null;

/** Back to the field, the caret after what was written, keyboard up. */
export function focusSearchAtEnd() {
  queueMicrotask(() => {
    const input = searchInput();
    if (!input) return;
    input.focus();
    input.setSelectionRange(input.value.length, input.value.length);
  });
}

/**
 * The starters across the top of the phone's Search: each writes its
 * operator into the field and opens its suggestions, or edits the one the
 * text already sets, whose value it shows.
 */
export function MobileSearchStarters(props: {
  query: Accessor<string>;
  setQuery: (text: string) => void;
  /** What the opener's tokens stand for, which only these read as operators. */
  bindings?: Accessor<readonly SearchOperatorBinding[]>;
}) {
  const bindings = () => props.bindings?.() ?? [];
  // One item per starter for the strip's life, its label reading the query,
  // so a keystroke updates a pill's text rather than remounting every pill,
  // and only when what the starter sets changes. Each label is one node, so
  // the strip must stay `scrollable`, which renders a label in one place.
  const starterItems = SEARCH_STARTERS.map((starter) => {
    const set = createMemo(
      () => searchStarterValues(props.query(), starter, bindings()),
      undefined,
      { equals: deepEqual }
    );
    return {
      value: starter,
      label: (
        <span class={set().length > 0 ? 'text-accent-ink' : undefined}>
          {searchStarterLabel(starter, set())}
        </span>
      ),
    };
  });
  // A starter whose operator no kind left can meet is left out (Date and
  // Unread beside `type:task`), rather than written as a word. The list only
  // changes when that set does, so most keystrokes leave the strip alone.
  const items = createMemo(
    () =>
      starterItems.filter((item) =>
        searchStarterApplies(props.query(), item.value, bindings())
      ),
    undefined,
    { equals: arrayEquals }
  );
  const start = (starter: SearchStarter) => {
    props.setQuery(startSearchOperator(props.query(), starter, bindings()));
    focusSearchAtEnd();
  };
  return (
    <header
      aria-label={t('searchOperators.starters')}
      class="pointer-events-none absolute inset-x-0 top-0 z-split-panel-chrome flex pt-[calc(var(--safe-top,0px)+0.5rem)]"
    >
      <PillTabs
        scrollable
        contentClass="px-(--mobile-chrome-gutter)"
        items={items()}
        value={undefined}
        onChange={start}
      />
    </header>
  );
}

const DATE_TOKEN = /^(newer_than|older_than|after|before):/i;

/**
 * The rows offered for the operator typed at the end of the phone's field:
 * PR 2's names and values, and for a date operator, spans and a picked date.
 */
export function createMobileSearchSuggestions(
  query: Accessor<string>,
  setQuery: (text: string) => void
) {
  const typing = createMemo(() => searchOperatorBeingTyped(query()));
  const personTyped = () => {
    const typed = typing();
    if (!typed || !('name' in typed)) return undefined;
    const names = ['assignee', 'author', 'from'];
    return names.includes(typed.name) ? typed.value : undefined;
  };
  const values = createSearchOperatorValues(personTyped);
  // Rows open once an operator's colon is typed: offering names for any two
  // letters would cover the results while typing words like "status".
  const rows = createMemo(() => {
    const typed = typing();
    return typed && 'name' in typed
      ? searchOperatorCompletions(query(), values())
      : [];
  });
  // A date operator still being typed, not a whole one such as Unread left
  // at the end when it goes.
  const typesDate = createMemo(() => {
    const token = searchTokenAtEnd(query()) ?? '';
    return DATE_TOKEN.test(token) && !readsAsEmailSearchOperator(token);
  });
  // A whole operator is followed by a space, so the next word starts, as in
  // the desktop field.
  const write = (insert: string, whole: boolean) => {
    const text = query();
    const token = searchTokenAtEnd(text) ?? '';
    setQuery(
      `${text.slice(0, text.length - token.length)}${insert}${whole ? ' ' : ''}`
    );
    focusSearchAtEnd();
  };
  const pickRow = (index: number) => {
    const row = rows()[index];
    if (row) write(row.insert, row.kind !== 'name');
  };
  const pickSpan = (value: string) => write(`newer_than:${value}`, true);
  // A hardware keyboard walks the operator rows, then a date operator's
  // spans, as one list. Each edit is a new object, so every edit starts it
  // over with none highlighted, even one that brings the same text back, as
  // in the desktop field.
  const spans = () => (typesDate() ? SEARCH_DATE_SPANS : []);
  const count = () => rows().length + spans().length;
  const edit = createMemo(() => ({ text: query() }));
  const [highlight, setHighlight] = createSignal<{
    edit?: { text: string };
    index: number;
  }>({ index: -1 });
  const active = () => {
    const { edit: at, index } = highlight();
    return at === edit() && index < count() ? index : -1;
  };
  const pick = (index: number) => {
    if (index < rows().length) return pickRow(index);
    const span = spans()[index - rows().length];
    if (span) pickSpan(span.value);
  };
  const keys: ListSearchSuggestions = {
    count,
    active,
    setActive: (index) => setHighlight({ edit: edit(), index }),
    pick,
  };
  return {
    showing: () => rows().length > 0 || typesDate(),
    rows,
    typesDate,
    active,
    /** Focus arriving or leaving starts the rows over, as on desktop. */
    clearHighlight: () => setHighlight({ index: -1 }),
    pickRow,
    pickSpan,
    pickDate: (date: string) => {
      if (date) write(`after:${date.replaceAll('-', '/')}`, true);
    },
    /**
     * Does what `event` from the field does to the rows; false when they
     * don't take it. ArrowUp from the field goes to the last row, so the
     * caret stays; Enter and Tab take the highlighted row. With none
     * highlighted, Enter still runs the search, as the keyboard's Search key
     * does.
     */
    takeKey: (event: KeyboardEvent) => {
      if (count() === 0 || event.isComposing || event.keyCode === 229) {
        return false;
      }
      if (moveSuggestionHighlight(keys, event)) return true;
      const modified =
        event.altKey || event.ctrlKey || event.metaKey || event.shiftKey;
      if (modified || active() < 0) return false;
      if (event.key !== 'Enter' && event.key !== 'Tab') return false;
      pick(active());
      return true;
    },
  };
}

export type MobileSearchSuggestions = ReturnType<
  typeof createMobileSearchSuggestions
>;

/** The suggestion rows, in place of the results while an operator is typed. */
export function MobileSearchSuggestionRows(props: {
  suggestions: MobileSearchSuggestions;
  /** Whether this Search is the one in front, whose field is in the dock. */
  front: Accessor<boolean>;
}) {
  const listId = createUniqueId();
  const dateListId = createUniqueId();
  const keepKeyboard = (event: Event) => event.preventDefault();
  const spanActive = () =>
    props.suggestions.active() - props.suggestions.rows().length;
  const activeId = () => {
    const active = props.suggestions.active();
    if (active < 0) return undefined;
    const span = spanActive();
    return span < 0 ? `${listId}-${active}` : `${dateListId}-${span}`;
  };
  const controls = () =>
    [
      props.suggestions.rows().length > 0 && listId,
      props.suggestions.typesDate() && dateListId,
    ]
      .filter(Boolean)
      .join(' ');
  // The field sits in the dock, apart from the rows, and the dock mounts a
  // new one when this Search comes back to the front. While shown, the rows
  // read the keys of whichever field is there on the window, ahead of the
  // field, as desktop's rows do, and only for the Search in front.
  const fromField = (event: Event) =>
    props.front() && !!event.target && event.target === searchInput();
  onMount(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (!fromField(event) || !props.suggestions.takeKey(event)) return;
      event.preventDefault();
      event.stopPropagation();
    };
    const onFocusChange = (event: FocusEvent) => {
      if (fromField(event)) props.suggestions.clearHighlight();
    };
    window.addEventListener('keydown', onKeyDown, { capture: true });
    window.addEventListener('focusin', onFocusChange, { capture: true });
    window.addEventListener('focusout', onFocusChange, { capture: true });
    onCleanup(() => {
      window.removeEventListener('keydown', onKeyDown, { capture: true });
      window.removeEventListener('focusin', onFocusChange, { capture: true });
      window.removeEventListener('focusout', onFocusChange, { capture: true });
    });
  });
  createEffect(
    on(props.front, props.suggestions.clearHighlight, { defer: true })
  );
  createEffect(() => {
    if (!props.front()) return;
    const id = activeId();
    const lists = controls();
    let input: HTMLTextAreaElement | null = null;
    let ended = false;
    // A Search back from history comes to the front before the dock has
    // mounted its field, which happens in the same update.
    queueMicrotask(() => {
      if (ended) return;
      input = searchInput();
      if (!input) return;
      input.setAttribute('aria-controls', lists);
      if (id) input.setAttribute('aria-activedescendant', id);
      else input.removeAttribute('aria-activedescendant');
    });
    onCleanup(() => {
      ended = true;
      input?.removeAttribute('aria-controls');
      input?.removeAttribute('aria-activedescendant');
    });
  });
  return (
    <div
      data-keep-keyboard
      class="h-full overflow-y-auto overscroll-none px-3 touch:pt-(--mobile-content-inset-top) touch:pb-(--mobile-content-inset-bottom)"
    >
      <Show when={props.suggestions.rows().length > 0}>
        <SearchOperatorSuggestions
          inline
          rows={props.suggestions.rows()}
          active={props.suggestions.active()}
          listId={listId}
          onPick={props.suggestions.pickRow}
        />
      </Show>
      <Show when={props.suggestions.typesDate()}>
        <div
          id={dateListId}
          role="listbox"
          aria-label={t('searchOperators.starterDate')}
          class="flex flex-col"
        >
          <For each={SEARCH_DATE_SPANS}>
            {(span, index) => (
              <div
                id={`${dateListId}-${index()}`}
                role="option"
                aria-selected={spanActive() === index()}
                class={cn(
                  'flex h-11 min-w-0 items-center gap-2 rounded-lg px-2 text-sm text-ink',
                  spanActive() === index() && 'bg-hover'
                )}
                onPointerDown={keepKeyboard}
                onMouseDown={keepKeyboard}
                onClick={() => props.suggestions.pickSpan(span.value)}
              >
                <span class="min-w-0 flex-1 truncate whitespace-pre">
                  <SearchOperatorText
                    parts={[
                      { text: `newer_than:${span.value}`, operator: true },
                    ]}
                  />
                </span>
                <span class="min-w-0 shrink truncate text-xs text-ink-extra-muted">
                  {t(span.label)}
                </span>
              </div>
            )}
          </For>
          <label class="relative flex h-11 min-w-0 items-center rounded-lg px-2 text-sm text-ink">
            {t('searchOperators.pickDate')}
            <input
              type="date"
              aria-label={t('searchOperators.pickDate')}
              class="absolute inset-0 opacity-0"
              onChange={(event) =>
                props.suggestions.pickDate(event.currentTarget.value)
              }
            />
          </label>
        </div>
      </Show>
    </div>
  );
}
