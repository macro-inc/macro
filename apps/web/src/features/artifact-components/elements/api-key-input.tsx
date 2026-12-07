import { ApiKeyInput } from '@ui/components/ApiKeyInput';
import { API_KEY_INPUT_SPEC } from '../core/specs/api-key-input';
import { defineElement } from '../primitives/define-element';
import { wireTextField } from '../primitives/fields-form';

export function defineApiKeyInput() {
  defineElement(
    API_KEY_INPUT_SPEC,
    ({ host, props, set, emit, setFormValue, onFormReset, formDisabled }) => {
      let control: HTMLInputElement | undefined;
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
      return (
        <ApiKeyInput
          ref={control}
          value={props.value ?? ''}
          onValueChange={(text) => set('value', text)}
          prefix={props.keyPrefix}
          saved={props.saved}
          size={props.size}
          disabled={props.disabled || formDisabled()}
          required={props.required}
          aria-label={props.label}
        />
      );
    }
  );
}
