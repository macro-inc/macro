import { Checkbox } from '@ui/components/Checkbox';
import { createEffect, Show } from 'solid-js';
import { CHECKBOX_SPEC } from '../core/specs/checkbox';
import { defineElement } from '../primitives/define-element';
import { followToggle } from '../primitives/fields-form';

function isCheckbox(target: EventTarget | null): target is HTMLInputElement {
  return target instanceof HTMLInputElement && target.type === 'checkbox';
}

export function defineCheckbox() {
  defineElement(
    CHECKBOX_SPEC,
    ({
      host,
      props,
      set,
      slot,
      place,
      emit,
      setFormValue,
      onFormReset,
      formDisabled,
    }) => {
      createEffect(() =>
        setFormValue(
          props.checked && !props.disabled ? (props.value ?? 'on') : null
        )
      );
      followToggle(
        host,
        isCheckbox,
        (control) => {
          set('checked', control.checked);
          set('indeterminate', false);
        },
        () => emit('change')
      );
      onFormReset(() => {
        set('checked', host.hasAttribute('checked'));
        set('indeterminate', host.hasAttribute('indeterminate'));
      });
      return (
        <Checkbox
          checked={props.checked}
          indeterminate={props.indeterminate}
          onChange={(checked) => set('checked', checked)}
          // The element submits the value; unnamed, Kobalte would name the
          // native box after its id and submit it too.
          name=""
          disabled={props.disabled || formDisabled()}
          required={props.required}
          size={props.size}
        >
          <Checkbox.Control />
          <Show
            when={slot()().length > 0}
            fallback={
              <Show when={props.label}>
                <Checkbox.Label class="sr-only">{props.label}</Checkbox.Label>
              </Show>
            }
          >
            <Checkbox.Label>{place()}</Checkbox.Label>
          </Show>
        </Checkbox>
      );
    }
  );
}
