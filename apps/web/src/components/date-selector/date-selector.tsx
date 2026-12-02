import { t } from '@app/lib/i18n';
import { onElementConnect } from '@core/util/onElementConnect';
import { useKeyPressed } from '@core/util/useKeyPressed';
import CalendarIcon from '@icon/system/regular/calendar-blank.svg';
import { CommandMenuSearchInput, cn, SingleSelectCheck } from '@ui';
import {
  createMemo,
  createSignal,
  createUniqueId,
  For,
  type JSX,
  onCleanup,
  onMount,
  Show,
} from 'solid-js';

export type DateSelectorOption<T> = {
  value: T;
  displayText: string;
  secondaryText?: string;
  group?: string;
};
export type DateSelectorProps<T> = {
  options: readonly DateSelectorOption<T>[];
  query: string;
  onQueryChange(query: string): void;
  currentOption?: DateSelectorOption<T>;
  isSameValue(a: T, b: T): boolean;
  placeholder: string;
  searchIcon?: JSX.Element;
  hasClear: boolean;
  onSelect(value: T): void;
  onClear(): void;
  onCustomDate(): void;
  onClose?(): void;
  closeOnSelect?: boolean;
  fillHeight?: boolean;
  showOptions?: boolean;
  initialIndex?: number;
  resetOnSearch?: boolean;
  autoFocus?: boolean;
  inputRef?(input: HTMLInputElement): void;
  children?: JSX.Element;
  labels?: Partial<{
    customDate: string;
    calendarHint: string;
    clearDate: string;
    empty: string;
    noMatches(query: string): string;
  }>;
};

