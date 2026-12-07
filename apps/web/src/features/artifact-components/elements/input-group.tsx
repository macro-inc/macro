import { InputGroup } from '@ui/components/InputGroup';
import { Show } from 'solid-js';
import { INPUT_GROUP_SPEC } from '../core/specs/input-group';
import { defineElement } from '../primitives/define-element';
import { wireTextField } from '../primitives/fields-form';

export function defineInputGroup() {
  defineElement(
    INPUT_GROUP_SPEC,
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
      const hasEnd = () => slot('end')().length > 0 || props.clearable;
      return (
        <InputGroup size={props.size} variant={props.variant}>
          <InputGroup.Input
            ref={control}
            type={props.type ?? 'text'}
            value={props.value ?? ''}
            placeholder={props.placeholder}
            disabled={props.disabled || formDisabled()}
            readOnly={props.readonly}
            required={props.required}
            autocomplete={props.autocomplete}
            aria-label={props.label}
          />
          <Show when={slot('start')().length > 0}>
            <InputGroup.Addon align="inline-start">
              {place('start')}
            </InputGroup.Addon>
          </Show>
          <Show when={hasEnd()}>
            <InputGroup.Addon align="inline-end">
              {place('end')}
              <Show when={props.clearable}>
                <InputGroup.ClearButton />
              </Show>
            </InputGroup.Addon>
          </Show>
        </InputGroup>
      );
    }
  );
}
