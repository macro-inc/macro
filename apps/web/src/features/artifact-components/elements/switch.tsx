import { ToggleSwitch } from '@ui/components/ToggleSwitch';
import { createEffect } from 'solid-js';
import { SWITCH_SPEC } from '../core/specs/switch';
import { defineElement } from '../primitives/define-element';

export function defineSwitch() {
  defineElement(
    SWITCH_SPEC,
    ({ props, set, slot, place, emit, setFormValue }) => {
      createEffect(() =>
        setFormValue(props.checked ? (props.value ?? 'on') : null)
      );
      return (
        <ToggleSwitch
          checked={props.checked}
          disabled={props.disabled}
          size={props.size}
          label={slot()().length > 0 ? place() : undefined}
          onChange={(checked) => {
            set('checked', checked);
            emit('change');
          }}
        />
      );
    }
  );
}
