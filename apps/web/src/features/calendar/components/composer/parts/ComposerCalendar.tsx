import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import { Dropdown } from '@ui';
import { For, Show } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { CalendarSwatch } from '../../CalendarSwatch';
import {
  ComposerMenuCheck,
  ComposerMenuContent,
  ComposerMenuTrigger,
} from './ComposerMenu';

export function ComposerCalendar() {
  const model = useCalendarComposer();
  const selected = model.controller.selectedCalendarOption;
  const readOnly = () => model.isEdit() || model.fieldIsDisabled('calendar');
  return (
    <Dropdown placement="bottom-start">
      <ComposerMenuTrigger
        label={t('calendar.composerCalendar')}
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
      </ComposerMenuTrigger>
      <ComposerMenuContent>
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
              <Dropdown.RadioItem value={calendar.id} closeOnSelect>
                <CalendarSwatch color={calendar.color} />
                <span class="min-w-0 flex-1 truncate">{calendar.label}</span>
                <ComposerMenuCheck />
              </Dropdown.RadioItem>
            )}
          </For>
        </Dropdown.RadioGroup>
      </ComposerMenuContent>
    </Dropdown>
  );
}
