import { Select } from '@ui/components/Select';
import { createEffect, createMemo, untrack } from 'solid-js';
import { SELECT_SPEC } from '../core/specs/select';
import { type ChildOption, readOptions } from '../primitives/child-options';
import { defineElement } from '../primitives/define-element';

export function defineSelect() {
  defineElement(
    SELECT_SPEC,
    ({ props, set, slot, emit, setFormValue, formDisabled, onFormReset }) => {
      // The form resets to the value the element started with.
      const initial = untrack(() => props.value);
      onFormReset(() => set('value', initial));
      const disabled = () => !!props.disabled || formDisabled();
      const options = createMemo(() =>
        readOptions(slot()()).flatMap((entry) =>
          entry.kind === 'option' ? [entry] : []
        )
      );
      const selected = () =>
        options().find((option) => option.value === props.value) ?? null;
      createEffect(() =>
        setFormValue(disabled() ? null : (props.value ?? null))
      );
      return (
        <Select<ChildOption>
          options={options()}
          value={selected()}
          onChange={(option) => {
            if (!option || option.value === props.value) return;
            set('value', option.value);
            emit('change');
          }}
          optionValue="value"
          optionTextValue="label"
          optionDisabled="disabled"
          placeholder={props.placeholder}
          disabled={disabled()}
        >
          <Select.Trigger aria-label={props.label} class="min-w-40">
            <Select.Value<ChildOption>>
              {(state) => state.selectedOption()?.label}
            </Select.Value>
            <Select.Icon />
          </Select.Trigger>
          <Select.Content>
            <Select.Listbox />
          </Select.Content>
        </Select>
      );
    }
  );
}