/** Search and keyboard presentation only; callers own parsing, values, and calendars. */
export function DateSelector<T>(props: DateSelectorProps<T>) {
  let root!: HTMLDivElement;
  const listId = createUniqueId();
  const [requestedIndex, setSelectedIndex] = createSignal(
    Math.max(0, props.initialIndex ?? 0)
  );
  const options = createMemo(() => {
    const current = props.currentOption;
    if (
      !props.query.trim() &&
      current &&
      !props.options.some((option) =>
        props.isSameValue(option.value, current.value)
      )
    )
      return [current, ...props.options];
    return props.options;
  });
  const isCurrent = (value: T) => {
    const current = props.currentOption;
    return current !== undefined && props.isSameValue(value, current.value);
  };
  const keyboardMode = useKeyPressed(100);
  const calendarIndex = () => options().length;
  const clearIndex = () => options().length + 1;
  const total = () => options().length + 1 + (props.hasClear ? 1 : 0);
  const selectedIndex = createMemo(() =>
    Math.min(requestedIndex(), total() - 1)
  );
  const changeQuery = (query: string) => {
    props.onQueryChange(query);
    setSelectedIndex(props.resetOnSearch ? 0 : selectedIndex());
  };

  const closeAfterPick = () => {
    if (props.closeOnSelect !== false) props.onClose?.();
  };
  const select = (value: T) => {
    props.onSelect(value);
    setSelectedIndex(selectedIndex());
    closeAfterPick();
  };
  const clear = (close = true) => {
    props.onClear();
    setSelectedIndex(selectedIndex());
    if (close) closeAfterPick();
  };
  const scrollSelectedIntoView = () =>
    root
      .querySelector<HTMLElement>(`[data-date-index="${selectedIndex()}"]`)
      ?.scrollIntoView({ block: 'nearest' });
  const handleKeyDown = (event: KeyboardEvent) => {
    if (event.defaultPrevented || event.isComposing) return;
    const active = document.activeElement;
    if (active && active !== document.body && !root.contains(active)) return;
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      props.onClose?.();
      return;
    }
    if (props.showOptions === false) return;
    if (
      (event.key === 'Delete' || event.key === 'Backspace') &&
      !props.query.trim()
    ) {
      event.preventDefault();
      clear(false);
    } else if (
      event.key === 'ArrowDown' ||
      (event.ctrlKey && event.key === 'j')
    ) {
      event.preventDefault();
      setSelectedIndex((selectedIndex() + 1) % total());
      scrollSelectedIntoView();
    } else if (
      event.key === 'ArrowUp' ||
      (event.ctrlKey && event.key === 'k')
    ) {
      event.preventDefault();
      setSelectedIndex((selectedIndex() - 1 + total()) % total());
      scrollSelectedIntoView();
    } else if (event.key === 'Enter') {
      event.preventDefault();
      if (selectedIndex() === calendarIndex()) props.onCustomDate();
      else if (props.hasClear && selectedIndex() === clearIndex()) clear();
      else {
        const option = options()[selectedIndex()];
        if (option) select(option.value);
      }
    }
  };
  onMount(() => document.addEventListener('keydown', handleKeyDown));
  onCleanup(() => document.removeEventListener('keydown', handleKeyDown));
  const keepSearchFocus = (event: Event) => event.preventDefault();
  const rowClass = (index: number) =>
    cn(
      'group rounded-lg w-full flex items-center justify-between gap-1.5 p-1.5 px-2 text-left text-ink font-normal cursor-default touch:min-h-12',
      index === selectedIndex() && 'bg-hover'
    );
  const hover = (index: number) => {
    if (!keyboardMode()) setSelectedIndex(index);
  };

  return (
    <div
      ref={root}
      class={cn('relative flex min-h-0 flex-col', props.fillHeight && 'flex-1')}
    >
      <div class="flex w-full shrink-0 items-center py-2 gap-2 px-3.5 border-b border-edge-muted">
        {props.searchIcon ?? (
          <CalendarIcon class="size-4 shrink-0 text-ink-muted" />
        )}
        <CommandMenuSearchInput
          type="text"
          role="combobox"
          aria-controls={listId}
          aria-expanded={props.showOptions !== false}
          aria-activedescendant={
            props.showOptions === false
              ? undefined
              : `${listId}-${selectedIndex()}`
          }
          class="min-w-0 flex-1"
          ref={(input) => {
            props.inputRef?.(input);
            if (props.autoFocus !== false)
              onElementConnect(input, () => input.focus());
          }}
          value={props.query}
          onInput={(event) => changeQuery(event.currentTarget.value)}
          placeholder={props.placeholder}
          disabled={props.showOptions === false}
        />
      </div>
      <Show when={props.showOptions !== false}>
        <div
          class="flex min-h-0 flex-1 flex-col p-1.5"
          id={listId}
          role="listbox"
          aria-label={props.placeholder}
          onPointerDown={keepSearchFocus}
          onMouseDown={keepSearchFocus}
        >
          <div
            class={cn(
              'min-h-0 flex-1 overflow-y-auto overflow-x-hidden scrollbar-hidden',
              !props.fillHeight && 'max-h-50'
            )}
          >
            <Show
              when={options().length > 0}
              fallback={
                <Show
                  when={props.query.trim()}
                  fallback={
                    <Show when={!props.hasClear}>
                      <div class="text-center py-2 text-ink-muted text-sm">
                        {props.labels?.empty ?? t('taskDates.enterDate')}
                      </div>
                    </Show>
                  }
                >
                  <div class="text-center py-2 text-ink-muted text-sm">
                    {props.labels?.noMatches?.(props.query) ??
                      t('taskDates.noDatesMatch', { query: props.query })}
                  </div>
                </Show>
              }
            >
              <For each={options()}>
                {(option, index) => (
                  <>
                    <Show
                      when={
                        option.group &&
                        option.group !== options()[index() - 1]?.group
                      }
                    >
                      <p
                        role="presentation"
                        class="px-2 h-7 flex items-center text-xs text-ink-extra-muted"
                      >
                        {option.group}
                      </p>
                    </Show>
                    <div
                      role="option"
                      id={`${listId}-${index()}`}
                      aria-selected={isCurrent(option.value)}
                      data-date-index={index()}
                      aria-label={
                        option.group
                          ? `${option.group}: ${option.displayText}`
                          : option.displayText
                      }
                      class={rowClass(index())}
                      onClick={() => select(option.value)}
                      onMouseEnter={() => hover(index())}
                    >
                      <p class="min-w-0 flex-1 truncate">
                        {option.displayText}
                      </p>
                      <span class="shrink-0 text-xs text-ink-muted">
                        {option.secondaryText}
                      </span>
                      <SingleSelectCheck active={isCurrent(option.value)} />
                    </div>
                  </>
                )}
              </For>
            </Show>
          </div>
          <div class="shrink-0 border-t border-edge-muted mt-1 pt-1">
            <div
              role="option"
              id={`${listId}-${calendarIndex()}`}
              aria-selected={false}
              data-date-index={calendarIndex()}
              class={rowClass(calendarIndex())}
              onClick={() => props.onCustomDate()}
              onMouseEnter={() => hover(calendarIndex())}
            >
              <p class="min-w-0 flex-1 truncate">
                {props.labels?.customDate ?? t('taskDates.customDate')}
              </p>
              <span class="shrink-0 text-xs text-ink-muted">
                {props.labels?.calendarHint ?? t('taskDates.calendarHint')}
              </span>
            </div>
            <Show when={props.hasClear}>
              <div
                role="option"
                id={`${listId}-${clearIndex()}`}
                aria-selected={false}
                data-date-index={clearIndex()}
                class={rowClass(clearIndex())}
                onClick={() => clear()}
                onMouseEnter={() => hover(clearIndex())}
              >
                <p class="truncate text-ink-muted">
                  {props.labels?.clearDate ?? t('taskDates.clearDate')}
                </p>
              </div>
            </Show>
          </div>
        </div>
      </Show>
      {props.children}
    </div>
  );
}
