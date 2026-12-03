import type { DateProperty } from '@property/types';
import { Show } from 'solid-js';
import type { TemplateDateDefaults } from '../primitives/date-defaults';
import { TemplateDatePill } from './template-date-pill';

/** The two date triggers wrap as a unit, never onto different rows. */
export function TemplateDatePair(props: {
  start: DateProperty;
  due?: DateProperty;
  defaults: TemplateDateDefaults;
  disabled?: boolean;
}) {
  return (
    <div class="flex shrink-0 flex-nowrap items-center gap-2">
      <TemplateDatePill
        property={props.start}
        field="start"
        defaults={props.defaults}
        disabled={props.disabled}
      />
      <Show when={props.due}>
        {(due) => (
          <TemplateDatePill
            property={due()}
            field="due"
            defaults={props.defaults}
            disabled={props.disabled}
          />
        )}
      </Show>
    </div>
  );
}
