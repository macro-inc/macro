import { RadioGroup } from '@ui/components/RadioGroup';
import { createMemo, For } from 'solid-js';
import { RADIO_GROUP_SPEC } from '../core/specs/radio-group';
import { readOptions } from '../primitives/child-options';
import { defineElement } from '../primitives/define-element';
import { followToggle } from '../primitives/fields-form';

function isRadio(target: EventTarget | null): target is HTMLInputElement {
  return target instanceof HTMLInputElement && target.type === 'radio';
}

/** The group lays its options out in a column; a row is placement. */
function rowClass(
  orientation: 'vertical' | 'horizontal' | undefined,
  variant: 'list' | 'cards' | undefined
) {
  if (orientation !== 'horizontal') return undefined;
  return variant === 'cards'
    ? 'grid-flow-col auto-cols-fr'
    : 'flex-row flex-wrap gap-x-4';
}

export function defineRadioGroup() {
  defineElement(
    RADIO_GROUP_SPEC,
    ({ host, props, set, slot, emit, onFormReset, formDisabled }) => {
      const options = createMemo(() =>
        readOptions(slot()()).flatMap((entry) =>
          entry.kind === 'option' ? [entry] : []
        )
      );
      followToggle(
        host,
        isRadio,
        (control) => set('value', control.value),
        () => emit('change')
      );
      onFormReset(() => set('value', host.getAttribute('value') ?? undefined));
      // The native radios carry the name, so the browser submits the chosen
      // one, holds back a required group with none chosen, and moves between
      // them by arrow key. Unnamed, Kobalte would name them after its id and
      // a form would submit them under it.
      const name = () => props.name ?? '';
      return (
        <RadioGroup
          value={props.value ?? ''}
          onChange={(value) => set('value', value)}
          name={name()}
          disabled={props.disabled || formDisabled()}
          required={props.required && name() !== ''}
          size={props.size}
          variant={props.variant}
          orientation={props.orientation}
          class={rowClass(props.orientation, props.variant)}
          aria-label={props.label}
        >
          <For each={options()}>
            {(option) => (
              <RadioGroup.Item value={option.value} disabled={option.disabled}>
                <RadioGroup.ItemControl />
                <RadioGroup.ItemLabel>{option.label}</RadioGroup.ItemLabel>
              </RadioGroup.Item>
            )}
          </For>
        </RadioGroup>
      );
    }
  );
}
