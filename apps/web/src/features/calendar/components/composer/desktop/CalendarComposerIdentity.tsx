import { Tooltip } from '@ui';
import { Show } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { DEFAULT_CALENDAR_SOURCE } from '../../../types';
import { CalendarSwatch } from '../../CalendarSwatch';

/**
 * A saved event's calendar beside its title. An event can't move to another
 * calendar, so this names it instead of offering a choice.
 */
export function CalendarComposerIdentity() {
  const model = useCalendarComposer();
  const calendar = () => model.controller.selectedCalendarOption();
  return (
    <Show when={model.isEdit()}>
      <Tooltip label={calendar()?.label ?? ''} disabled={!calendar()?.label}>
        <span
          role="img"
          aria-label={calendar()?.label}
          class="inline-flex shrink-0"
        >
          <CalendarSwatch
            class="size-4 rounded-sm"
            color={calendar()?.color ?? DEFAULT_CALENDAR_SOURCE.color}
          />
        </span>
      </Tooltip>
    </Show>
  );
}
