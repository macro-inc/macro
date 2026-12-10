import { TimezoneSelect } from '@app/components/timezone-select/TimezoneSelect';
import { timezoneOptions } from '@app/components/timezone-select/timezone-options';
import { createDeviceTimeZone } from '@app/features/calendar-time-zone/device-time-zone';
import { formatLocale, t } from '@app/lib/i18n';
import { createMemo, Show } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { useCalendarTimeZoneSettingFlag } from '../../../hooks/use-calendar-ui-flag';
import { composerTimeZoneLabel } from '../../../primitives/composer-time-zone';
import { closeMenuWithoutCreatingEvent } from '../../../utils/open-event-outside-press';
import { composerSelectTriggerClasses } from './ComposerFieldRow';

export function ComposerTimeZone() {
  const model = useCalendarComposer();
  const when = model.when;
  const options = createMemo(() => timezoneOptions(undefined, formatLocale()));
  const namesPlace = useCalendarTimeZoneSettingFlag();
  const deviceZone = createDeviceTimeZone();
  const selectionLabel = createMemo(() =>
    composerTimeZoneLabel(model.timeZone(), deviceZone(), namesPlace())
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
        appearance="value"
        open={when.state.active === 'time-zone'}
        onOpenChange={(open) => {
          if (open) when.open('time-zone');
          else when.close('time-zone');
        }}
        size="md"
        class={composerSelectTriggerClasses(
          'h-9 keyboard:focus-visible:outline-none keyboard:focus-visible:ring-0 keyboard:popup-open:ring-0 not-touch:not-data-disabled:hover:bg-control not-touch:not-data-disabled:hover:overlay-button-tertiary-hover keyboard:focus-visible:overlay-button-tertiary-hover'
        )}
        portalScope="local"
        onPointerDownOutside={closeMenuWithoutCreatingEvent}
      />
    </Show>
  );
}
