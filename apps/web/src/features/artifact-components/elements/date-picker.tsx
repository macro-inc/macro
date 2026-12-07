import { DatePicker } from '@ui/components/DatePicker';
import { createEffect, untrack } from 'solid-js';
import { DATE_PICKER_SPEC } from '../core/specs/date-picker';
import { defineElement } from '../primitives/define-element';

export function defineDatePicker() {
  defineElement(
    DATE_PICKER_SPEC,
    ({ host, props, set, emit, setFormValue, formDisabled, onFormReset }) => {
      // Read once: the form resets to the value the element started with.
      const initial = untrack(() => props.value);
      onFormReset(() => {
        set('value', initial);
        // The form has reset the hidden date input too, and the value may not
        // have changed for Solid to write it back.
        const field = host.querySelector<HTMLInputElement>('input[type=date]');
        if (field) field.value = initial ?? '';
      });
      // DatePicker's own hidden date input carries `required` (and opens the
      // calendar when the form is checked); unnamed, it submits nothing.
      createEffect(() => setFormValue(props.value ?? ''));
      return (
        <DatePicker
          value={props.value ?? ''}
          min={props.min}
          max={props.max}
          placeholder={props.placeholder}
          required={props.required}
          size={props.size}
          disabled={props.disabled || formDisabled()}
          aria-label={props.label}
          onChange={(value) => {
            if (value === (props.value ?? '')) return;
            set('value', value || undefined);
            emit('change');
          }}
        />
      );
    }
  );
}
