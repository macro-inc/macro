import { Slider } from '@ui/components/Slider';
import { createEffect, Show, untrack } from 'solid-js';
import { parseAttribute } from '../core/properties';
import { SLIDER_SPEC } from '../core/specs/slider';
import { defineElement } from '../primitives/define-element';
import { formResetting } from '../primitives/fields-form';

const DEFAULT_MIN = 0;
const DEFAULT_MAX = 100;

export function defineSlider() {
  defineElement(
    SLIDER_SPEC,
    ({ host, props, set, emit, setFormValue, onFormReset, formDisabled }) => {
      const min = () => props.min ?? DEFAULT_MIN;
      const max = () => props.max ?? DEFAULT_MAX;
      const value = () => props.value ?? min();
      const resetting = formResetting(host);
      // Kobalte ends a change on release and again on blur after keys.
      let committed = untrack(value);
      const commit = () => {
        if (value() === committed) return;
        committed = value();
        emit('change');
      };
      createEffect(() => setFormValue(props.disabled ? null : String(value())));
      onFormReset(() => {
        const initial = parseAttribute(
          SLIDER_SPEC.properties.value,
          host.getAttribute('value')
        );
        set('value', typeof initial === 'number' ? initial : undefined);
        committed = value();
      });
      return (
        <Slider
          value={[value()]}
          minValue={min()}
          maxValue={max()}
          step={props.step ?? 1}
          onChange={([next]) => {
            if (next === undefined || resetting()) return;
            set('value', next);
            emit('input');
          }}
          onChangeEnd={commit}
          // The element submits the value; unnamed, Kobalte would name its
          // native input after its id and submit it too.
          name=""
          disabled={props.disabled || formDisabled()}
        >
          <Show when={props.label || props.showValue}>
            <div class="flex justify-between text-sm">
              <Slider.Label>{props.label}</Slider.Label>
              <Show when={props.showValue}>
                <Slider.ValueLabel />
              </Show>
            </div>
          </Show>
          <Slider.Track>
            <Slider.Fill />
            <Slider.Thumb appearance="switch">
              <Slider.Input />
            </Slider.Thumb>
          </Slider.Track>
        </Slider>
      );
    }
  );
}
