import { t } from '@app/lib/i18n';
import { MenuScrollArea } from '@core/component/ScrollArea';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { isEditableInput } from '@core/util/isEditableInput';
import { useKeyPressed } from '@core/util/useKeyPressed';
import CircleDashedEmpty from '@icon/system/regular/circle-dashed.svg';
import SearchIcon from '@icon/system/regular/magnifying-glass.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import { PropertyValueIcon } from '@property/component/propertyValue';
import { useSearchInputFocus } from '@property/utils';
import { ERROR_MESSAGES } from '@property/utils/errorHandling';
import { Hotkey, Tooltip } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { Spinner } from '@ui/components/Spinner';
import { cn } from '@ui/utils/classname';
import type { JSX, ParentComponent } from 'solid-js';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  For,
  Match,
  onCleanup,
  onMount,
  Show,
  Switch,
  splitProps,
} from 'solid-js';
import { OptionCheckBox } from './OptionCheckBox';
import {
  type OptionHeaderAction,
  OptionHeaderActionContext,
} from './option-header-action';
import type { OptionSelectorConfig, SelectableOption } from './types';

export type UseDropdownSearchOptions = {
  itemCount: Accessor<number>;
  numericItemCount?: Accessor<number>;
  onSelect: (index: number, event?: KeyboardEvent) => void;
  onClose: () => void;
  enableNumericHotkeys?: boolean;
};

export const useDropdownSearch = (options: UseDropdownSearchOptions) => {
  const [searchQuery, setSearchQuery] = createSignal('');
  const [selectedIndex, setSelectedIndex] = createSignal(0);
  const keyboardMode = useKeyPressed(100);

  createEffect(() => {
    const count = options.itemCount();
    if (count === 0) {
      setSelectedIndex(0);
    } else {
      setSelectedIndex((prev) => Math.min(prev, count - 1));
    }
  });

  const shouldShowHotkeys = () =>
    (options.enableNumericHotkeys ?? true) &&
    !searchQuery().trim() &&
    (options.numericItemCount?.() ?? options.itemCount()) <= 9;

  const handleKeyDown = (e: KeyboardEvent) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      options.onClose();
      return;
    }

    const count = options.itemCount();
    if (count === 0) return;

    if (shouldShowHotkeys() && /^[0-9]$/.test(e.key)) {
      e.preventDefault();
      const keyNum = parseInt(e.key);
      // 0 selects index 0 (the clear option when present)
      // 1-9 select indices 1-9 (the actual options)
      if (keyNum < (options.numericItemCount?.() ?? count)) {
        options.onSelect(keyNum, e);
      }
      return;
    }

    if (e.key === 'ArrowDown' || (e.ctrlKey && e.key === 'j')) {
      e.preventDefault();
      setSelectedIndex((prev) => (prev + 1) % count);
    } else if (e.key === 'ArrowUp' || (e.ctrlKey && e.key === 'k')) {
      e.preventDefault();
      setSelectedIndex((prev) => (prev - 1 + count) % count);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      options.onSelect(selectedIndex(), e);
    }
  };

  return {
    searchQuery,
    setSearchQuery,
    selectedIndex,
    setSelectedIndex,
    keyboardMode,
    shouldShowHotkeys,
    handleKeyDown,
  };
};

export type DropdownSearchInputProps = {
  value: string;
  placeholder: string;
  onInput: (value: string) => void;
  onKeyDown?: JSX.EventHandlerUnion<HTMLInputElement, KeyboardEvent>;
  inputType?: string;
  inputRef?: (element: HTMLInputElement) => void;
};

export const DropdownSearchInput = (props: DropdownSearchInputProps) => {
  return (
    <div class="flex w-full items-center py-2 gap-2 px-2 border-b border-edge-muted">
      <SearchIcon class="h-4 w-4 text-ink-muted" />
      <input
        class="w-full caret-accent"
        ref={props.inputRef}
        type={props.inputType ?? 'text'}
        value={props.value}
        onInput={(event) => props.onInput(event.currentTarget.value)}
        onKeyDown={props.onKeyDown}
        placeholder={props.placeholder}
      />
    </div>
  );
};

export type DropdownSelectableRowProps = JSX.HTMLAttributes<HTMLDivElement> & {
  isSelected: boolean;
  showHotkey?: boolean;
  hotkeyShortcut?: string;
  rightContent?: JSX.Element;
  onClick?: JSX.EventHandlerUnion<HTMLDivElement, MouseEvent>;
  onMouseEnter?: JSX.EventHandlerUnion<HTMLDivElement, MouseEvent>;
};

export const DropdownSelectableRow: ParentComponent<
  DropdownSelectableRowProps
