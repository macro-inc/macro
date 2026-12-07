import { SecretInput } from '@ui/components/SecretInput';
import { SECRET_INPUT_SPEC } from '../core/specs/secret-input';
import { defineElement } from '../primitives/define-element';
import { wireTextField } from '../primitives/fields-form';

export function defineSecretInput() {
  defineElement(
    SECRET_INPUT_SPEC,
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
        <SecretInput
          ref={control}
          value={props.value ?? ''}
          onValueChange={(text) => set('value', text)}
          autocomplete={props.autocomplete ?? 'new-password'}
          saved={props.saved}
          size={props.size}
          placeholder={props.placeholder}
          disabled={props.disabled || formDisabled()}
          required={props.required}
          aria-label={props.label}
        />
      );
    }
  );
}
