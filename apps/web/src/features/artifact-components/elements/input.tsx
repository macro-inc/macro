import { Input } from '@ui/components/Input';
import { INPUT_SPEC } from '../core/specs/input';
import { defineElement } from '../primitives/define-element';
import { wireTextField } from '../primitives/fields-form';

export function defineInput() {
  defineElement(
    INPUT_SPEC,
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
        <Input
          ref={control}
          type={props.type ?? 'text'}
          size={props.size}
          variant={props.variant}
          value={props.value ?? ''}
          placeholder={props.placeholder}
          disabled={props.disabled || formDisabled()}
          readOnly={props.readonly}
          required={props.required}
          autocomplete={props.autocomplete}
          aria-label={props.label}
        />
      );
    }
  );
}
