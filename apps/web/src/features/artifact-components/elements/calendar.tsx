import { Calendar } from '@ui/components/Calendar';
import { formatDateValue, parseDateValue } from '@ui/utils/date';
import { createEffect, createMemo, untrack } from 'solid-js';
import { CALENDAR_SPEC } from '../core/specs/calendar';
import { defineElement } from '../primitives/define-element';
import { dayOutsideBounds, readMarkers } from '../primitives/pickers-dates';
import { keepControlsOutOfForm } from '../primitives/pickers-form';

export function defineCalendar() {
  defineElement(
    CALENDAR_SPEC,
    ({ host, props, set, emit, setFormValue, formDisabled, onFormReset }) => {
      // Read once: the form resets to the value the element started with.
      const initial = untrack(() => props.value);
      onFormReset(() => set('value', initial));
      // Its day buttons have no `type`: in a form they would submit it.
      keepControlsOutOfForm(host);
      const selected = () => parseDateValue(props.value);
      const markers = createMemo(() => readMarkers(props.markers));
      createEffect(() =>
        setFormValue(selected() ? (props.value ?? null) : null)
      );
      return (
        <Calendar
          class="w-64"
          value={selected() ?? null}
          required
          fixedWeeks
          markersByDay={markers()}
          disabled={(date) =>
            props.disabled ||
            formDisabled() ||
            dayOutsideBounds(date, props.min, props.max)
          }
          onValueChange={(date) => {
            if (!date) return;
            const value = formatDateValue(date);
            if (value === props.value) return;
            set('value', value);
            emit('change');
          }}
        />
      );
    }
  );
}
