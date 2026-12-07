import { ToggleSwitch } from '@ui/components/ToggleSwitch';
import { createEffect, untrack } from 'solid-js';
import { SWITCH_SPEC } from '../core/specs/switch';
import { defineElement } from '../primitives/define-element';
import { keepControlsOutOfForm } from '../primitives/pickers-form';

export function defineSwitch() {
  defineElement(
    SWITCH_SPEC,
    ({
      host,
      props,
      set,
      slot,
      place,
      emit,
      setFormValue,
      formDisabled,
      onFormReset,
    }) => {
      // The form resets to the state the element started in.
      const initial = untrack(() => props.checked);
      onFormReset(() => set('checked', initial));
      const resetting = keepControlsOutOfForm(host);
      const disabled = () => !!props.disabled || formDisabled();
      createEffect(() =>
        setFormValue(
          props.checked && !disabled() ? (props.value ?? 'on') : null
        )
      );
      return (
        <ToggleSwitch
          checked={props.checked}
          disabled={disabled()}
          size={props.size}
          label={slot()().length > 0 ? place() : undefined}
          onChange={(checked) => {
            if (resetting() || checked === props.checked) return;
            set('checked', checked);
            emit('change');
          }}
        />
      );
    }
  );
}
