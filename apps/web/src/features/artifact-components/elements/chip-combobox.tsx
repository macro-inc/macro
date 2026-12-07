import {
  ChipCombobox,
  type ChipComboboxOption,
} from '@ui/components/ChipCombobox';
import { createEffect, createMemo, untrack } from 'solid-js';
import { match } from 'ts-pattern';
import { CHIP_COMBOBOX_SPEC } from '../core/specs/chip-combobox';
import { readOptions } from '../primitives/child-options';
import { defineElement } from '../primitives/define-element';
import { keepControlsOutOfForm } from '../primitives/pickers-form';

/** The page's `value`: an array, of which only the strings count. */
function readValues(value: unknown): string[] {
  if (!Array.isArray(value)) return [];
  return value.filter((item): item is string => typeof item === 'string');
}

export function defineChipCombobox() {
  defineElement(
    CHIP_COMBOBOX_SPEC,
    ({
      host,
      props,
      set,
      slot,
      emit,
      setFormValue,
      formDisabled,
      onFormReset,
    }) => {
      // Read once: the form resets to the value the element started with.
      const initial = untrack(() => readValues(props.value));
      onFormReset(() => set('value', initial));
      const resetting = keepControlsOutOfForm(host);
      const values = createMemo(() => readValues(props.value));
      const options = createMemo(() =>
        readOptions(slot()())
          .flatMap((entry) =>
            match(entry)
              .with({ kind: 'option' }, (option) => [option])
              .with({ kind: 'group' }, (group) => group.options)
              .with({ kind: 'separator' }, () => [])
              .exhaustive()
          )
          .filter((option) => !option.disabled)
          .map(
            (option): ChipComboboxOption => ({
              value: option.value,
              label: option.label,
            })
          )
      );
      createEffect(() =>
        setFormValue(values().length > 0 ? values().join(',') : null)
      );
      return (
        <ChipCombobox
          class="min-w-64"
          values={values()}
          options={options()}
          parseValue={props.allowCustom ? (text) => text.trim() : undefined}
          addLabel={(value) => `Add “${value}”`}
          removeLabel={(chip) => `Remove ${chip}`}
          aria-label={props.label ?? 'Add values'}
          placeholder={props.placeholder}
          maxOptions={props.maxOptions}
          disabled={props.disabled || formDisabled()}
          onChange={(next) => {
            if (resetting()) return;
            set('value', next);
            emit('change');
          }}
        />
      );
    }
  );
}
