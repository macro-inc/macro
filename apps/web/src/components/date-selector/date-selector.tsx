import { t } from '@app/lib/i18n';
import { onElementConnect } from '@core/util/onElementConnect';
import { useKeyPressed } from '@core/util/useKeyPressed';
import CalendarIcon from '@icon/system/regular/calendar-blank.svg';
import { cn, Input } from '@ui';
import {
  createMemo,
  createSignal,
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
};
export type DateSelectorProps<T> = {
  options: readonly DateSelectorOption<T>[];
  query: string;
  onQueryChange(query: string): void;
  currentLabel: string;
  currentSecondaryText?: string;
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
    current: string;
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
  const [requestedIndex, setSelectedIndex] = createSignal(
    Math.max(0, props.initialIndex ?? 0)
  );
  const keyboardMode = useKeyPressed(100);
  const calendarIndex = () => props.options.length;
  const clearIndex = () => props.options.length + 1;
  const total = () => props.options.length + 1 + (props.hasClear ? 1 : 0);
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
        const option = props.options[selectedIndex()];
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
      <div class="flex w-full shrink-0 items-center py-2 gap-2 px-2 border-b border-edge-muted">
        {props.searchIcon ?? <CalendarIcon class="size-4 text-ink-muted" />}
        <Input
          variant="bare"
          type="text"
          size="sm"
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
      <p class="flex items-center gap-2 border-b border-edge-muted px-3 py-2">
        <CalendarIcon class="size-4 shrink-0 text-ink-muted" />
        <span class="text-ink-muted">
          {props.labels?.current ?? t('taskDates.current')}
        </span>
        <span class="min-w-0 flex-1 truncate">{props.currentLabel}</span>
        <Show when={props.currentSecondaryText}>
          {(text) => (
            <span class="shrink-0 text-xs text-ink-muted">{text()}</span>
          )}
        </Show>
      </p>
      <Show when={props.showOptions !== false}>
        <div
          class="flex min-h-0 flex-1 p-1.5"
          onPointerDown={keepSearchFocus}
          onMouseDown={keepSearchFocus}
        >
          <div
            role="listbox"
            aria-label={props.placeholder}
            class={cn(
              'min-h-0 flex-1 overflow-y-auto overflow-x-hidden scrollbar-hidden',
              !props.fillHeight && 'max-h-50'
            )}
          >
            <Show
              when={props.options.length > 0}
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
              <For each={props.options}>
                {(option, index) => (
                  <div
                    role="option"
                    aria-selected={index() === selectedIndex()}
                    data-date-index={index()}
                    class={rowClass(index())}
                    onClick={() => select(option.value)}
                    onMouseEnter={() => hover(index())}
                  >
                    <p class="min-w-0 flex-1 truncate">{option.displayText}</p>
                    <span class="shrink-0 text-xs text-ink-muted">
                      {option.secondaryText}
                    </span>
                  </div>
                )}
              </For>
            </Show>
            <div class="border-t border-edge-muted mt-1 pt-1">
              <div
                role="option"
                aria-selected={selectedIndex() === calendarIndex()}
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
                  aria-selected={selectedIndex() === clearIndex()}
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
        </div>
      </Show>
      {props.children}
    </div>
  );
}
