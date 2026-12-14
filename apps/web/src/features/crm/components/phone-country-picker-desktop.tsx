import { t } from '@app/lib/i18n';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import SearchIcon from '@icon/system/regular/magnifying-glass.svg';
import type { CollectionNode } from '@kobalte/core';
import { Combobox } from '@kobalte/core/combobox';
import { Dropdown, MenuLayer, selectTriggerClasses } from '@ui';
import {
  type Accessor,
  createMemo,
  createSignal,
  onCleanup,
  onMount,
  Show,
} from 'solid-js';
import { Virtualizer, type VirtualizerHandle } from 'virtua/solid';
import {
  filterPhoneCountries,
  type PhoneCountryCode,
  type PhoneCountryOption,
} from '../core/phone';
import {
  HighlightFirstMatch,
  leaveComposingEnter,
} from './combobox-first-match';

const ITEM_HEIGHT = 32;

function CountryListbox() {
  let handle: VirtualizerHandle | undefined;
  let visibleItems:
    | Accessor<Iterable<CollectionNode<PhoneCountryOption>>>
    | undefined;

  return (
    <Combobox.Listbox<PhoneCountryOption>
      scrollToItem={(key) => {
        const index = Array.from(visibleItems?.() ?? []).findIndex(
          (item) => item.rawValue.country === key
        );
        if (index !== -1) handle?.scrollToIndex(index, { align: 'nearest' });
      }}
      class="max-h-60 overflow-y-auto scrollbar-hidden"
    >
      {(items) => {
        visibleItems = items;
        return (
          <Virtualizer
            ref={(virtualizer) => {
              handle = virtualizer;
            }}
            data={[...items()]}
            itemSize={ITEM_HEIGHT}
          >
            {(item) => (
              <Combobox.Item
                item={item}
                as={Dropdown.ItemFrame}
                on:mousedown={(event: MouseEvent) => event.preventDefault()}
              >
                <Combobox.ItemLabel class="min-w-0 flex-1 truncate text-ink">
                  {item.rawValue.name}
                </Combobox.ItemLabel>
                <span class="shrink-0 text-ink-muted tabular-nums">
                  {item.rawValue.dialCode}
                </span>
                <Combobox.ItemIndicator>
                  <CheckIcon class="size-3.5 shrink-0 text-accent" />
                </Combobox.ItemIndicator>
              </Combobox.Item>
            )}
          </Virtualizer>
        );
      }}
    </Combobox.Listbox>
  );
}

function CountryPickerPopover(props: {
  mount: HTMLElement | undefined;
  search: string;
  matches: readonly PhoneCountryOption[];
  onSearchChange(value: string): void;
  onContentRef?(element: HTMLElement | undefined): void;
  onInteractOutside(): void;
  onCloseAutoFocus(event: Event): void;
  onDismiss(target: 'number' | 'trigger'): void;
}) {
  let searchRef: HTMLInputElement | undefined;

  onMount(() => {
    queueMicrotask(() => searchRef?.focus());
  });
  onCleanup(() => {
    props.onSearchChange('');
    props.onContentRef?.(undefined);
  });

  return (
    <Combobox.Portal mount={props.mount}>
      <MenuLayer>
        <Combobox.Content
          ref={(element: HTMLElement) => props.onContentRef?.(element)}
          as={Dropdown.ContentFrame}
          // Delegated (not native `on:keydown`) so Kobalte's Combobox.Input
          // runs first, then we stop keys before the enclosing EditorPopover menu.
          onKeyDown={(event: KeyboardEvent) => event.stopPropagation()}
          onInteractOutside={props.onInteractOutside}
          onCloseAutoFocus={props.onCloseAutoFocus}
          class="w-72 max-w-[calc(100vw-2rem)] overflow-hidden"
        >
          <div class="flex items-center gap-2 border-b border-edge-divider px-3 py-2">
            <SearchIcon class="size-3.5 shrink-0 text-ink-muted" />
            <Combobox.Input
              ref={searchRef}
              value={props.search}
              autocomplete="off"
              placeholder={t('crm.searchCountries')}
              aria-label={t('crm.searchCountries')}
              on:keydown={leaveComposingEnter}
              onKeyDown={(event: KeyboardEvent) => {
                if (event.key === 'Escape') {
                  event.preventDefault();
                  event.stopPropagation();
                  event.stopImmediatePropagation();
                  props.onDismiss('number');
                  return;
                }
                if (event.key === 'Tab') {
                  event.preventDefault();
                  event.stopPropagation();
                  props.onDismiss(event.shiftKey ? 'trigger' : 'number');
                }
              }}
              class="min-w-0 flex-1 bg-transparent text-sm caret-accent outline-none placeholder:text-ink-placeholder"
            />
          </div>
          <HighlightFirstMatch rows={() => props.matches} />
          <Dropdown.GroupFrame>
            <Show
              when={props.matches.length > 0}
              fallback={
                <div class="px-2 py-3 text-center text-xs text-ink-muted">
                  {t('crm.noMatchingCountries', { query: props.search })}
                </div>
              }
            >
              <CountryListbox />
            </Show>
          </Dropdown.GroupFrame>
        </Combobox.Content>
      </MenuLayer>
    </Combobox.Portal>
  );
}

