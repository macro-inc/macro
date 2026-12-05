import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import { Dropdown, MenuLayer } from '@ui';
import { For, Show } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { closeMenuWithoutCreatingEvent } from '../../../utils/open-event-outside-press';
import { CalendarSwatch } from '../../CalendarSwatch';

export function ComposerCalendar(props: { size?: 'sm' | 'md' } = {}) {
  const model = useCalendarComposer();
  const selected = model.controller.selectedCalendarOption;
  const readOnly = () => model.isEdit() || model.fieldIsDisabled('calendar');
  return (
    <Dropdown placement="bottom-start">
      <Dropdown.Trigger
        variant="value"
        finish="flat"
        size={props.size ?? 'sm'}
        aria-label={t('calendar.composerCalendar')}
        disabled={readOnly()}
      >
        <Show when={selected()} fallback={t('calendar.chooseCalendar')}>
          {(calendar) => (
            <>
              <CalendarSwatch color={calendar().color} />
              <span>{calendar().label}</span>
            </>
          )}
        </Show>
        <CaretDownIcon class="size-3.5" />
      </Dropdown.Trigger>
      <MenuLayer>
        <Dropdown.Content
          onPointerDownOutside={closeMenuWithoutCreatingEvent}
          portalScope="local"
          class="min-w-[max(12rem,var(--kb-popper-anchor-width))] w-max max-w-[calc(100vw-2rem)]"
        >
          <Dropdown.Group>
            <Dropdown.RadioGroup
              value={model.controller.effectiveCalendarId()}
              onChange={(calendarId) => {
                if (readOnly()) return;
                const interaction = beginInteraction(
                  'calendar.composer.calendar.select'
                );
                try {
                  model.controller.setField('calendarId', calendarId);
                } finally {
                  interaction.end();
                }
              }}
            >
              <For each={model.controller.calendarOptions()}>
                {(calendar) => (
                  <Dropdown.RadioItem
                    value={calendar.id}
                    closeOnSelect
                    class={
                      selected()?.id === calendar.id ? 'bg-ink/6' : undefined
                    }
                  >
                    <CalendarSwatch color={calendar.color} />
                    <span class="min-w-0 flex-1 truncate">
                      {calendar.label}
                    </span>
                    <Dropdown.ItemIndicator>
                      <CheckIcon class="size-4 text-ink-muted" />
                    </Dropdown.ItemIndicator>
                  </Dropdown.RadioItem>
                )}
              </For>
            </Dropdown.RadioGroup>
          </Dropdown.Group>
        </Dropdown.Content>
      </MenuLayer>
    </Dropdown>
  );
}
