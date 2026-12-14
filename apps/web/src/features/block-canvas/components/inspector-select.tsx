import { Select, SelectFieldTrigger, TruncatedText } from '@ui';
import { inputClasses } from '@ui/components/Input';
import { createMemo, type JSX } from 'solid-js';

type SelectOption = { value: string; label: string };

const sameOptions = (a: readonly SelectOption[], b: readonly SelectOption[]) =>
  a.length === b.length &&
  a.every(
    (option, index) =>
      option.value === b[index]!.value && option.label === b[index]!.label
  );

export function InspectorSelect<T extends string>(props: {
  label: string;
  value: T | undefined;
  options: { value: T; label: string }[];
  onChange: (value: T) => void;
  renderIcon?: (value: T) => JSX.Element;
}) {
  type Option = { value: T; label: string };
  // A new array with the same options makes the select assert its value again
  // and call onChange, so the list keeps its identity while its contents do.
  const options = createMemo(() => props.options, undefined, {
    equals: sameOptions,
  });
  const optionLabel = (option: Option) => (
    <span class="flex min-w-0 items-center gap-1.5">
      {props.renderIcon?.(option.value)}
      <TruncatedText text={option.label} />
    </span>
  );
  return (
    <Select<Option>
      options={options()}
      value={options().find((option) => option.value === props.value) ?? null}
      optionValue="value"
      optionTextValue="label"
      placeholder="Mixed"
      // Choosing the value already shown changes nothing, so writes nothing.
      onChange={(option) =>
        option && option.value !== props.value && props.onChange(option.value)
      }
      itemComponent={(item) => (
        <Select.Item item={item.item} class="text-xs">
          <Select.ItemLabel>{optionLabel(item.item.rawValue)}</Select.ItemLabel>
          <Select.ItemIndicator class="text-ink-muted" />
        </Select.Item>
      )}
    >
      <Select.Trigger
        as={SelectFieldTrigger}
        aria-label={props.label}
        class={inputClasses({
          size: 'sm',
          class:
            'border-transparent bg-hover/50 text-xs hover:border-edge-muted',
        })}
      >
        <Select.Value<Option>>
          {(state) => optionLabel(state.selectedOption())}
        </Select.Value>
        <Select.Icon />
      </Select.Trigger>
      <Select.Content>
        <Select.Listbox />
      </Select.Content>
    </Select>
  );
}
