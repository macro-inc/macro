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
      {/* The swatch is the tooltip's trigger, so keyboard focus names it too. */}
      <Tooltip.Root disabled={!calendar()?.label}>
        <Tooltip.Trigger
          as="span"
          role="img"
          aria-label={calendar()?.label}
          tabIndex={0}
          class="inline-flex shrink-0 rounded-sm outline-none keyboard:focus-visible:ring-2 keyboard:focus-visible:ring-edge-focus"
        >
          <CalendarSwatch
            class="size-4 rounded-sm"
            color={calendar()?.color ?? DEFAULT_CALENDAR_SOURCE.color}
          />
        </Tooltip.Trigger>
        <Tooltip.Portal>
          <Tooltip.Content>{calendar()?.label}</Tooltip.Content>
        </Tooltip.Portal>
      </Tooltip.Root>
    </Show>
  );
}