> = (props) => {
  const [local, rest] = splitProps(props, [
    'isSelected',
    'showHotkey',
    'hotkeyShortcut',
    'rightContent',
    'children',
    'class',
  ]);
  return (
    <div
      {...rest}
      class={cn(
        'group rounded-lg w-full flex items-center justify-between gap-1.5 p-1.5 px-2 text-left text-ink font-normal cursor-default',
        local.class
      )}
      classList={{ 'bg-hover': local.isSelected }}
    >
      <div class="flex items-center gap-2 flex-1 min-w-0">{local.children}</div>
      <div class="flex items-center gap-2 shrink-0">
        <Show when={local.showHotkey && local.hotkeyShortcut}>
          <Hotkey shortcut={local.hotkeyShortcut!} theme="subtle" />
        </Show>
        {local.rightContent}
      </div>
    </div>
  );
};

type SelectOptionsProps = {
  config: OptionSelectorConfig;
  options: SelectableOption[];
  optionIconClass?: string;
  header?: JSX.Element;
  isLoading: boolean;
  error: string | null;
  selectedOptions: () => Set<string>;
  onToggleOption: (value: string) => void;
  onAddOption?: (value: string) => Promise<void>;
  /** When provided, renders a "no value" item at the top of the list. */
  clearOption?: { label: string; icon?: JSX.Element; onClear: () => void };
  onClose?: () => void;
};

type SelectableItem =
  | { type: 'option'; option: SelectableOption }
  | { type: 'add' }
  | { type: 'clear' }
  | { type: 'header-action'; action: OptionHeaderAction };

