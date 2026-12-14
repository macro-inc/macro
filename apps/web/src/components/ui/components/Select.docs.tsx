import { defineDoc } from '@app/features/ui-gallery/types';
import CheckIcon from '@icon/system/regular/check.svg';
import type { CollectionNode } from '@kobalte/core';
import { createSignal } from 'solid-js';
import { Select, SelectFieldTrigger } from './Select';

type Option = { value: string; label: string; hint?: string };

const OPTIONS: Option[] = [
  { value: 'owner', label: 'Owner', hint: 'Full access, including billing' },
  { value: 'admin', label: 'Admin', hint: 'Manage members and settings' },
  { value: 'member', label: 'Member', hint: 'Create and edit content' },
  { value: 'guest', label: 'Guest', hint: 'View shared items only' },
];

const ITEM_CLASS =
  'flex items-center justify-between gap-3 rounded-md px-2 py-1.5 text-sm outline-none data-highlighted:bg-hover';

// #region demo:basic
function BasicDemo() {
  const [value, setValue] = createSignal<Option>(OPTIONS[2]!);

  return (
    <Select<Option>
      options={OPTIONS}
      value={value()}
      onChange={(option) => option && setValue(option)}
      optionValue="value"
      optionTextValue="label"
      gutter={4}
      itemComponent={(props: { item: CollectionNode<Option> }) => (
        <Select.Item item={props.item} class={ITEM_CLASS}>
          <Select.ItemLabel>{props.item.rawValue.label}</Select.ItemLabel>
          <Select.ItemIndicator>
            <CheckIcon class="size-3" />
          </Select.ItemIndicator>
        </Select.Item>
      )}
    >
      <Select.Trigger class="w-44">
        <Select.Value<Option>>
          {(state) => state.selectedOption().label}
        </Select.Value>
        <Select.Icon />
      </Select.Trigger>
      <Select.Content>
        <Select.Listbox />
      </Select.Content>
    </Select>
  );
}
// #endregion

// #region demo:rich-items
function RichItemsDemo() {
  const [value, setValue] = createSignal<Option>(OPTIONS[1]!);

  return (
    <Select<Option>
      options={OPTIONS}
      value={value()}
      onChange={(option) => option && setValue(option)}
      optionValue="value"
      optionTextValue="label"
      gutter={4}
      itemComponent={(props: { item: CollectionNode<Option> }) => (
        <Select.Item item={props.item} class={ITEM_CLASS}>
          <span class="flex flex-col gap-0.5">
            <Select.ItemLabel>{props.item.rawValue.label}</Select.ItemLabel>
            <span class="text-xs text-ink-subtle">
              {props.item.rawValue.hint}
            </span>
          </span>
          <Select.ItemIndicator>
            <CheckIcon class="size-3" />
          </Select.ItemIndicator>
        </Select.Item>
      )}
    >
      <Select.Trigger class="w-56">
        <Select.Value<Option>>
          {(state) => state.selectedOption().label}
        </Select.Value>
        <Select.Icon />
      </Select.Trigger>
      <Select.Content class="min-w-56">
        <Select.Listbox />
      </Select.Content>
    </Select>
  );
}
// #endregion

// #region demo:disabled
function DisabledDemo() {
  return (
    <Select<Option>
      options={OPTIONS}
      value={OPTIONS[0]}
      disabled
      optionValue="value"
      optionTextValue="label"
      itemComponent={(props: { item: CollectionNode<Option> }) => (
        <Select.Item item={props.item} class={ITEM_CLASS}>
          <Select.ItemLabel>{props.item.rawValue.label}</Select.ItemLabel>
        </Select.Item>
      )}
    >
      <Select.Trigger class="w-44">
        <Select.Value<Option>>
          {(state) => state.selectedOption().label}
        </Select.Value>
        <Select.Icon />
      </Select.Trigger>
      <Select.Content>
        <Select.Listbox />
      </Select.Content>
    </Select>
  );
}
// #endregion

// #region demo:form-field
function FormFieldDemo() {
  const [value, setValue] = createSignal<Option>(OPTIONS[2]!);

  return (
    <Select<Option>
      options={OPTIONS}
      value={value()}
      onChange={(option) => option && setValue(option)}
      optionValue="value"
      optionTextValue="label"
    >
      <Select.Trigger as={SelectFieldTrigger} class="w-44">
        <Select.Value<Option>>
          {(state) => state.selectedOption().label}
        </Select.Value>
        <Select.Icon />
      </Select.Trigger>
      <Select.Content>
        <Select.Listbox />
      </Select.Content>
    </Select>
  );
}
// #endregion

export default defineDoc({
  name: 'Select',
  category: 'Inputs',
  description:
    'A Kobalte select, styled for the app. It is slot-based: you supply the trigger and the item renderer, while `Select.Content` handles portalling, popper sizing, menu chrome, and its own layer depth.',
  status: 'stable',
  exports: ['Select', 'SelectFieldTrigger'],
  import: "import { Select } from '@ui';",
  // The root is generic over the option type, so it is not named SelectProps.
  propTypes: ['SelectRootProps'],
  demos: [
    {
      id: 'basic',
      title: 'Basic',
      description:
        '`Select.Trigger` renders a `Button`. `optionValue` and `optionTextValue` tell the collection which fields identify and label each option. `Select.Value` receives the selected option, so the trigger renders whatever you want.',
      render: BasicDemo,
    },
    {
      id: 'rich-items',
      title: 'Rich items',
      description:
        '`itemComponent` renders arbitrary content. Keep `Select.ItemLabel` around the primary text so typeahead and the accessible name still work.',
      render: RichItemsDemo,
    },
    {
      id: 'disabled',
      title: 'Disabled',
      description:
        'A disabled select keeps its value visible but will not open.',
      render: DisabledDemo,
    },
    {
      id: 'form-field',
      title: 'Form field trigger',
      description:
        '`Select.Trigger` is a secondary small `Button` by default; pass `variant` and `size` to change it. `as` swaps what it renders: `as={SelectFieldTrigger}` gives the form-field look for a select among inputs.',
      render: FormFieldDemo,
    },
  ],
});
