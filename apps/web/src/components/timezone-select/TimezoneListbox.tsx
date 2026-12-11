import CheckIcon from '@icon/system/regular/check.svg';
import type { CollectionNode } from '@kobalte/core';
import { Combobox, useComboboxContext } from '@kobalte/core/combobox';
import { Dropdown } from '@ui';
import { type Accessor, createEffect, on, Show } from 'solid-js';
import { Virtualizer, type VirtualizerHandle } from 'virtua/solid';
import type { TimezoneOption } from './types';

const ITEM_HEIGHT = 32;

export function TimezoneListbox() {
  const combobox = useComboboxContext();
  let handle: VirtualizerHandle | undefined;
  // Kobalte hands back the collection after applying its filter, so scroll
  // targeting must index the filtered list, not the original options.
  let visibleItems:
    | Accessor<Iterable<CollectionNode<TimezoneOption>>>
    | undefined;
  return (
    <Combobox.Listbox<TimezoneOption>
      scrollToItem={(key) => {
        const idx = Array.from(visibleItems?.() ?? []).findIndex(
          (item) => item.rawValue.value === key
        );
        if (idx !== -1) handle?.scrollToIndex(idx, { align: 'nearest' });
      }}
      class="max-h-[240px] overflow-y-auto scrollbar-hidden"
    >
      {(items) => {
        visibleItems = items;
        // Typing highlights the first match, so Enter picks it. Kobalte filters,
        // then clears the highlight after onInputChange, so set it after that.
        createEffect(
          on(items, () =>
            queueMicrotask(() => {
              if (!combobox.isOpen() || !combobox.inputValue()?.trim()) return;
              const list = combobox.listState();
              list
                .selectionManager()
                .setFocusedKey(list.collection().getFirstKey());
            })
          )
        );
        return (
          <Virtualizer
            ref={(h) => {
              handle = h;
            }}
            data={[...items()]}
            itemSize={ITEM_HEIGHT}
          >
            {(item) => (
              <Combobox.Item
                item={item}
                as={Dropdown.ItemFrame}
                // Keep virtual focus in the search input inside parent popovers.
                on:mousedown={(event: MouseEvent) => event.preventDefault()}
              >
                <Combobox.ItemLabel class="flex-1 truncate text-ink">
                  {item.rawValue.label}
                </Combobox.ItemLabel>
                <Show when={item.rawValue.shortName}>
                  <span class="shrink-0 text-ink-subtle">
                    {item.rawValue.shortName}
                  </span>
                </Show>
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
