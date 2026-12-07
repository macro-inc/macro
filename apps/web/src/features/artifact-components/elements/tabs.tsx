import { type TabOption, Tabs } from '@ui/components/Tabs';
import { createEffect, createMemo, untrack } from 'solid-js';
import { TABS_SPEC } from '../core/specs/tabs';
import { readOptions } from '../primitives/child-options';
import { defineElement } from '../primitives/define-element';
import { keepControlsOutOfForm } from '../primitives/pickers-form';

export function defineTabs() {
  defineElement(
    TABS_SPEC,
    ({
      host,
      props,
      set,
      slot,
      emit,
      setFormValue,
      formDisabled,
      onFormReset,
    }) => {
      // Read once: the form resets to the value the element started with.
      const initial = untrack(() => props.value);
      onFormReset(() => set('value', initial));
      const resetting = keepControlsOutOfForm(host);
      const options = createMemo(() =>
        readOptions(slot()()).flatMap((entry): TabOption<string>[] =>
          entry.kind === 'option'
            ? [
                {
                  value: entry.value,
                  label: entry.label,
                  disabled: entry.disabled,
                },
              ]
            : []
        )
      );
      createEffect(() => setFormValue(props.value ?? null));
      return (
        <Tabs
          aria-label={props.label ?? 'Tabs'}
          options={options()}
          value={props.value}
          variant={props.variant}
          size={props.size}
          fullWidth={props.fullWidth}
          wrap={props.wrap}
          disabled={props.disabled || formDisabled()}
          onChange={(value) => {
            if (resetting() || value === props.value) return;
            set('value', value);
            emit('change');
          }}
        />
      );
    }
  );
}
