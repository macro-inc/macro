import { TimezoneSelect } from '@app/components/timezone-select/TimezoneSelect';
import { timezoneOptions } from '@app/components/timezone-select/timezone-options';
import { formatLocale, t } from '@app/lib/i18n';
import { createMemo, Show } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { useCalendarTimeZoneSettingFlag } from '../../../hooks/use-calendar-ui-flag';
import { composerTimeZoneLabel } from '../../../primitives/composer-time-zone';
import { closeMenuWithoutCreatingEvent } from '../../../utils/open-event-outside-press';

export function ComposerTimeZone(
  props: { ghost?: boolean; size?: 'sm' | 'md' } = {}
) {
  const model = useCalendarComposer();
  const when = model.when;
  const options = createMemo(() => timezoneOptions(undefined, formatLocale()));
  const namesPlace = useCalendarTimeZoneSettingFlag();
  const selectionLabel = createMemo(() =>
    composerTimeZoneLabel(model.timeZone(), namesPlace())
  );
  return (
    <Show when={!model.state().allDay}>
      <TimezoneSelect
        value={model.timeZone()}
        onChange={model.setTimeZone}
        options={options()}
        disabled={model.timeZoneIsDisabled()}
        label={t('calendar.composerTimeZone')}
        selectionLabel={selectionLabel()}
        appearance={props.ghost ? 'ghost' : 'value'}
        open={when.state.active === 'time-zone'}
        onOpenChange={(open) => {
          if (open) when.open('time-zone');
          else when.close('time-zone');
        }}
        size={props.size}
        class="h-9"
        portalScope="local"
        onPointerDownOutside={closeMenuWithoutCreatingEvent}
      />
    </Show>
  );
}
