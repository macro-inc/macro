import CheckIcon from '@icon/system/regular/check.svg';
import type { CollectionNode } from '@kobalte/core';
import { Combobox } from '@kobalte/core/combobox';
import { Dropdown } from '@ui';
import { type Accessor, Show } from 'solid-js';
import { Virtualizer, type VirtualizerHandle } from 'virtua/solid';
import type { TimezoneOption } from './types';

const ITEM_HEIGHT = 32;

export function TimezoneListbox(props: { neutral?: boolean } = {}) {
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
                class={props.neutral ? 'data-selected:bg-ink/6' : undefined}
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
                  <CheckIcon
                    class={
                      props.neutral
                        ? 'size-3.5 shrink-0 text-ink-muted'
                        : 'size-3.5 shrink-0 text-accent'
                    }
                  />
                </Combobox.ItemIndicator>
              </Combobox.Item>
            )}
          </Virtualizer>
        );
      }}
    </Combobox.Listbox>
  );
}
