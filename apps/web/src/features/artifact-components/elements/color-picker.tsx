import { ColorPicker } from '@ui/components/ColorPicker';
import { createEffect, Show, untrack } from 'solid-js';
import { COLOR_PICKER_SPEC } from '../core/specs/color-picker';
import { defineElement } from '../primitives/define-element';
import { keepControlsOutOfForm } from '../primitives/pickers-form';

const DEFAULT_COLOR = '#000000';

export function defineColorPicker() {
  defineElement(
    COLOR_PICKER_SPEC,
    ({ host, props, set, emit, setFormValue, formDisabled, onFormReset }) => {
      // Read once: the form resets to the value the element started with.
      const initial = untrack(() => props.value);
      onFormReset(() => set('value', initial));
      const resetting = keepControlsOutOfForm(host);
      createEffect(() => setFormValue(props.value ?? DEFAULT_COLOR));
      return (
        <ColorPicker.Root
          class="w-56"
          value={props.value ?? DEFAULT_COLOR}
          disabled={props.disabled || formDisabled()}
          readOnly={props.readonly}
          onChange={(value) => {
            if (!resetting()) set('value', value);
          }}
          onChangeEnd={() => {
            if (!resetting()) emit('change');
          }}
        >
          <ColorPicker.Field />
          <ColorPicker.HueTrack />
          <Show when={props.alpha}>
            <ColorPicker.AlphaTrack />
          </Show>
          <div class="flex items-center gap-2">
            <ColorPicker.Preview />
            <ColorPicker.Input />
          </div>
        </ColorPicker.Root>
      );
    }
  );
}