export const PropertyOptionSelector = (props: SelectOptionsProps) => {
  const [isAddingOption, setIsAddingOption] = createSignal(false);
  const [headerAction, setHeaderAction] = createSignal<OptionHeaderAction>();

  let searchInputRef!: HTMLInputElement;

  const isOptionSelected = (value: string) =>
    props.selectedOptions().has(value);

  const shouldCloseAfterSelect = (
    event?: KeyboardEvent | MouseEvent
  ): boolean => !props.config.isMultiSelect || !event?.shiftKey;

  const handleAddOption = async (event?: KeyboardEvent | MouseEvent) => {
    if (!props.onAddOption || !isValidNewOption()) return;

    setIsAddingOption(true);
    try {
      await props.onAddOption(dropdown.searchQuery().trim());
      dropdown.setSearchQuery('');
      if (shouldCloseAfterSelect(event) && props.onClose) {
        props.onClose();
      }
    } catch (error) {
      console.error(
        'PropertyOptionsList.handleAddOption:',
        error,
        ERROR_MESSAGES.OPTION_ADD
      );
    } finally {
      setIsAddingOption(false);
    }
  };

  const handleSelectableItem = (idx: number, event?: KeyboardEvent) => {
    const item = selectableItems()[idx];
    if (item?.type === 'header-action') {
      item.action.select();
    } else if (item?.type === 'add') {
      fireAndForget(handleAddOption(event), 'property-editor');
    } else if (item?.type === 'clear') {
      props.clearOption?.onClear();
      if (shouldCloseAfterSelect(event) && props.onClose) {
        props.onClose();
      }
    } else if (item?.type === 'option' && !item.option.disabled) {
      props.onToggleOption(item.option.id);
      if (shouldCloseAfterSelect(event) && props.onClose) {
        props.onClose();
      }
    }
  };

  const dropdown = useDropdownSearch({
    itemCount: () => selectableItems().length,
    numericItemCount: () => selectableItems().length - (headerAction() ? 1 : 0),
    onSelect: handleSelectableItem,
    onClose: () => {
      if (props.onClose) props.onClose();
    },
  });

  const hasExactMatch = createMemo(() => {
    const query = dropdown.searchQuery().trim();
    if (!query) return false;

    return props.options.some((option) => option.label === query);
  });

  const isValidNewOption = createMemo(() => {
    const query = dropdown.searchQuery().trim();

    if (!query) return false;

    if (hasExactMatch()) return false;

    return props.config.canAddOption?.(query) ?? false;
  });

  // Filter options based on search query and sort selected first, then alphabetically
  const filteredOptions = createMemo(() => {
    const query = dropdown.searchQuery().toLowerCase().trim();
    const selectedIds = props.selectedOptions();

    const availableOptions = !query
      ? props.options
      : props.options.filter((option) => {
          return option.label.toLowerCase().includes(query);
        });

    // Only include missing selected options when there's no search query
    let allOptions = availableOptions;
    if (!query) {
      const availableOptionIds = new Set(availableOptions.map((opt) => opt.id));
      const missingSelectedOptions: SelectableOption[] = [];

      for (const selectedId of selectedIds) {
        if (!availableOptionIds.has(selectedId)) {
          const actualOption = props.options.find(
            (opt) => opt.id === selectedId
          );
          if (actualOption) {
            missingSelectedOptions.push(actualOption);
          }
        }
      }

      allOptions = [...missingSelectedOptions, ...availableOptions];
    }

    return allOptions;
  });

  // Only show the clear item when the user isn't searching — searching by name
  // matches the option list, not the synthetic "no value" entry.
  const showClearItem = () =>
    !!props.clearOption && !dropdown.searchQuery().trim();

  // Hide search on touch device, makes using the menus awkward
  const showSearchInput = () => !isTouchDevice();

  // Get selectable items: optional clear + filtered options + optional add.
  const selectableItems = createMemo(() => {
    const items: SelectableItem[] = [];

    if (showClearItem()) {
      items.push({ type: 'clear' });
    }

    for (const option of filteredOptions()) {
      items.push({ type: 'option', option });
    }

    if (isValidNewOption() && props.onAddOption) {
      items.push({ type: 'add' });
    }

    // Keep option indices stable for numeric shortcuts; arrows wrap from the
    // first option to the header row displayed above it.
    const action = headerAction();
    if (action) items.push({ type: 'header-action', action });

    return items;
  });

  // On touch the menu leaves focus in the field behind it; keys typed there
  // are text, not picks.
  const handleKeyDown = (event: KeyboardEvent) => {
    if (
      event.target !== searchInputRef &&
      isEditableInput(event.target as Element)
    )
      return;
    dropdown.handleKeyDown(event);
  };

  onMount(() => {
    document.addEventListener('keydown', handleKeyDown);
  });

  onCleanup(() => {
    document.removeEventListener('keydown', handleKeyDown);
  });

  useSearchInputFocus(
    () => searchInputRef,
    () => !props.isLoading && !props.error
  );

  const AddOptionButton = (props: { isSelected: boolean }) => (
    <div
      onClick={handleAddOption}
      class={cn(
        'group rounded-lg w-full flex items-center justify-between gap-1.5 p-1.5 px-2 text-left text-ink font-normal cursor-default',
        props.isSelected && 'bg-hover'
      )}
    >
      <div class="flex items-center gap-2 flex-1 text-left">
        <div class="size-3 shrink-0">
          <Show
            when={!isAddingOption()}
            fallback={<Spinner size="sm" decorative class="size-3" />}
          >
            <PlusIcon class="size-3" />
          </Show>
        </div>
        <p>
          {t('taskProperties.addOptionNamed', {
            name: dropdown.searchQuery().trim(),
          })}
        </p>
      </div>
    </div>
  );

  return (
    <OptionHeaderActionContext.Provider
      value={{
        register: (action) => {
          setHeaderAction(action);
          return () =>
            setHeaderAction((current) =>
              current === action ? undefined : current
            );
        },
        isSelected: () =>
          !!headerAction() &&
          dropdown.selectedIndex() === selectableItems().length - 1,
        onMouseEnter: () => {
          if (!dropdown.keyboardMode()) {
            dropdown.setSelectedIndex(selectableItems().length - 1);
          }
        },
      }}
    >
      <Show when={!props.isLoading} fallback={<PropertyOptionRowsSkeleton />}>
        <Show when={!props.error}>
          {/* A flex column, so the list shrinks when the screen has less room. */}
          <div class="flex min-h-0 flex-col">
            <Show when={showSearchInput()}>
              <div class="relative">
                <DropdownSearchInput
                  value={dropdown.searchQuery()}
                  inputRef={(element) => {
                    searchInputRef = element;
                  }}
                  inputType={props.config.inputType ?? 'text'}
                  onInput={dropdown.setSearchQuery}
                  placeholder={props.config.placeholder}
                />
              </div>
            </Show>
            {props.header}
            <Show
              when={props.options.length > 0}
              fallback={
                <div class="space-y-3">
                  <Show
                    when={isValidNewOption() && props.onAddOption}
                    fallback={
                      <div class="text-center py-6 text-ink-muted">
                        {t('viewMenus.noOptionsAvailable')}
                      </div>
                    }
                  >
                    <div class="p-1">
                      <AddOptionButton
                        isSelected={
                          dropdown.selectedIndex() === filteredOptions().length
                        }
                      />
                    </div>
                  </Show>
                </div>
              }
            >
              <div class="flex min-h-0 flex-col p-1.5">
                {/* Tall enough for the seven built-in statuses and one more row. */}
                <MenuScrollArea class="max-h-64 scroll-fade-y">
                  <Show
                    when={selectableItems().length > 0}
                    fallback={
                      <div class="text-center py-4 text-ink-muted">
                        {t('taskProperties.noOptionsMatch')}
                      </div>
                    }
                  >
                    <For each={selectableItems()}>
                      {(item, index) => {
                        const isSelected = () =>
                          index() === dropdown.selectedIndex();
                        const onMouseEnter = () => {
                          if (!dropdown.keyboardMode()) {
                            dropdown.setSelectedIndex(index());
                          }
                        };
                        return (
                          <Switch>
                            <Match when={item.type === 'option' ? item : false}>
                              {(optionItem) => (
                                <Tooltip.Root
                                  disabled={!optionItem().option.disabledReason}
                                >
                                  <Tooltip.Trigger
                                    as={DropdownSelectableRow}
                                    tabIndex={-1}
                                    aria-disabled={
                                      optionItem().option.disabled || undefined
                                    }
                                    class={
                                      optionItem().option.disabled
                                        ? 'text-ink-disabled [&_svg]:text-ink-disabled'
                                        : undefined
                                    }
                                    isSelected={isSelected()}
                                    onClick={(event) => {
                                      if (optionItem().option.disabled) return;
                                      props.onToggleOption(
                                        optionItem().option.id
                                      );
                                      if (
                                        shouldCloseAfterSelect(event) &&
                                        props.onClose
                                      ) {
                                        props.onClose();
                                      }
                                    }}
                                    onMouseEnter={onMouseEnter}
                                    showHotkey={
                                      dropdown.shouldShowHotkeys() &&
                                      index() <= 9
                                    }
                                    hotkeyShortcut={`${index()}`}
                                    rightContent={
                                      <Show when={props.config.isMultiSelect}>
                                        <OptionCheckBox
                                          checked={isOptionSelected(
                                            optionItem().option.id
                                          )}
                                          multiselect={
                                            props.config.isMultiSelect
                                          }
                                        />
                                      </Show>
                                    }
                                  >
                                    <PropertyValueIcon
                                      optionId={optionItem().option.id}
                                      status={optionItem().option.status}
                                      class={props.optionIconClass}
                                    />
                                    <div class="flex-1 min-w-0 text-left">
                                      <p class="truncate">
                                        {optionItem().option.label}
                                      </p>
                                    </div>
                                  </Tooltip.Trigger>
                                  <Tooltip.Portal>
                                    <Tooltip.Content>
                                      {optionItem().option.disabledReason}
                                    </Tooltip.Content>
                                  </Tooltip.Portal>
                                </Tooltip.Root>
                              )}
                            </Match>
                            <Match
                              when={item.type === 'clear' && props.clearOption}
                            >
                              {(clear) => (
                                <DropdownSelectableRow
                                  isSelected={isSelected()}
                                  onClick={(event) => {
                                    clear().onClear();
                                    if (
                                      shouldCloseAfterSelect(event) &&
                                      props.onClose
                                    ) {
                                      props.onClose();
                                    }
                                  }}
                                  onMouseEnter={onMouseEnter}
                                  showHotkey={dropdown.shouldShowHotkeys()}
                                  hotkeyShortcut="0"
                                >
                                  {clear().icon ?? (
                                    <CircleDashedEmpty class="size-3 shrink-0 text-ink-extra-muted" />
                                  )}
                                  <div class="flex-1 min-w-0 text-left">
                                    <p class="text-ink-muted truncate">
                                      {clear().label}
                                    </p>
                                  </div>
                                </DropdownSelectableRow>
                              )}
                            </Match>
                            <Match when={item.type === 'add'}>
                              <div onMouseEnter={onMouseEnter}>
                                <AddOptionButton isSelected={isSelected()} />
                              </div>
                            </Match>
                          </Switch>
                        );
                      }}
                    </For>
                  </Show>
                </MenuScrollArea>
              </div>
            </Show>
          </div>
        </Show>
      </Show>
    </OptionHeaderActionContext.Provider>
  );
};

const OPTION_ROW_WIDTHS = [96, 72, 120, 84, 104] as const;

/** A select popover's option rows while its options load. */
export function PropertyOptionRowsSkeleton() {
  return (
    <Skeleton.Root label={t('common.loadingOptions')} class="flex flex-col p-1">
      <For each={OPTION_ROW_WIDTHS}>
        {(width) => (
          <span class="flex h-8 items-center gap-2 px-2">
            <Skeleton.Box radius="sm" class="size-3" />
            <Skeleton.Line size="sm" width={width} />
          </span>
        )}
      </For>
    </Skeleton.Root>
  );
}