/**
 * Desktop searchable country calling-code picker built on Kobalte Combobox and
 * the shared menu surface, matching `TimezoneSelect`.
 */
export function PhoneCountryPickerDesktop(props: {
  country: PhoneCountryCode;
  countries: readonly PhoneCountryOption[];
  open: boolean;
  disabled?: boolean;
  onOpenChange(open: boolean): void;
  onSelect(country: PhoneCountryCode): void;
  onContentRef?(element: HTMLElement | undefined): void;
  onReturnFocus(): void;
}) {
  let triggerRef: HTMLButtonElement | undefined;
  let focusTarget: 'number' | 'trigger' | 'none' = 'number';
  const [search, setSearch] = createSignal('');

  const filtered = createMemo(() =>
    filterPhoneCountries(props.countries, search())
  );
  const selected = createMemo(
    () =>
      props.countries.find((option) => option.country === props.country) ??
      props.countries[0]
  );

  const setOpen = (next: boolean) => {
    const allowed = next && !props.disabled;
    if (allowed) focusTarget = 'number';
    if (!allowed) setSearch('');
    props.onOpenChange(allowed);
  };

  return (
    <Combobox<PhoneCountryOption>
      open={props.open && !props.disabled}
      disabled={props.disabled}
      multiple={false}
      disallowEmptySelection
      // Picking the chosen country again closes the list, as another pick does.
      allowDuplicateSelectionEvents
      options={filtered()}
      value={selected()}
      defaultFilter={() => true}
      optionValue="country"
      optionTextValue={(option) =>
        `${option.name} ${option.dialCode} ${option.country}`
      }
      // Keep the search field blank on open; the trigger displays the chosen code.
      optionLabel={() => ''}
      virtualized
      allowsEmptyCollection
      shouldFocusWrap
      placement="bottom-start"
      gutter={4}
      onInputChange={setSearch}
      onChange={(option) => {
        if (!option || props.disabled) return;
        focusTarget = 'number';
        props.onSelect(option.country);
        setOpen(false);
      }}
      onOpenChange={setOpen}
    >
      <Combobox.Control class="shrink-0">
        <Combobox.Trigger
          ref={triggerRef}
          type="button"
          tabIndex={0}
          aria-label={t('crm.phoneCountryValue', {
            country: selected().name,
            code: selected().dialCode,
          })}
          onKeyDown={(event: KeyboardEvent) => {
            if (props.disabled) return;
            if (!['Enter', ' ', 'ArrowDown', 'ArrowUp'].includes(event.key)) {
              return;
            }
            event.preventDefault();
            event.stopPropagation();
            setOpen(true);
          }}
          class={selectTriggerClasses(
            'group w-auto shrink-0 gap-1 px-2.5 text-sm text-ink tabular-nums'
          )}
        >
          <span>{selected().dialCode}</span>
          <CaretDownIcon class="size-3 shrink-0 text-ink-extra-muted transition-transform group-data-expanded:rotate-180" />
        </Combobox.Trigger>
      </Combobox.Control>

      <Show when={props.open && !props.disabled}>
        <CountryPickerPopover
          mount={triggerRef?.closest<HTMLElement>('.portal-scope') ?? undefined}
          search={search()}
          matches={filtered()}
          onSearchChange={setSearch}
          onContentRef={props.onContentRef}
          onInteractOutside={() => {
            focusTarget = 'none';
          }}
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            if (focusTarget === 'trigger') {
              triggerRef?.focus();
            } else if (focusTarget === 'number') {
              props.onReturnFocus();
            }
          }}
          onDismiss={(target) => {
            focusTarget = target;
            setOpen(false);
          }}
        />
      </Show>
    </Combobox>
  );
}
