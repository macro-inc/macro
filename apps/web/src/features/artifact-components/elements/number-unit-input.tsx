import { NumberUnitInput } from '@ui/components/NumberUnitInput';
import { createEffect, createSignal, Show, untrack } from 'solid-js';
import { parseAttribute } from '../core/properties';
import { NUMBER_UNIT_INPUT_SPEC } from '../core/specs/number-unit-input';
import { defineElement } from '../primitives/define-element';
import {
  dispatching,
  followTextInput,
  formResetting,
} from '../primitives/fields-form';

/** Plain digits, so the field reads as typed and parses back with `Number`. */
const FORMAT_OPTIONS: Intl.NumberFormatOptions = { useGrouping: false };

/** A number as far as it has been typed (`-` is not one yet). */
const PLAIN_NUMBER = /^-?(\d+\.?\d*|\.\d+)$/;

function parseText(text: string): number | undefined {
  return PLAIN_NUMBER.test(text) ? Number(text) : undefined;
}

export function defineNumberUnitInput() {
  defineElement(
    NUMBER_UNIT_INPUT_SPEC,
    ({ host, props, set, emit, setFormValue, onFormReset, formDisabled }) => {
      let control: HTMLInputElement | undefined;
      // Read once: the render must not track it, or every change redraws it.
      let committed = untrack(() => props.value);
      const typing = dispatching('input', (event) => event.target === control);
      const resetting = formResetting(host);
      const commit = () => {
        if (props.value === committed) return;
        committed = props.value;
        emit('change');
      };
      // The field's text, held here so Kobalte edits it as a controlled
      // value: the number alone cannot hold `1.` or `-` mid-typing.
      const [text, setText] = createSignal('');
      const shown = () => {
        const value = props.value;
        if (parseText(text()) === value) return text();
        return value === undefined ? '' : String(value);
      };
      // Kobalte reads the keystroke only once the page's listeners have run.
      followTextInput(
        host,
        () => control,
        (typed) => {
          if (typed.trim() !== '' && !PLAIN_NUMBER.test(typed)) return;
          setText(typed);
          set('value', parseText(typed));
        }
      );
      createEffect(() =>
        setFormValue(props.disabled ? null : String(props.value ?? ''))
      );
      onFormReset(() => {
        const initial = parseAttribute(
          NUMBER_UNIT_INPUT_SPEC.properties.value,
          host.getAttribute('value')
        );
        const value = typeof initial === 'number' ? initial : undefined;
        set('value', value);
        committed = value;
      });
      const disabled = () => props.disabled || formDisabled();
      return (
        <NumberUnitInput
          value={shown()}
          onChange={setText}
          onRawValueChange={(raw) => {
            const next = Number.isNaN(raw) ? undefined : raw;
            if (next === props.value) return;
            set('value', next);
            // Stepping commits at once; typing commits on Enter or leaving.
            if (!typing() && !resetting()) commit();
          }}
          formatOptions={FORMAT_OPTIONS}
          minValue={props.min}
          maxValue={props.max}
          step={props.step ?? 1}
          // The element submits the value; unnamed, Kobalte would name the
          // native field after its id and submit its text too.
          name=""
          disabled={disabled()}
          readOnly={props.readonly}
          required={props.required}
        >
          <Show when={props.controls}>
            <NumberUnitInput.Controls align="inline-start">
              <NumberUnitInput.DecrementTrigger disabled={disabled()} />
            </NumberUnitInput.Controls>
          </Show>
          <NumberUnitInput.Frame>
            <NumberUnitInput.Input
              ref={control}
              placeholder={props.placeholder}
              aria-label={props.label}
              // After Kobalte's own handler has formatted and clamped it.
              onChange={() => queueMicrotask(commit)}
            />
            <Show when={props.unit}>
              <NumberUnitInput.Unit>{props.unit}</NumberUnitInput.Unit>
            </Show>
          </NumberUnitInput.Frame>
          <Show when={props.controls}>
            <NumberUnitInput.Controls align="inline-end">
              <NumberUnitInput.IncrementTrigger disabled={disabled()} />
            </NumberUnitInput.Controls>
          </Show>
        </NumberUnitInput>
      );
    }
  );
}
