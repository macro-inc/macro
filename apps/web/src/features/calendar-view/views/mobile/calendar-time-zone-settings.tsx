import { useCalendarTimeZone } from '@app/features/calendar-time-zone/calendar-time-zone';
import { TimeZonePickerButton } from '@app/features/calendar-time-zone/components/time-zone-picker-sheet';
import { deviceTimeZone } from '@app/features/calendar-time-zone/core/time-zone';
import { t } from '@app/lib/i18n';
import { Show } from 'solid-js';
import {
  CalendarSettingsGroup,
  CalendarSettingsRow,
  CalendarSettingsSwitch,
} from './calendar-settings-parts';

/** The phone settings page's time zone group, while the setting is on. */
export function CalendarTimeZoneSettingsGroup() {
  const timeZone = useCalendarTimeZone();
  const zone = () => timeZone.timeZone() ?? deviceTimeZone() ?? 'UTC';
  return (
    <Show when={timeZone.enabled()}>
      <CalendarSettingsGroup title={t('calendar.timeZone')}>
        <CalendarSettingsRow label={t('calendar.yourTimeZone')}>
          <TimeZonePickerButton
            value={zone()}
            disabled={timeZone.pending || timeZone.error}
            onPick={timeZone.setTimeZone}
          />
        </CalendarSettingsRow>
        <CalendarSettingsSwitch
          label={t('calendar.askWhenDeviceTimeZoneDiffers')}
          checked={timeZone.settings()?.askToUpdate ?? true}
          onChange={timeZone.setAskToUpdate}
        />
      </CalendarSettingsGroup>
    </Show>
  );
}
