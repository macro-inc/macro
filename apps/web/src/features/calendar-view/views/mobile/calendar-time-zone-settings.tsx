import { useCalendarTimeZone } from '@app/features/calendar-time-zone/calendar-time-zone';
import { TimeZonePickerButton } from '@app/features/calendar-time-zone/components/time-zone-picker-sheet';
import { deviceTimeZone } from '@app/features/calendar-time-zone/core/time-zone';
import { t } from '@app/lib/i18n';
import { Button } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { Match, Show, Switch } from 'solid-js';
import {
  CalendarSettingsGroup,
  CalendarSettingsRow,
  CalendarSettingsSwitch,
} from './calendar-settings-parts';

/** The phone settings page's time zone group, while the setting is on. */
export function CalendarTimeZoneSettingsGroup() {
  const timeZone = useCalendarTimeZone();
  return (
    <Show when={timeZone.enabled()}>
      <CalendarSettingsGroup title={t('calendar.timeZone')}>
        <Switch>
          <Match when={timeZone.error}>
            <CalendarSettingsRow label={t('calendar.timeZoneLoadFailed')}>
              <Button
                variant="ghost"
                size="sm"
                onClick={() => timeZone.retry()}
              >
                {t('calendar.retry')}
              </Button>
            </CalendarSettingsRow>
          </Match>
          <Match when={timeZone.settings()}>
            {(settings) => (
              <>
                <CalendarSettingsRow label={t('calendar.yourTimeZone')}>
                  <TimeZonePickerButton
                    class="max-w-[55%]"
                    value={
                      settings().timeZone?.timeZone ?? deviceTimeZone() ?? 'UTC'
                    }
                    onPick={timeZone.setTimeZone}
                  />
                </CalendarSettingsRow>
                <CalendarSettingsSwitch
                  label={t('calendar.askWhenDeviceTimeZoneDiffers')}
                  checked={settings().askToUpdate}
                  onChange={timeZone.setAskToUpdate}
                />
              </>
            )}
          </Match>
          <Match when={timeZone.pending}>
            <CalendarSettingsRow label={t('calendar.yourTimeZone')}>
              <Skeleton.Root label="Loading time zone" class="inline-flex">
                <Skeleton.Box radius="full" class="h-8 w-32" />
              </Skeleton.Root>
            </CalendarSettingsRow>
          </Match>
        </Switch>
      </CalendarSettingsGroup>
    </Show>
  );
}
