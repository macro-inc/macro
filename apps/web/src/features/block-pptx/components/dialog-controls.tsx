/**
 * The presentation editor's dialog controls (Print, Export as pictures,
 * Header & Footer, Slide Size), built from the design system's checkbox,
 * radio group and select so they match the rest of the app.
 */

import CaretDown from '@icon/system/regular/caret-down.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import type { CollectionNode } from '@kobalte/core';
import { Checkbox } from '@ui/components/Checkbox';
import { RadioGroup } from '@ui/components/RadioGroup';
import { Select, SelectFieldTrigger } from '@ui/components/Select';
import { cn } from '@ui/utils/classname';
import type { JSX } from 'solid-js';

export function DialogCheckbox(props: {
  label: JSX.Element;
  checked: boolean;
  disabled?: boolean;
  testId?: string;
  onChange: (checked: boolean) => void;
}) {
  return (
    <Checkbox
      size="sm"
      class="flex items-center gap-2 self-start text-ink text-sm"
      checked={props.checked}
      disabled={props.disabled}
      data-testid={props.testId}
      onChange={props.onChange}
    >
      <Checkbox.Control />
      <Checkbox.Label>{props.label}</Checkbox.Label>
    </Checkbox>
  );
}

/** One choice among the `DialogRadio` items inside it. */
export function DialogRadioGroup(props: {
  label: string;
  value: string;
  disabled?: boolean;
  class?: string;
  onChange: (value: string) => void;
  children: JSX.Element;
}) {
  return (
    <RadioGroup
      size="sm"
      aria-label={props.label}
      class={cn('flex flex-col gap-1.5 text-ink text-sm', props.class)}
      value={props.value}
      disabled={props.disabled}
      onChange={props.onChange}
    >
      {props.children}
    </RadioGroup>
  );
}

export function DialogRadio(props: {
  value: string;
  label: JSX.Element;
  disabled?: boolean;
  testId?: string;
  /** Shown after the label, such as the field a choice needs. */
  children?: JSX.Element;
}) {
  return (
    <RadioGroup.Item
      value={props.value}
      disabled={props.disabled}
      class="flex items-center gap-2 self-start"
      data-testid={props.testId}
    >
      <RadioGroup.ItemControl />
      <RadioGroup.ItemLabel>{props.label}</RadioGroup.ItemLabel>
      {props.children}
    </RadioGroup.Item>
  );
}

export interface DialogOption {
  value: string;
  label: string;
}

export function DialogSelect(props: {
  label: string;
  options: DialogOption[];
  value: string;
  disabled?: boolean;
  testId?: string;
  class?: string;
  onChange: (value: string) => void;
}) {
  const selected = () =>
    props.options.find((o) => o.value === props.value) ?? props.options[0];
  return (
    <Select<DialogOption>
      options={props.options}
      value={selected()}
      onChange={(option) => option && props.onChange(option.value)}
      optionValue="value"
      optionTextValue="label"
      disabled={props.disabled}
      gutter={4}
      itemComponent={(item: { item: CollectionNode<DialogOption> }) => (
        <Select.Item
          item={item.item}
          class="flex items-center justify-between gap-3 rounded-md px-2 py-1.5 text-sm outline-none data-highlighted:bg-hover"
        >
          <Select.ItemLabel>{item.item.rawValue.label}</Select.ItemLabel>
          <Select.ItemIndicator>
            <CheckIcon class="size-3" />
          </Select.ItemIndicator>
        </Select.Item>
      )}
    >
      <Select.Trigger
        as={SelectFieldTrigger}
        aria-label={props.label}
        data-testid={props.testId}
        class={cn('text-ink text-sm disabled:opacity-50', props.class)}
      >
        <Select.Value<DialogOption>>
          {(state) => state.selectedOption()?.label}
        </Select.Value>
        <CaretDown class="size-3 shrink-0 text-ink-muted" />
      </Select.Trigger>
      <Select.Content portalScope="local">
        <Select.Listbox class="max-h-72 overflow-y-auto" />
      </Select.Content>
    </Select>
  );
}
