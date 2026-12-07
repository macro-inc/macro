import { TextField } from '@ui/components/TextField';
import { Show } from 'solid-js';
import { TEXT_FIELD_SPEC } from '../core/specs/text-field';
import { defineElement } from '../primitives/define-element';
import { wireTextField } from '../primitives/fields-form';

export function defineTextField() {
  defineElement(
    TEXT_FIELD_SPEC,
    ({ host, props, set, emit, setFormValue, onFormReset, formDisabled }) => {
      let control: HTMLInputElement | HTMLTextAreaElement | undefined;
      wireTextField({
        host,
        control: () => control,
        value: () => props.value,
        disabled: () => !!props.disabled,
        setValue: (text) => set('value', text),
        setFormValue,
        onFormReset,
        emit,
      });
      const invalid = () => !!props.error;
      return (
        <TextField
          value={props.value ?? ''}
          onChange={(text) => set('value', text)}
          // The element submits the value; without a name Kobalte names the
          // native field after its id, and it would submit a second copy.
          name=""
          disabled={props.disabled || formDisabled()}
          readOnly={props.readonly}
          required={props.required}
          validationState={invalid() ? 'invalid' : 'valid'}
        >
          <Show when={props.label}>
            <TextField.Label>{props.label}</TextField.Label>
          </Show>
          <Show
            when={props.multiline}
            fallback={
              <TextField.Input
                ref={(element: HTMLInputElement) => {
                  control = element;
                }}
                type={props.type ?? 'text'}
                size={props.size}
                placeholder={props.placeholder}
                autocomplete={props.autocomplete}
              />
            }
          >
            <TextField.TextArea
              ref={(element: HTMLTextAreaElement) => {
                control = element;
              }}
              autoResize
              placeholder={props.placeholder}
              autocomplete={props.autocomplete}
            />
          </Show>
          <Show when={props.description}>
            <TextField.Description>{props.description}</TextField.Description>
          </Show>
          <TextField.ErrorMessage>{props.error}</TextField.ErrorMessage>
        </TextField>
      );
    }
  );
}
